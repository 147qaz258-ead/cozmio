"""Audit script for OCR quality issues with pixel-level sample inspection.

Samples frames from screen_memory.db and applies mechanical heuristics to detect
OCR quality problems: split lines, truncation, UI chrome contamination,
multi-window contamination, code-like fragments, and low-confidence rows.

Exit codes:
  0 = success (no quality threshold violations)
  1 = database missing
  2 = quality issues detected (thresholds exceeded)
"""

import argparse
import json
import os
import re
import sqlite3
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path


# ---------------------------------------------------------------------------
# Detection thresholds (mechanical, not semantic)
# ---------------------------------------------------------------------------
CONFIDENCE_LOW_THRESHOLD = 0.5
SHORT_FRAGMENT_MAX_LEN = 3
SINGLE_SYMBOL_LEN = 1
SPLIT_LINE_Y_TOLERANCE = 10
SPLIT_LINE_X_GAP_MAX = 20
TRUNCATION_MIN_LEN = 20
UI_BORDER_MARGIN = 5
SCREEN_WIDTH_FULLSCREEN_MIN = 1800
CODE_PATTERNS = re.compile(r'[{}();]|//|(?<!\w)(def|function|let|const|import|return|class|struct|enum)\b')

# Quality thresholds for exit code 2
THRESHOLD_LOW_CONFIDENCE_RATIO = 0.15  # >15% low-confidence rows
THRESHOLD_SHORT_FRAGMENT_RATIO = 0.20  # >20% short fragments
THRESHOLD_MULTI_WINDOW_RATIO = 0.10    # >10% multi-window contaminated frames


def parse_args():
    p = argparse.ArgumentParser(
        description="Audit OCR quality with pixel-level sample inspection"
    )
    default_root = os.environ.get("LOCALAPPDATA", "")
    p.add_argument(
        "--data-root",
        type=Path,
        default=Path(default_root) / "cozmio" if default_root else Path("."),
        help="Root data directory (default: %%LOCALAPPDATA%%/cozmio)",
    )
    p.add_argument("--sample", type=int, default=200, help="Number of frames to sample (default: 200)")
    p.add_argument("--window-title-filter", type=str, default=None,
                    help="Only include frames matching this window title substring")
    p.add_argument("--process-filter", type=str, default=None,
                    help="Only include frames matching this process name")
    p.add_argument("--out", type=Path, default=None, help="Write markdown output to this path")
    p.add_argument("--save-samples", type=Path, default=None,
                    help="Directory to save extracted sample frame images")
    p.add_argument("--fresh-only-minutes", type=int, default=None,
                    help="Only sample frames newer than now minus this many minutes")
    return p.parse_args()


def discover_backend(data_root: Path) -> dict:
    """Try to discover OCR backend config from dependency report and config files."""
    info = {}

    dep_path = data_root / "screen_memory" / "ocr_dependency_report.json"
    if dep_path.exists():
        try:
            data = json.loads(dep_path.read_text(encoding="utf-8"))
            info["config_det_limit_side_len"] = data.get("config_det_limit_side_len")
            info["device_policy"] = data.get("device_policy")
            info["selected_candidate_id"] = data.get("selected_candidate_id")
            if data.get("det_limit_side_len_effective") is not None:
                info["runtime_det_limit_side_len"] = data.get("det_limit_side_len_effective")
            if data.get("backend_id_effective"):
                info["backend_id_runtime"] = data.get("backend_id_effective")
            for c in data.get("candidates", []):
                if info.get("runtime_det_limit_side_len") is None and c.get("candidate_id") == data.get("selected_candidate_id"):
                    info["runtime_det_limit_side_len"] = c.get("det_limit_side_len")
                    info["device"] = c.get("device")
                    break
            if data.get("config_backend_id"):
                info["config_backend_id"] = data["config_backend_id"]
        except (json.JSONDecodeError, OSError):
            pass

    # Try daemon_owner.json for runtime backend_id
    daemon_path = data_root / "cache" / "ocr" / "daemon_owner.json"
    if daemon_path.exists():
        try:
            data = json.loads(daemon_path.read_text(encoding="utf-8"))
            info["backend_id_runtime"] = data.get("backend_id")
        except (json.JSONDecodeError, OSError):
            pass

    # Fallback: try config.json
    config_path = data_root / "config.json"
    if not config_path.exists():
        config_path = data_root.parent / "config.json" if data_root.name == "screen_memory" else config_path
    if config_path.exists():
        try:
            cfg = json.loads(config_path.read_text(encoding="utf-8"))
            ocr_section = cfg.get("ocr", {})
            if ocr_section:
                if "det_limit_side_len" in ocr_section:
                    info.setdefault("config_det_limit_side_len", ocr_section["det_limit_side_len"])
                if "backend_id" in ocr_section:
                    info.setdefault("config_backend_id", ocr_section["backend_id"])
        except (json.JSONDecodeError, OSError):
            pass

    return info


