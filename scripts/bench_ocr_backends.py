"""Benchmark harness comparing OCR backends on Cozmio screen fixtures.

Samples frames from screen_memory.db that have OCR rows, extracts the
corresponding screenshot images, and runs PaddleOCR with different
det_limit_side_len configurations. Compares results on quality metrics.

If PaddleOCR is not importable, degrades gracefully to a DB-only analysis
that reports metrics from the existing OCR rows in the database.

Candidate configs:
  1. paddle_gpu_736  — det_limit_side_len=736  (current default)
  2. paddle_gpu_1280 — det_limit_side_len=1280
  3. paddle_gpu_1920 — det_limit_side_len=1920

Exit codes:
  0 = success
  1 = database missing
  2 = no sample frames available
"""

import argparse
import contextlib
import json
import os
import re
import sqlite3
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path


# ---------------------------------------------------------------------------
# Candidate configs
# ---------------------------------------------------------------------------
CANDIDATES = [
    {"id": "paddle_gpu_736", "label": "PaddleOCR det=736", "det_limit_side_len": 736},
    {"id": "paddle_gpu_1280", "label": "PaddleOCR det=1280", "det_limit_side_len": 1280},
    {"id": "paddle_gpu_1920", "label": "PaddleOCR det=1920", "det_limit_side_len": 1920},
]

DEFAULT_DET_MODEL = "PP-OCRv5_mobile_det"
DEFAULT_REC_MODEL = "PP-OCRv5_mobile_rec"

# Mechanical detection thresholds (same as audit_ocr_quality.py)
SHORT_FRAGMENT_MAX_LEN = 3
SPLIT_LINE_Y_TOLERANCE = 10
SPLIT_LINE_X_GAP_MAX = 20


def parse_args():
    p = argparse.ArgumentParser(
        description="Benchmark OCR backends on Cozmio screen fixtures"
    )
    default_root = os.environ.get("LOCALAPPDATA", "")
    p.add_argument(
        "--data-root",
        type=Path,
        default=Path(default_root) / "cozmio" if default_root else Path("."),
        help="Root data directory (default: %%LOCALAPPDATA%%/cozmio)",
    )
    p.add_argument("--sample", type=int, default=20, help="Number of frames to sample (default: 20)")
    p.add_argument("--out", type=Path, default=None, help="Write markdown report to this path")
    return p.parse_args()


def discover_backend(data_root: Path) -> dict:
    """Try to discover current OCR backend config."""
    info = {}
    dep_path = data_root / "screen_memory" / "ocr_dependency_report.json"
    if dep_path.exists():
        try:
            data = json.loads(dep_path.read_text(encoding="utf-8"))
            info["selected_candidate_id"] = data.get("selected_candidate_id")
            info["device_policy"] = data.get("device_policy")
            for c in data.get("candidates", []):
                if c.get("candidate_id") == data.get("selected_candidate_id"):
                    info["device"] = c.get("device")
                    info["runtime_det_limit_side_len"] = c.get("det_limit_side_len")
                    break
            if data.get("config_det_limit_side_len") is not None:
                info["config_det_limit_side_len"] = data["config_det_limit_side_len"]
        except (json.JSONDecodeError, OSError):
            pass
    return info


def sample_frames(cur, sample_size: int) -> list:
    """Sample random frames that have OCR data."""
    cur.execute("""
        SELECT f.frame_id, f.video_path, f.offset_ms, f.segment_id,
               f.window_event_id, f.storage_kind,
               we.window_title, we.process_name
        FROM frames f
        LEFT JOIN window_events we ON f.window_event_id = we.event_id
        WHERE f.ocr_status = 'done'
          AND EXISTS (SELECT 1 FROM ocr_lines ol WHERE ol.frame_id = f.frame_id)
        ORDER BY RANDOM()
        LIMIT ?
    """, (sample_size,))
    columns = [d[0] for d in cur.description]
    return [dict(zip(columns, row)) for row in cur.fetchall()]


def get_ocr_rows_for_frame(cur, frame_id: str) -> list:
    """Get all OCR rows for a given frame from the database."""
    cur.execute("""
        SELECT text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence
        FROM ocr_lines
        WHERE frame_id = ?
        ORDER BY bbox_y1, bbox_x1
    """, (frame_id,))
    columns = [d[0] for d in cur.description]
    return [dict(zip(columns, row)) for row in cur.fetchall()]