def table_columns(cur, table_name: str) -> set[str]:
    cur.execute(f"PRAGMA table_info({table_name})")
    return {row[1] for row in cur.fetchall()}


def sample_frames(cur, sample_size, title_filter, process_filter, fresh_only_minutes=None,
                  has_ocr_rect_columns=False) -> list:
    """Sample random frames that have OCR data, optionally filtered."""
    where_clauses = [
        "(f.ocr_status = 'done' OR (f.ocr_status = 'skipped_duplicate' AND f.ocr_inherited_from_frame_id IS NOT NULL))",
        "EXISTS (SELECT 1 FROM ocr_lines ol WHERE ol.frame_id = COALESCE(f.ocr_inherited_from_frame_id, f.frame_id))",
    ]
    params = []

    if title_filter:
        where_clauses.append("we.window_title LIKE ?")
        params.append(f"%{title_filter}%")
    if process_filter:
        where_clauses.append("we.process_name LIKE ?")
        params.append(f"%{process_filter}%")
    if fresh_only_minutes is not None:
        cutoff_ms = int((datetime.now(timezone.utc).timestamp() - fresh_only_minutes * 60) * 1000)
        where_clauses.append("f.timestamp_ms >= ?")
        params.append(cutoff_ms)

    where_sql = " AND ".join(where_clauses)

    ocr_rect_select = (
        "f.ocr_rect_x, f.ocr_rect_y, f.ocr_rect_w, f.ocr_rect_h, f.ocr_rect_reason"
        if has_ocr_rect_columns
        else "NULL AS ocr_rect_x, NULL AS ocr_rect_y, NULL AS ocr_rect_w, NULL AS ocr_rect_h, NULL AS ocr_rect_reason"
    )

    query = f"""
        SELECT f.frame_id, COALESCE(f.ocr_inherited_from_frame_id, f.frame_id) AS ocr_source_frame_id,
               f.ocr_status, f.ocr_inherited_from_frame_id,
               f.video_path, f.offset_ms, f.segment_id,
               f.window_event_id, f.storage_kind,
               {ocr_rect_select},
               we.window_title, we.process_name, we.pid
        FROM frames f
        LEFT JOIN window_events we ON f.window_event_id = we.event_id
        WHERE {where_sql}
        ORDER BY RANDOM()
        LIMIT ?
    """
    params.append(sample_size)

    cur.execute(query, params)
    rows = cur.fetchall()
    columns = [d[0] for d in cur.description]
    return [dict(zip(columns, row)) for row in rows]


def get_ocr_rows_for_frame(cur, frame_id: str) -> list:
    """Get all OCR rows for a given frame."""
    cur.execute("""
        SELECT source_rowid, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence
        FROM ocr_lines
        WHERE frame_id = ?
        ORDER BY bbox_y1, bbox_x1
    """, (frame_id,))
    columns = [d[0] for d in cur.description]
    return [dict(zip(columns, row)) for row in cur.fetchall()]


# ---------------------------------------------------------------------------
# Mechanical detection heuristics
# ---------------------------------------------------------------------------

def detect_split_lines(rows: list) -> list:
    """Detect pairs of OCR boxes that likely belong to the same visual line."""
    splits = []
    for i in range(len(rows)):
        for j in range(i + 1, len(rows)):
            a, b = rows[i], rows[j]
            if a["bbox_y1"] is None or b["bbox_y1"] is None:
                continue
            if a["bbox_x2"] is None or b["bbox_x1"] is None:
                continue
            y_diff = abs(a["bbox_y1"] - b["bbox_y1"])
            x_gap = b["bbox_x1"] - a["bbox_x2"]
            if y_diff < SPLIT_LINE_Y_TOLERANCE and 0 <= x_gap < SPLIT_LINE_X_GAP_MAX:
                splits.append({
                    "row_a": a["source_rowid"],
                    "row_b": b["source_rowid"],
                    "text_a": a["text"] or "",
                    "text_b": b["text"] or "",
                    "y_diff": y_diff,
                    "x_gap": x_gap,
                })
    return splits


def detect_truncation(rows: list) -> list:
    """Detect lines that appear truncated (end mid-word, no terminal punctuation)."""
    truncated = []
    for row in rows:
        text = (row["text"] or "").strip()
        if len(text) < TRUNCATION_MIN_LEN:
            continue
        last_char = text[-1]
        # Ends with a word character but not punctuation/space
        if last_char.isalnum() and not text.endswith(("...", ")", "]", "}", '"', "'", ">")):
            # Check if it looks like it was cut mid-word: no trailing space/punctuation
            # and the line is long enough to likely be a real content line
            truncated.append({
                "source_rowid": row["source_rowid"],
                "text": text,
                "confidence": row["confidence"],
            })
    return truncated