def resolve_video_path(data_root: Path, video_path: str) -> Path | None:
    candidates = [
        data_root / "screen_memory" / "videos" / video_path,
        data_root / "data" / "screen" / "videos" / video_path,
    ]
    raw_path = Path(video_path)
    try:
        root = data_root.resolve()
        if raw_path.is_absolute() and raw_path.resolve().is_relative_to(root):
            candidates.append(raw_path)
    except (OSError, RuntimeError):
        pass
    return next((p for p in candidates if p.exists()), None)


def extract_frame_image(data_root: Path, frame: dict,
                        video_min_offsets: dict) -> Path | None:
    """Extract a single frame image from video or locate JPEG."""
    storage_kind = frame.get("storage_kind", "mp4")

    if storage_kind == "jpeg_sequence":
        video_path = frame["video_path"]
        frame_index = (frame["offset_ms"] // 1000) + 1
        filename = f"{frame_index:06d}.jpg"
        base = resolve_video_path(data_root, video_path)
        path = base / filename if base else None
        if path and path.exists():
            return path
        return None

    # mp4 path
    video_path = frame["video_path"]
    mp4_path = resolve_video_path(data_root, video_path)
    if not mp4_path:
        return None

    tmp_dir = Path(os.environ.get("TEMP", "/tmp")) / "cozmio_bench"
    tmp_dir.mkdir(parents=True, exist_ok=True)
    out_file = tmp_dir / f"{frame['frame_id']}.jpg"

    if out_file.exists():
        return out_file

    min_offset = video_min_offsets.get(video_path, 0)
    local_offset_ms = max(0, frame["offset_ms"] - min_offset)

    try:
        result = subprocess.run(
            [
                "ffmpeg", "-y",
                "-ss", f"{local_offset_ms / 1000.0:.3f}",
                "-i", str(mp4_path),
                "-frames:v", "1",
                "-q:v", "2",
                str(out_file),
            ],
            capture_output=True, timeout=30,
        )
        if result.returncode == 0 and out_file.exists():
            return out_file
    except (subprocess.TimeoutExpired, FileNotFoundError):
        pass
    return None


def compute_metrics(ocr_rows: list) -> dict:
    """Compute quality metrics from a list of OCR row dicts.

    Each row must have: text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence.
    """
    total = len(ocr_rows)
    if total == 0:
        return {
            "ocr_rows_total": 0,
            "ocr_rows_meaningful": 0,
            "short_fragment_count": 0,
            "split_line_count": 0,
            "long_line_truncation_count": 0,
            "mean_confidence": 0.0,
        }

    meaningful = 0
    short_fragments = 0
    confidences = []

    for row in ocr_rows:
        text = (row.get("text") or "").strip()
        conf = row.get("confidence")
        if conf is not None:
            confidences.append(conf)
        if len(text) > 3 and (conf is not None and conf >= 0.5):
            meaningful += 1
        if 0 < len(text) <= SHORT_FRAGMENT_MAX_LEN:
            short_fragments += 1

    # Split line detection
    split_count = 0
    for i in range(total):
        for j in range(i + 1, total):
            a, b = ocr_rows[i], ocr_rows[j]
            if a["bbox_y1"] is None or b["bbox_y1"] is None:
                continue
            if a["bbox_x2"] is None or b["bbox_x1"] is None:
                continue
            y_diff = abs(a["bbox_y1"] - b["bbox_y1"])
            x_gap = b["bbox_x1"] - a["bbox_x2"]
            if y_diff < SPLIT_LINE_Y_TOLERANCE and 0 <= x_gap < SPLIT_LINE_X_GAP_MAX:
                split_count += 1

    # Long line truncation detection
    truncation_count = 0
    for row in ocr_rows:
        text = (row.get("text") or "").strip()
        if len(text) >= 20:
            last_char = text[-1]
            if last_char.isalnum() and not text.endswith(("...", ")", "]", "}", '"', "'", ">")):
                truncation_count += 1

    mean_conf = sum(confidences) / len(confidences) if confidences else 0.0

    return {
        "ocr_rows_total": total,
        "ocr_rows_meaningful": meaningful,
        "short_fragment_count": short_fragments,
        "split_line_count": split_count,
        "long_line_truncation_count": truncation_count,
        "mean_confidence": mean_conf,
    }


def aggregate_metrics(per_frame: list) -> dict:
    """Aggregate per-frame metrics into totals/means."""
    if not per_frame:
        return {
            "frames_processed": 0,
            "avg_latency_ms_per_frame": 0.0,
            "ocr_rows_total": 0,
            "ocr_rows_meaningful": 0,
            "short_fragment_count": 0,
            "split_line_count": 0,
            "long_line_truncation_count": 0,
            "mean_confidence": 0.0,
        }

    n = len(per_frame)
    return {
        "frames_processed": n,
        "avg_latency_ms_per_frame": sum(m["_latency_ms"] for m in per_frame) / n,
        "ocr_rows_total": sum(m["ocr_rows_total"] for m in per_frame),
        "ocr_rows_meaningful": sum(m["ocr_rows_meaningful"] for m in per_frame),
        "short_fragment_count": sum(m["short_fragment_count"] for m in per_frame),
        "split_line_count": sum(m["split_line_count"] for m in per_frame),
        "long_line_truncation_count": sum(m["long_line_truncation_count"] for m in per_frame),
        "mean_confidence": (
            sum(m["mean_confidence"] * m["ocr_rows_total"] for m in per_frame)
            / max(sum(m["ocr_rows_total"] for m in per_frame), 1)
        ),
    }


def try_import_paddleocr():
    """Try to import PaddleOCR. Returns (PaddleOCR_class, error_msg)."""
    try:
        from paddleocr import PaddleOCR
        return PaddleOCR, None
    except ImportError as e:
        return None, str(e)
    except Exception as e:
        return None, str(e)


def build_paddleocr_kwargs(det_limit_side_len: int) -> dict:
    """Build kwargs for the PaddleOCR v3+ API used by the runtime daemon."""
    return {
        "text_detection_model_name": DEFAULT_DET_MODEL,
        "text_recognition_model_name": DEFAULT_REC_MODEL,
        "use_doc_orientation_classify": False,
        "use_doc_unwarping": False,
        "use_textline_orientation": False,
        "enable_mkldnn": False,
        "enable_hpi": False,
        "device": "gpu:0",
        "text_det_limit_side_len": det_limit_side_len,
    }


def build_legacy_paddleocr_kwargs(det_limit_side_len: int) -> dict:
    """Build kwargs for older PaddleOCR versions.

    Keep this as a fallback so the benchmark can still run in older developer
    environments. Do not include show_log: newer PaddleOCR rejects it.
    """
    return {
        "use_angle_cls": True,
        "lang": "ch",
        "use_gpu": True,
        "det_limit_side_len": det_limit_side_len,
    }


def init_paddleocr(PaddleOCR, det_limit_side_len: int):
    """Create a PaddleOCR instance, preferring the runtime daemon API."""
    try:
        with contextlib.redirect_stdout(sys.stderr):
            return PaddleOCR(**build_paddleocr_kwargs(det_limit_side_len))
    except Exception as current_api_error:
        print(
            f"  PaddleOCR v3 init failed, trying legacy kwargs: {current_api_error}",
            file=sys.stderr,
        )
        with contextlib.redirect_stdout(sys.stderr):
            return PaddleOCR(**build_legacy_paddleocr_kwargs(det_limit_side_len))


def poly_to_row(text: str, confidence: float, poly) -> dict | None:
    try:
        points = poly.tolist() if hasattr(poly, "tolist") else poly
    except Exception:
        points = list(poly)

    if not points:
        return None

    try:
        xs = [float(p[0]) for p in points]
        ys = [float(p[1]) for p in points]
    except (TypeError, ValueError, IndexError):
        return None

    return {
        "text": text,
        "bbox_x1": int(round(min(xs))),
        "bbox_y1": int(round(min(ys))),
        "bbox_x2": int(round(max(xs))),
        "bbox_y2": int(round(max(ys))),
        "confidence": float(confidence),
    }


def rows_from_predict_results(results) -> list:
    rows = []
    for res in results or []:
        payload = getattr(res, "json", None)
        if callable(payload):
            payload = payload()
        inner = payload.get("res", {}) if isinstance(payload, dict) else {}
        texts = inner.get("rec_texts", []) or []
        scores = inner.get("rec_scores", []) or []
        polys = inner.get("rec_polys", []) or inner.get("dt_polys", []) or []
        for text, score, poly in zip(texts, scores, polys):
            row = poly_to_row(text, score, poly)
            if row is not None:
                rows.append(row)
    return rows


def rows_from_legacy_results(ocr_result) -> list:
    rows = []
    if not ocr_result:
        return rows

    lines = ocr_result[0] if len(ocr_result) == 1 and isinstance(ocr_result[0], list) else ocr_result
    for line in lines or []:
        if not line or len(line) < 2:
            continue
        bbox = line[0]
        recognition = line[1]
        if not recognition or len(recognition) < 2:
            continue
        row = poly_to_row(recognition[0], recognition[1], bbox)
        if row is not None:
            rows.append(row)
    return rows


def run_paddleocr_prediction(ocr, img_path: Path) -> list:
    with contextlib.redirect_stdout(sys.stderr):
        if hasattr(ocr, "predict"):
            return rows_from_predict_results(ocr.predict(input=str(img_path)))
        return rows_from_legacy_results(ocr.ocr(str(img_path), cls=True))


def run_paddleocr_benchmark(PaddleOCR, image_paths: list,
                            det_limit_side_len: int) -> list:
    """Run PaddleOCR on a list of image paths with the given det_limit_side_len.

    Returns list of per-frame result dicts with keys:
      text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence, latency_ms
    """
    try:
        ocr = init_paddleocr(PaddleOCR, det_limit_side_len)
    except Exception as e:
        print(f"  PaddleOCR init failed for det={det_limit_side_len}: {e}", file=sys.stderr)
        return [None for _ in image_paths]

    results_per_frame = []
    for img_path in image_paths:
        if img_path is None or not img_path.exists():
            results_per_frame.append(None)
            continue

        start = time.perf_counter()
        try:
            rows = run_paddleocr_prediction(ocr, img_path)
        except Exception as e:
            print(f"  PaddleOCR prediction failed for {img_path}: {e}", file=sys.stderr)
            results_per_frame.append(None)
            continue
        elapsed_ms = (time.perf_counter() - start) * 1000

        metrics = compute_metrics(rows)
        metrics["_latency_ms"] = elapsed_ms
        results_per_frame.append(metrics)

    return results_per_frame


def run_db_only_analysis(cur, frames: list) -> dict:
    """Analyze existing OCR rows from the database without running PaddleOCR."""
    per_frame = []
    for frame in frames:
        ocr_rows = get_ocr_rows_for_frame(cur, frame["frame_id"])
        metrics = compute_metrics(ocr_rows)
        metrics["_latency_ms"] = 0.0  # no re-processing
        per_frame.append(metrics)
    return aggregate_metrics(per_frame)


def format_markdown_report(db_result: dict, live_results: dict,
                           backend_info: dict, data_root: Path,
                           sample_size: int, db_exists: bool) -> str:
    """Format the benchmark results as a markdown report."""
    lines = []
    p = lines.append

    p("# OCR Backend Benchmark Report")
    p("")
    p(f"**Generated**: {datetime.now(timezone.utc).isoformat()}")
    p(f"**Data root**: `{data_root}`")
    p(f"**Sample size**: {sample_size}")
    p("")

    if not db_exists:
        p("**Status**: BLOCKED -- database missing")
        return "\n".join(lines)

    p("## Current Backend Configuration")
    p("")
    if backend_info:
        p("| Key | Value |")
        p("|-----|-------|")
        for k, v in backend_info.items():
            p(f"| {k} | {v} |")
    else:
        p("No backend config discovered.")
    p("")

    # Determine which candidates have data
    all_results = {}
    if db_result:
        all_results["DB (current)"] = db_result
    all_results.update(live_results)

    if not all_results:
        p("**Status**: BLOCKED -- no results available")
        return "\n".join(lines)

    p("**Status**: DONE")
    p("")

    # Comparison table
    p("## Candidate Comparison")
    p("")
    headers = ["Metric"] + list(all_results.keys())
    p("| " + " | ".join(headers) + " |")
    p("| " + " | ".join(["---"] * len(headers)) + " |")

    metric_keys = [
        ("frames_processed", "frames_processed"),
        ("avg_latency_ms_per_frame", "avg_latency_ms_per_frame"),
        ("ocr_rows_total", "ocr_rows_total"),
        ("ocr_rows_meaningful", "ocr_rows_meaningful"),
        ("short_fragment_count", "short_fragment_count"),
        ("split_line_count", "split_line_count"),
        ("long_line_truncation_count", "long_line_truncation_count"),
        ("mean_confidence", "mean_confidence"),
    ]

    for key, label in metric_keys:
        row = [label]
        for name, result in all_results.items():
            val = result.get(key, "N/A")
            if isinstance(val, float):
                row.append(f"{val:.2f}")
            else:
                row.append(str(val))
        p("| " + " | ".join(row) + " |")
    p("")

    # Derived quality ratios
    p("## Quality Ratios")
    p("")
    ratio_headers = ["Ratio"] + list(all_results.keys())
    p("| " + " | ".join(ratio_headers) + " |")
    p("| " + " | ".join(["---"] * len(ratio_headers)) + " |")

    for name, result in all_results.items():
        pass  # just need keys once

    ratio_rows = [
        ("meaningful / total", lambda r: r.get("ocr_rows_meaningful", 0) / max(r.get("ocr_rows_total", 1), 1)),
        ("short_fragment / total", lambda r: r.get("short_fragment_count", 0) / max(r.get("ocr_rows_total", 1), 1)),
        ("split_line / total", lambda r: r.get("split_line_count", 0) / max(r.get("ocr_rows_total", 1), 1)),
        ("truncation / total", lambda r: r.get("long_line_truncation_count", 0) / max(r.get("ocr_rows_total", 1), 1)),
    ]

    for ratio_label, ratio_fn in ratio_rows:
        row = [ratio_label]
        for name, result in all_results.items():
            val = ratio_fn(result)
            row.append(f"{val:.1%}")
        p("| " + " | ".join(row) + " |")
    p("")

    # Notes
    p("## Notes")
    p("")
    if live_results:
        p("- Live benchmarks were run with PaddleOCR on sampled frames.")
        p("- Latency includes OCR inference time only (not image extraction).")
    else:
        p("- PaddleOCR was not available; metrics are from existing DB data only.")
        p("- Latency column shows 0.00 for DB-only analysis (no re-processing).")
    p("- All detection heuristics are mechanical (no semantic filtering).")
    p("")

    return "\n".join(lines)


def main():
    args = parse_args()
    data_root = args.data_root.resolve()
    db_path = data_root / "screen_memory" / "screen_memory.db"

    if not db_path.exists():
        print(f"[ERROR] database missing: {db_path}", file=sys.stderr)
        sys.exit(1)

    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    cur = conn.cursor()

    # Sample frames
    frames = sample_frames(cur, args.sample)
    if not frames:
        print("[ERROR] no sample frames available (no frames with ocr_status='done' and OCR rows)", file=sys.stderr)
        conn.close()
        sys.exit(2)

    actual_sample = len(frames)
    print(f"Sampled {actual_sample} frames from database")

    # Pre-compute min offsets per video for frame extraction
    video_min_offsets = {}
    cur.execute("SELECT video_path, MIN(offset_ms) FROM frames GROUP BY video_path")
    for row in cur.fetchall():
        if row[0]:
            video_min_offsets[row[0]] = row[1]

    # Backend discovery
    backend_info = discover_backend(data_root)

    # DB-only analysis (always available)
    print("Running DB-only analysis on existing OCR rows...")
    db_result = run_db_only_analysis(cur, frames)
    db_result["candidate_label"] = "DB (current runtime)"

    # Try live PaddleOCR benchmark
    PaddleOCR, import_error = try_import_paddleocr()
    live_results = {}

    if PaddleOCR is None:
        print(f"PaddleOCR not available: {import_error}")
        print("Running DB-only analysis (no live re-processing)")
    else:
        print("PaddleOCR available — extracting frame images and running benchmarks...")

        # Extract frame images
        image_paths = []
        for frame in frames:
            img = extract_frame_image(data_root, frame, video_min_offsets)
            image_paths.append(img)

        valid_count = sum(1 for p in image_paths if p is not None)
        print(f"Extracted {valid_count}/{actual_sample} frame images")

        if valid_count == 0:
            print("No frame images could be extracted — falling back to DB-only")
        else:
            for candidate in CANDIDATES:
                cid = candidate["id"]
                label = candidate["label"]
                det_len = candidate["det_limit_side_len"]
                print(f"\nRunning candidate: {label} (det_limit_side_len={det_len})")

                per_frame = run_paddleocr_benchmark(PaddleOCR, image_paths, det_len)
                # Filter out None results (failed extractions)
                valid_frames = [m for m in per_frame if m is not None]
                if valid_frames:
                    agg = aggregate_metrics(valid_frames)
                    agg["candidate_label"] = label
                    live_results[label] = agg
                    print(f"  Processed {agg['frames_processed']} frames, "
                          f"avg latency {agg['avg_latency_ms_per_frame']:.0f}ms, "
                          f"{agg['ocr_rows_total']} OCR rows")
                else:
                    print(f"  No valid results for {label}")

    conn.close()

    # Generate report
    report = format_markdown_report(db_result, live_results, backend_info,
                                    data_root, actual_sample, True)

    # Print to stdout
    print("\n" + "=" * 80)
    print(report)

    # Write to file if requested
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(report, encoding="utf-8")
        print(f"\nReport written to: {args.out}")

    if not live_results:
        print("\n[ERROR] BLOCKED_LIVE_OCR_UNAVAILABLE: DB-only benchmark cannot prove backend selection", file=sys.stderr)
        sys.exit(3)
    sys.exit(0)


if __name__ == "__main__":
    main()