def detect_ui_chrome(rows: list, screen_width: int = None) -> list:
    """Detect rows that look like UI chrome: single symbols, very short, near borders."""
    chrome = []
    for row in rows:
        text = (row["text"] or "").strip()
        if not text:
            continue
        is_single = len(text) == SINGLE_SYMBOL_LEN
        is_short = len(text) <= SHORT_FRAGMENT_MAX_LEN

        # Check if near window borders (assuming typical window margins)
        near_border = False
        if row["bbox_x1"] is not None and row["bbox_x1"] < UI_BORDER_MARGIN:
            near_border = True
        if screen_width and row["bbox_x2"] is not None:
            if row["bbox_x2"] > screen_width - UI_BORDER_MARGIN:
                near_border = True

        if is_single or (is_short and near_border):
            chrome.append({
                "source_rowid": row["source_rowid"],
                "text": text,
                "confidence": row["confidence"],
                "is_single_symbol": is_single,
                "near_border": near_border,
            })
    return chrome


def detect_multi_window(rows: list, cur, frame_id: str) -> list:
    """Detect if multiple process names appear in the same frame's OCR context.

    Since OCR rows don't carry process names directly, we check if the frame
    has window_events from multiple processes via the frame's segment.
    """
    cur.execute("""
        SELECT DISTINCT we.process_name
        FROM frames f
        JOIN segments s ON f.segment_id = s.segment_id
        JOIN window_events we ON we.timestamp_ms BETWEEN s.started_at_ms AND s.ended_at_ms
        WHERE f.frame_id = ? AND we.process_name IS NOT NULL
    """, (frame_id,))
    processes = [r[0] for r in cur.fetchall() if r[0]]
    return processes


def detect_code_like(rows: list) -> list:
    """Detect lines that look like code."""
    code_lines = []
    for row in rows:
        text = (row["text"] or "").strip()
        if not text:
            continue
        if CODE_PATTERNS.search(text):
            code_lines.append({
                "source_rowid": row["source_rowid"],
                "text": text,
                "confidence": row["confidence"],
            })
    return code_lines


def resolve_video_path(data_root: Path, video_path: str) -> tuple[Path | None, str | None]:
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
    for candidate in candidates:
        if candidate.exists():
            return candidate, None
        if candidate.suffix.lower() == ".mp4":
            tmp_candidate = candidate.with_suffix(candidate.suffix + ".tmp")
            if tmp_candidate.exists():
                return tmp_candidate, None
    return None, "video_not_found:" + " | ".join(str(p) for p in candidates)


def extract_frame_image(data_root: Path, video_path: str, offset_ms: int,
                        frame_id: str, out_dir: Path, video_min_offset: int = 0,
                        storage_kind: str = "mp4") -> tuple[Path | None, str | None]:
    """Extract a single frame from a video file using ffmpeg.

    The offset_ms in the database is cumulative within a recording session.
    video_min_offset is the minimum offset_ms for this specific video file,
    so the video-local offset is (offset_ms - video_min_offset).
    """
    local_offset_ms = offset_ms - video_min_offset
    if local_offset_ms < 0:
        local_offset_ms = 0

    if storage_kind == "jpeg_sequence":
        base, resolve_error = resolve_video_path(data_root, video_path)
        if resolve_error:
            return None, resolve_error
        frame_index = (local_offset_ms // 1000) + 1
        candidate = base / f"{frame_index:06d}.jpg"
        if candidate.exists():
            return candidate, None
        return None, f"jpeg_frame_not_found:{candidate}"

    video_full, resolve_error = resolve_video_path(data_root, video_path)
    if resolve_error:
        return None, resolve_error

    out_file = out_dir / f"{frame_id}_offset_{local_offset_ms}ms.png"
    if out_file.exists():
        return out_file, None

    try:
        result = subprocess.run(
            [
                "ffmpeg", "-y",
                "-ss", f"{local_offset_ms / 1000.0:.3f}",
                "-i", str(video_full),
                "-frames:v", "1",
                "-q:v", "2",
                str(out_file),
            ],
            capture_output=True, timeout=30,
        )
        if result.returncode == 0 and out_file.exists():
            return out_file, None
        stderr = result.stderr.decode("utf-8", errors="replace")[:240]
        return None, f"ffmpeg_exit_{result.returncode}:{stderr}"
    except subprocess.TimeoutExpired:
        return None, "ffmpeg_timeout"
    except FileNotFoundError:
        return None, "ffmpeg_not_found"


def run_audit(data_root: Path, sample_size: int, title_filter: str,
              process_filter: str, save_dir: Path | None, fresh_only_minutes: int | None = None) -> dict:
    """Run the quality audit and return structured results."""
    db_path = data_root / "screen_memory" / "screen_memory.db"
    result = {
        "db_path": str(db_path),
        "db_exists": db_path.exists(),
        "db_mtime": None,
        "sampled_frames": 0,
        "frames_with_active_window_link": 0,
        "frames_without_window_link": 0,
        "frames_with_ocr_rect": 0,
        "frames_without_ocr_rect": 0,
        "db_has_ocr_rect_columns": False,
        "ocr_rect_reason_counts": {},
        "frames_fullscreen": 0,
        "frames_with_multi_window_contamination": 0,
        "ocr_rows_total": 0,
        "ocr_rows_short_fragment_count": 0,
        "ocr_rows_single_symbol_count": 0,
        "ocr_rows_low_confidence_count": 0,
        "ocr_content_like_rows_total": 0,
        "ocr_content_like_low_confidence_count": 0,
        "raw_quality_warnings": [],
        "suspected_same_line_split_count": 0,
        "suspected_long_line_truncation_count": 0,
        "suspected_ui_chrome_count": 0,
        "code_like_line_count": 0,
        "det_limit_side_len_configured": None,
        "det_limit_side_len_runtime_arg": None,
        "backend_id_runtime": None,
        "sample_details": [],
        "sample_images_saved": 0,
        "sample_extraction_failures": 0,
        "quality_issues_detected": False,
        "threshold_violations": [],
    }

    if not db_path.exists():
        return result

    try:
        mtime_ts = db_path.stat().st_mtime
        result["db_mtime"] = datetime.fromtimestamp(mtime_ts, tz=timezone.utc).isoformat()
    except OSError:
        result["db_mtime"] = "unknown"

    # Backend discovery
    backend = discover_backend(data_root)
    result["det_limit_side_len_configured"] = backend.get("config_det_limit_side_len")
    result["det_limit_side_len_runtime_arg"] = backend.get("runtime_det_limit_side_len")
    result["backend_id_runtime"] = backend.get("backend_id_runtime") or backend.get("config_backend_id")

    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    cur = conn.cursor()
    frame_columns = table_columns(cur, "frames")
    has_ocr_rect_columns = {
        "ocr_rect_x",
        "ocr_rect_y",
        "ocr_rect_w",
        "ocr_rect_h",
        "ocr_rect_reason",
    }.issubset(frame_columns)
    result["db_has_ocr_rect_columns"] = has_ocr_rect_columns

    # Pre-compute min offset per video for frame extraction
    video_min_offsets = {}
    cur.execute("SELECT video_path, MIN(offset_ms) FROM frames GROUP BY video_path")
    for row in cur.fetchall():
        if row[0]:
            video_min_offsets[row[0]] = row[1]

    # Sample frames
    frames = sample_frames(
        cur,
        sample_size,
        title_filter,
        process_filter,
        fresh_only_minutes,
        has_ocr_rect_columns=has_ocr_rect_columns,
    )
    result["sampled_frames"] = len(frames)

    if save_dir:
        save_dir.mkdir(parents=True, exist_ok=True)

    total_ocr_rows = 0
    total_short_fragments = 0
    total_single_symbols = 0
    total_low_confidence = 0
    total_content_like_rows = 0
    total_content_like_low_confidence = 0
    total_split_lines = 0
    total_truncations = 0
    total_ui_chrome = 0
    total_code_like = 0

    for frame in frames:
        frame_id = frame["frame_id"]
        ocr_source_frame_id = frame.get("ocr_source_frame_id") or frame_id

        # Window link check
        if frame["window_event_id"]:
            result["frames_with_active_window_link"] += 1
        else:
            result["frames_without_window_link"] += 1

        rect_values = [
            frame.get("ocr_rect_x"),
            frame.get("ocr_rect_y"),
            frame.get("ocr_rect_w"),
            frame.get("ocr_rect_h"),
        ]
        has_ocr_rect = all(v is not None for v in rect_values)
        if has_ocr_rect:
            result["frames_with_ocr_rect"] += 1
        else:
            result["frames_without_ocr_rect"] += 1
        rect_reason = frame.get("ocr_rect_reason") or "missing"
        result["ocr_rect_reason_counts"][rect_reason] = (
            result["ocr_rect_reason_counts"].get(rect_reason, 0) + 1
        )

        # Get OCR rows for this frame, or from the mechanically inherited
        # source frame when the runtime skipped an unchanged duplicate.
        ocr_rows = get_ocr_rows_for_frame(cur, ocr_source_frame_id)
        total_ocr_rows += len(ocr_rows)

        # Classify OCR rows
        short_fragments = [r for r in ocr_rows if (r["text"] or "").strip() and len((r["text"] or "").strip()) <= SHORT_FRAGMENT_MAX_LEN]
        single_symbols = [r for r in ocr_rows if (r["text"] or "").strip() and len((r["text"] or "").strip()) == SINGLE_SYMBOL_LEN]
        low_conf = [r for r in ocr_rows if r["confidence"] is not None and r["confidence"] < CONFIDENCE_LOW_THRESHOLD]

        total_short_fragments += len(short_fragments)
        total_single_symbols += len(single_symbols)
        total_low_confidence += len(low_conf)

        # Split line detection
        splits = detect_split_lines(ocr_rows)
        total_split_lines += len(splits)

        # Truncation detection
        truncations = detect_truncation(ocr_rows)
        total_truncations += len(truncations)

        # UI chrome detection
        chrome = detect_ui_chrome(ocr_rows)
        total_ui_chrome += len(chrome)
        chrome_ids = {r["source_rowid"] for r in chrome}
        content_like_rows = [
            r
            for r in ocr_rows
            if (r["text"] or "").strip() and r["source_rowid"] not in chrome_ids
        ]
        content_like_low_conf = [
            r
            for r in content_like_rows
            if r["confidence"] is not None and r["confidence"] < CONFIDENCE_LOW_THRESHOLD
        ]
        total_content_like_rows += len(content_like_rows)
        total_content_like_low_confidence += len(content_like_low_conf)

        # Code-like detection
        code_lines = detect_code_like(ocr_rows)
        total_code_like += len(code_lines)

        # Multi-window contamination
        processes = detect_multi_window(ocr_rows, cur, frame_id)
        multi_window = len(set(processes)) > 1
        if multi_window:
            result["frames_with_multi_window_contamination"] += 1

        # Fullscreen heuristic (based on OCR row extents)
        max_x2 = max((r["bbox_x2"] for r in ocr_rows if r["bbox_x2"] is not None), default=0)
        if max_x2 > SCREEN_WIDTH_FULLSCREEN_MIN:
            result["frames_fullscreen"] += 1

        # Save sample image if requested
        saved_path = None
        extraction_error = None
        if save_dir:
            vmo = video_min_offsets.get(frame["video_path"], 0)
            saved_path, extraction_error = extract_frame_image(
                data_root, frame["video_path"], frame["offset_ms"],
                frame_id, save_dir, video_min_offset=vmo,
                storage_kind=frame.get("storage_kind") or "mp4"
            )
            if saved_path:
                result["sample_images_saved"] += 1
            else:
                result["sample_extraction_failures"] += 1

        # Build detail entry
        detail = {
            "frame_id": frame_id,
            "ocr_source_frame_id": ocr_source_frame_id,
            "ocr_status": frame.get("ocr_status"),
            "ocr_inherited_from_frame_id": frame.get("ocr_inherited_from_frame_id"),
            "video_path": frame["video_path"],
            "offset_ms": frame["offset_ms"],
            "window_title": frame["window_title"],
            "process_name": frame["process_name"],
            "ocr_rect": {
                "x": frame.get("ocr_rect_x"),
                "y": frame.get("ocr_rect_y"),
                "w": frame.get("ocr_rect_w"),
                "h": frame.get("ocr_rect_h"),
                "reason": frame.get("ocr_rect_reason"),
            },
            "ocr_row_count": len(ocr_rows),
            "short_fragment_count": len(short_fragments),
            "single_symbol_count": len(single_symbols),
            "low_confidence_count": len(low_conf),
            "content_like_row_count": len(content_like_rows),
            "content_like_low_confidence_count": len(content_like_low_conf),
            "split_line_count": len(splits),
            "truncation_count": len(truncations),
            "ui_chrome_count": len(chrome),
            "code_like_count": len(code_lines),
            "multi_window": multi_window,
            "processes": list(set(processes)),
            "sample_image": str(saved_path) if saved_path else None,
            "extraction_error": extraction_error,
            "failure_labels": [],
        }

        # Assign failure labels
        if len(low_conf) > 0:
            detail["failure_labels"].append("low_confidence")
        if len(splits) > 0:
            detail["failure_labels"].append("split_lines")
        if len(truncations) > 0:
            detail["failure_labels"].append("truncation")
        if len(chrome) > 2:
            detail["failure_labels"].append("ui_chrome_heavy")
        if multi_window:
            detail["failure_labels"].append("multi_window_contamination")
        if len(short_fragments) > len(ocr_rows) * 0.3:
            detail["failure_labels"].append("excessive_short_fragments")

        # Include a few sample OCR rows with bbox and confidence
        detail["sample_ocr_rows"] = []
        for row in ocr_rows[:10]:
            detail["sample_ocr_rows"].append({
                "text": (row["text"] or "")[:120],
                "bbox": [row["bbox_x1"], row["bbox_y1"], row["bbox_x2"], row["bbox_y2"]],
                "confidence": row["confidence"],
            })

        result["sample_details"].append(detail)

    result["ocr_rows_total"] = total_ocr_rows
    result["ocr_rows_short_fragment_count"] = total_short_fragments
    result["ocr_rows_single_symbol_count"] = total_single_symbols
    result["ocr_rows_low_confidence_count"] = total_low_confidence
    result["ocr_content_like_rows_total"] = total_content_like_rows
    result["ocr_content_like_low_confidence_count"] = total_content_like_low_confidence
    result["suspected_same_line_split_count"] = total_split_lines
    result["suspected_long_line_truncation_count"] = total_truncations
    result["suspected_ui_chrome_count"] = total_ui_chrome
    result["code_like_line_count"] = total_code_like

    # Threshold checks. Raw all-row ratios are kept as warnings because
    # full-screen desktop OCR includes real UI chrome: icons, window buttons,
    # taskbar glyphs, and one-character labels. Hard-failing on those rows
    # mistakes noise for information loss. The red gate uses content-like
    # rows after mechanically excluding single-symbol/border chrome rows.
    violations = []
    raw_warnings = []
    if total_ocr_rows > 0:
        if total_low_confidence / total_ocr_rows > THRESHOLD_LOW_CONFIDENCE_RATIO:
            raw_warnings.append(
                f"low_confidence_ratio={total_low_confidence}/{total_ocr_rows}="
                f"{total_low_confidence/total_ocr_rows:.1%} > {THRESHOLD_LOW_CONFIDENCE_RATIO:.0%}"
            )
        if total_short_fragments / total_ocr_rows > THRESHOLD_SHORT_FRAGMENT_RATIO:
            raw_warnings.append(
                f"short_fragment_ratio={total_short_fragments}/{total_ocr_rows}="
                f"{total_short_fragments/total_ocr_rows:.1%} > {THRESHOLD_SHORT_FRAGMENT_RATIO:.0%}"
            )
    if total_content_like_rows > 0:
        content_low_ratio = total_content_like_low_confidence / total_content_like_rows
        if content_low_ratio > THRESHOLD_LOW_CONFIDENCE_RATIO:
            violations.append(
                f"content_like_low_confidence_ratio={total_content_like_low_confidence}/{total_content_like_rows}="
                f"{content_low_ratio:.1%} > {THRESHOLD_LOW_CONFIDENCE_RATIO:.0%}"
            )
    if result["sampled_frames"] > 0:
        multi_ratio = result["frames_with_multi_window_contamination"] / result["sampled_frames"]
        if multi_ratio > THRESHOLD_MULTI_WINDOW_RATIO:
            violations.append(
                f"multi_window_ratio={result['frames_with_multi_window_contamination']}/{result['sampled_frames']}="
                f"{multi_ratio:.1%} > {THRESHOLD_MULTI_WINDOW_RATIO:.0%}"
            )

    result["threshold_violations"] = violations
    result["raw_quality_warnings"] = raw_warnings
    if save_dir and result["sampled_frames"] > 0 and result["sample_images_saved"] == 0:
        result["threshold_violations"].append("sample_image_extraction_all_failed")
        violations = result["threshold_violations"]
    if fresh_only_minutes is not None and result["sampled_frames"] == 0:
        result["threshold_violations"].append(
            f"no_fresh_ocr_samples_within_{fresh_only_minutes}_minutes"
        )
        violations = result["threshold_violations"]
    if (
        fresh_only_minutes is not None
        and result["sampled_frames"] > 0
        and result["frames_without_ocr_rect"] > 0
    ):
        result["threshold_violations"].append(
            f"fresh_ocr_samples_missing_rect_metadata={result['frames_without_ocr_rect']}/{result['sampled_frames']}"
        )
        violations = result["threshold_violations"]
    result["quality_issues_detected"] = len(violations) > 0

    conn.close()
    return result


def format_markdown_report(r: dict) -> str:
    """Format the audit results as a markdown report."""
    lines = []
    p = lines.append

    p("# OCR Quality Audit Report")
    p("")
    p(f"**Generated**: {datetime.now(timezone.utc).isoformat()}")
    p(f"**Database**: `{r['db_path']}`")
    if r["db_mtime"]:
        p(f"**DB mtime**: {r['db_mtime']}")
    p("")

    # Status
    if not r["db_exists"]:
        p("**Status**: BLOCKED -- database missing")
        return "\n".join(lines)

    if r["quality_issues_detected"]:
        p("**Status**: DISCREPANCY -- quality thresholds exceeded")
    else:
        p("**Status**: DONE -- no threshold violations")
    p("")

    # Summary metrics table
    p("## Summary Metrics")
    p("")
    p("| Metric | Value |")
    p("|--------|-------|")
    p(f"| sampled_frames | {r['sampled_frames']} |")
    p(f"| frames_with_active_window_link | {r['frames_with_active_window_link']} |")
    p(f"| frames_without_window_link | {r['frames_without_window_link']} |")
    p(f"| frames_with_ocr_rect | {r['frames_with_ocr_rect']} |")
    p(f"| frames_without_ocr_rect | {r['frames_without_ocr_rect']} |")
    p(f"| db_has_ocr_rect_columns | {r['db_has_ocr_rect_columns']} |")
    p(f"| ocr_rect_reason_counts | {json.dumps(r['ocr_rect_reason_counts'], ensure_ascii=False)} |")
    p(f"| frames_fullscreen (width > {SCREEN_WIDTH_FULLSCREEN_MIN}) | {r['frames_fullscreen']} |")
    p(f"| frames_with_multi_window_contamination | {r['frames_with_multi_window_contamination']} |")
    p(f"| ocr_rows_total | {r['ocr_rows_total']} |")
    p(f"| ocr_rows_short_fragment_count (len <= {SHORT_FRAGMENT_MAX_LEN}) | {r['ocr_rows_short_fragment_count']} |")
    p(f"| ocr_rows_single_symbol_count (len == 1) | {r['ocr_rows_single_symbol_count']} |")
    p(f"| ocr_rows_low_confidence_count (conf < {CONFIDENCE_LOW_THRESHOLD}) | {r['ocr_rows_low_confidence_count']} |")
    p(f"| ocr_content_like_rows_total | {r['ocr_content_like_rows_total']} |")
    p(f"| ocr_content_like_low_confidence_count | {r['ocr_content_like_low_confidence_count']} |")
    p(f"| suspected_same_line_split_count | {r['suspected_same_line_split_count']} |")
    p(f"| suspected_long_line_truncation_count | {r['suspected_long_line_truncation_count']} |")
    p(f"| suspected_ui_chrome_count | {r['suspected_ui_chrome_count']} |")
    p(f"| code_like_line_count | {r['code_like_line_count']} |")
    p("")

    # Backend config
    p("## OCR Backend Configuration")
    p("")
    p("| Key | Value |")
    p("|-----|-------|")
    p(f"| det_limit_side_len_configured | {r['det_limit_side_len_configured'] or 'N/A'} |")
    p(f"| det_limit_side_len_runtime_arg | {r['det_limit_side_len_runtime_arg'] or 'N/A'} |")
    p(f"| backend_id_runtime | {r['backend_id_runtime'] or 'N/A'} |")
    p("")

    # Derived ratios
    if r["ocr_rows_total"] > 0:
        p("## Quality Ratios")
        p("")
        p("| Ratio | Value | Threshold |")
        p("|-------|-------|-----------|")
        lc_ratio = r["ocr_rows_low_confidence_count"] / r["ocr_rows_total"]
        sf_ratio = r["ocr_rows_short_fragment_count"] / r["ocr_rows_total"]
        lc_flag = " **EXCEEDED**" if lc_ratio > THRESHOLD_LOW_CONFIDENCE_RATIO else ""
        sf_flag = " **EXCEEDED**" if sf_ratio > THRESHOLD_SHORT_FRAGMENT_RATIO else ""
        p(f"| low_confidence | {lc_ratio:.1%} | {THRESHOLD_LOW_CONFIDENCE_RATIO:.0%}{lc_flag} |")
        p(f"| short_fragment | {sf_ratio:.1%} | {THRESHOLD_SHORT_FRAGMENT_RATIO:.0%}{sf_flag} |")
        if r["ocr_content_like_rows_total"] > 0:
            cl_ratio = r["ocr_content_like_low_confidence_count"] / r["ocr_content_like_rows_total"]
            cl_flag = " **EXCEEDED**" if cl_ratio > THRESHOLD_LOW_CONFIDENCE_RATIO else ""
            p(f"| content_like_low_confidence | {cl_ratio:.1%} | {THRESHOLD_LOW_CONFIDENCE_RATIO:.0%}{cl_flag} |")
        if r["sampled_frames"] > 0:
            mw_ratio = r["frames_with_multi_window_contamination"] / r["sampled_frames"]
            mw_flag = " **EXCEEDED**" if mw_ratio > THRESHOLD_MULTI_WINDOW_RATIO else ""
            p(f"| multi_window_contamination | {mw_ratio:.1%} | {THRESHOLD_MULTI_WINDOW_RATIO:.0%}{mw_flag} |")
        p("")

    if r.get("raw_quality_warnings"):
        p("## Raw Quality Warnings")
        p("")
        for v in r["raw_quality_warnings"]:
            p(f"- {v}")
        p("")

    # Threshold violations
    if r["threshold_violations"]:
        p("## Threshold Violations")
        p("")
        for v in r["threshold_violations"]:
            p(f"- **{v}**")
        p("")

    # Sampled frames table
    p("## Sampled Frames")
    p("")
    p("| # | frame_id | screenshot | extraction_error | ocr_rect | window_title | process | ocr_rows | short | single | low_conf | splits | trunc | chrome | code | multi_win | failure_labels |")
    p("|---|----------|-----------|------------------|----------|--------------|---------|----------|-------|--------|----------|--------|-------|--------|------|-----------|----------------|")
    for i, d in enumerate(r["sample_details"]):
        img_ref = f"[img]({d['sample_image']})" if d["sample_image"] else "N/A"
        title_short = (d["window_title"] or "N/A")[:40]
        proc_short = (d["process_name"] or "N/A")[:20]
        labels = ", ".join(d["failure_labels"]) if d["failure_labels"] else "--"
        extraction_error = (d.get("extraction_error") or "N/A")[:80]
        rect = d.get("ocr_rect") or {}
        rect_ref = (
            f"{rect.get('reason') or 'missing'}:"
            f"{rect.get('x')},{rect.get('y')},{rect.get('w')}x{rect.get('h')}"
        )
        p(f"| {i+1} | `{d['frame_id'][:16]}...` | {img_ref} | {extraction_error} | {rect_ref} | {title_short} | {proc_short} "
          f"| {d['ocr_row_count']} | {d['short_fragment_count']} | {d['single_symbol_count']} "
          f"| {d['low_confidence_count']} | {d['split_line_count']} | {d['truncation_count']} "
          f"| {d['ui_chrome_count']} | {d['code_like_count']} | {'Y' if d['multi_window'] else 'N'} "
          f"| {labels} |")
    p("")

    # Detailed per-frame OCR rows (for top offenders)
    p("## Per-Frame OCR Detail (top quality issues)")
    p("")

    # Sort by total issue count descending
    sorted_details = sorted(
        r["sample_details"],
        key=lambda d: (d["low_confidence_count"] + d["split_line_count"] +
                       d["truncation_count"] + d["ui_chrome_count"]),
        reverse=True,
    )

    for d in sorted_details[:20]:
        if not d["failure_labels"]:
            continue
        p(f"### Frame `{d['frame_id']}`")
        p(f"- **Source**: `{d['video_path']}` offset={d['offset_ms']}ms")
        p(f"- **Window**: {d['window_title'] or 'N/A'}")
        p(f"- **Process**: {d['process_name'] or 'N/A'}")
        rect = d.get("ocr_rect") or {}
        p(
            "- **OCR rect**: "
            f"reason={rect.get('reason') or 'missing'}, "
            f"x={rect.get('x')}, y={rect.get('y')}, "
            f"w={rect.get('w')}, h={rect.get('h')}"
        )
        if d["sample_image"]:
            p(f"- **Sample image**: `{d['sample_image']}`")
        if d.get("extraction_error"):
            p(f"- **Extraction error**: `{d['extraction_error']}`")
        p(f"- **Failure labels**: {', '.join(d['failure_labels'])}")
        p(f"- **OCR rows** ({d['ocr_row_count']} total):")
        p("")
        p("  | text | bbox | confidence |")
        p("  |------|------|------------|")
        for row in d["sample_ocr_rows"]:
            text_esc = row["text"].replace("|", "\\|")[:80]
            bbox_str = f"({row['bbox'][0]},{row['bbox'][1]})-({row['bbox'][2]},{row['bbox'][3]})"
            conf_str = f"{row['confidence']:.3f}" if row["confidence"] is not None else "N/A"
            p(f"  | {text_esc} | {bbox_str} | {conf_str} |")
        p("")

    return "\n".join(lines)


def main():
    args = parse_args()
    data_root = args.data_root.resolve()
    db_path = data_root / "screen_memory" / "screen_memory.db"

    if not db_path.exists():
        print(f"[ERROR] database missing: {db_path}", file=sys.stderr)
        sys.exit(1)

    result = run_audit(data_root, args.sample, args.window_title_filter,
                       args.process_filter, args.save_samples, args.fresh_only_minutes)

    # Always print summary to stdout
    print(f"sampled_frames: {result['sampled_frames']}")
    print(f"frames_with_active_window_link: {result['frames_with_active_window_link']}")
    print(f"frames_without_window_link: {result['frames_without_window_link']}")
    print(f"frames_with_ocr_rect: {result['frames_with_ocr_rect']}")
    print(f"frames_without_ocr_rect: {result['frames_without_ocr_rect']}")
    print(f"db_has_ocr_rect_columns: {result['db_has_ocr_rect_columns']}")
    print(f"ocr_rect_reason_counts: {json.dumps(result['ocr_rect_reason_counts'], ensure_ascii=False)}")
    print(f"frames_fullscreen: {result['frames_fullscreen']}")
    print(f"frames_with_multi_window_contamination: {result['frames_with_multi_window_contamination']}")
    print(f"ocr_rows_total: {result['ocr_rows_total']}")
    print(f"ocr_rows_short_fragment_count: {result['ocr_rows_short_fragment_count']}")
    print(f"ocr_rows_single_symbol_count: {result['ocr_rows_single_symbol_count']}")
    print(f"ocr_rows_low_confidence_count: {result['ocr_rows_low_confidence_count']}")
    print(f"suspected_same_line_split_count: {result['suspected_same_line_split_count']}")
    print(f"suspected_long_line_truncation_count: {result['suspected_long_line_truncation_count']}")
    print(f"suspected_ui_chrome_count: {result['suspected_ui_chrome_count']}")
    print(f"code_like_line_count: {result['code_like_line_count']}")
    print(f"det_limit_side_len_configured: {result['det_limit_side_len_configured']}")
    print(f"det_limit_side_len_runtime_arg: {result['det_limit_side_len_runtime_arg']}")
    print(f"backend_id_runtime: {result['backend_id_runtime']}")
    print(f"sample_images_saved: {result['sample_images_saved']}")
    print(f"sample_extraction_failures: {result['sample_extraction_failures']}")

    if result["threshold_violations"]:
        print("\n[WARN] Threshold violations:")
        for v in result["threshold_violations"]:
            print(f"  - {v}")

    # Write markdown if requested
    if args.out:
        md = format_markdown_report(result)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(md, encoding="utf-8")
        print(f"\nReport written to: {args.out}")

    # Exit code
    if result["quality_issues_detected"]:
        sys.exit(2)
    sys.exit(0)


if __name__ == "__main__":
    main()
