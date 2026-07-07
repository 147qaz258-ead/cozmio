"""Build an inspectable image-vs-OCR evidence pack.

This audit does not decide semantic correctness. It extracts real frame images,
draws OCR boxes, crops the runtime OCR ROI, and reports mechanical counts so a
human reviewer can distinguish capture/ROI problems from OCR recognition
problems.

Exit codes:
  0 = evidence pack written
  1 = database missing or no samples
  2 = evidence extraction failed for every sampled frame
"""

import argparse
import json
import os
import sqlite3
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

from PIL import Image, ImageDraw


LOW_CONFIDENCE_THRESHOLD = 0.5
SHORT_FRAGMENT_MAX_LEN = 3
LINE_Y_TOLERANCE = 12


def parse_args():
    default_root = os.environ.get("LOCALAPPDATA", "")
    p = argparse.ArgumentParser(description="Create OCR image alignment evidence")
    p.add_argument(
        "--data-root",
        type=Path,
        default=Path(default_root) / "cozmio" if default_root else Path("."),
    )
    p.add_argument("--sample", type=int, default=8)
    p.add_argument("--fresh-only-minutes", type=int, default=None)
    p.add_argument("--window-title-filter", type=str, default=None)
    p.add_argument("--process-filter", type=str, default=None)
    p.add_argument(
        "--out-dir",
        type=Path,
        default=Path("verification") / "ocr_alignment",
    )
    p.add_argument("--out", type=Path, default=None)
    p.add_argument(
        "--order",
        choices=["latest", "random"],
        default="latest",
        help="Sample order from matching OCR frames",
    )
    return p.parse_args()


def table_columns(cur, table_name: str) -> set[str]:
    cur.execute(f"PRAGMA table_info({table_name})")
    return {row[1] for row in cur.fetchall()}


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


def extract_frame_image(
    data_root: Path,
    frame: dict,
    out_dir: Path,
    video_min_offsets: dict,
) -> tuple[Path | None, str | None]:
    video_path = frame["video_path"]
    storage_kind = frame.get("storage_kind") or "mp4"

    if storage_kind == "jpeg_sequence":
        base, err = resolve_video_path(data_root, video_path)
        if err:
            return None, err
        frame_index = (int(frame["offset_ms"]) // 1000) + 1
        candidate = base / f"{frame_index:06d}.jpg"
        if candidate.exists():
            return candidate, None
        return None, f"jpeg_frame_not_found:{candidate}"

    video_full, resolve_error = resolve_video_path(data_root, video_path)
    if resolve_error:
        return None, resolve_error

    min_offset = video_min_offsets.get(video_path, 0)
    local_offset_ms = max(0, int(frame["offset_ms"]) - int(min_offset or 0))
    out_file = out_dir / f"{frame['frame_id']}_frame.png"
    if out_file.exists():
        return out_file, None

    try:
        result = subprocess.run(
            [
                "ffmpeg",
                "-y",
                "-ss",
                f"{local_offset_ms / 1000.0:.3f}",
                "-i",
                str(video_full),
                "-frames:v",
                "1",
                "-q:v",
                "2",
                str(out_file),
            ],
            capture_output=True,
            timeout=30,
        )
        if result.returncode == 0 and out_file.exists():
            return out_file, None
        stderr = result.stderr.decode("utf-8", errors="replace")[:300]
        return None, f"ffmpeg_exit_{result.returncode}:{stderr}"
    except subprocess.TimeoutExpired:
        return None, "ffmpeg_timeout"
    except FileNotFoundError:
        return None, "ffmpeg_not_found"


def sample_frames(cur, args, has_ocr_rect: bool, has_window_rect: bool) -> list[dict]:
    where = [
        "(f.ocr_status = 'done' OR (f.ocr_status = 'skipped_duplicate' AND f.ocr_inherited_from_frame_id IS NOT NULL))",
        "EXISTS (SELECT 1 FROM ocr_lines ol WHERE ol.frame_id = COALESCE(f.ocr_inherited_from_frame_id, f.frame_id))",
    ]
    params = []
    if args.window_title_filter:
        where.append("we.window_title LIKE ?")
        params.append(f"%{args.window_title_filter}%")
    if args.process_filter:
        where.append("we.process_name LIKE ?")
        params.append(f"%{args.process_filter}%")
    if args.fresh_only_minutes is not None:
        cutoff = int((datetime.now(timezone.utc).timestamp() - args.fresh_only_minutes * 60) * 1000)
        where.append("f.timestamp_ms >= ?")
        params.append(cutoff)

    ocr_rect = (
        "f.ocr_rect_x, f.ocr_rect_y, f.ocr_rect_w, f.ocr_rect_h, f.ocr_rect_reason"
        if has_ocr_rect
        else "NULL AS ocr_rect_x, NULL AS ocr_rect_y, NULL AS ocr_rect_w, NULL AS ocr_rect_h, NULL AS ocr_rect_reason"
    )
    win_rect = (
        "we.screen_rect_x, we.screen_rect_y, we.screen_rect_w, we.screen_rect_h"
        if has_window_rect
        else "NULL AS screen_rect_x, NULL AS screen_rect_y, NULL AS screen_rect_w, NULL AS screen_rect_h"
    )
    order = "RANDOM()" if args.order == "random" else "f.timestamp_ms DESC"
    sql = f"""
        SELECT f.frame_id, COALESCE(f.ocr_inherited_from_frame_id, f.frame_id) AS ocr_source_frame_id,
               f.ocr_status, f.ocr_inherited_from_frame_id,
               f.timestamp_ms, f.video_path, f.offset_ms, f.segment_id,
               f.window_event_id, f.storage_kind,
               {ocr_rect},
               we.window_title, we.process_name, we.pid,
               {win_rect}
        FROM frames f
        LEFT JOIN window_events we ON f.window_event_id = we.event_id
        WHERE {" AND ".join(where)}
        ORDER BY {order}
        LIMIT ?
    """
    params.append(args.sample)
    cur.execute(sql, params)
    cols = [d[0] for d in cur.description]
    return [dict(zip(cols, row)) for row in cur.fetchall()]


def get_ocr_rows(cur, frame_id: str) -> list[dict]:
    cur.execute(
        """
        SELECT source_rowid, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence
        FROM ocr_lines
        WHERE frame_id = ?
        ORDER BY bbox_y1, bbox_x1
        """,
        (frame_id,),
    )
    cols = [d[0] for d in cur.description]
    return [dict(zip(cols, row)) for row in cur.fetchall()]


def rect_from_frame(frame: dict) -> tuple[int, int, int, int] | None:
    values = [frame.get("ocr_rect_x"), frame.get("ocr_rect_y"), frame.get("ocr_rect_w"), frame.get("ocr_rect_h")]
    if any(v is None for v in values):
        return None
    x, y, w, h = [int(v) for v in values]
    if w <= 0 or h <= 0:
        return None
    return x, y, w, h


def row_center(row: dict) -> tuple[float, float] | None:
    vals = [row.get("bbox_x1"), row.get("bbox_y1"), row.get("bbox_x2"), row.get("bbox_y2")]
    if any(v is None for v in vals):
        return None
    x1, y1, x2, y2 = [float(v) for v in vals]
    return (x1 + x2) / 2.0, (y1 + y2) / 2.0


def row_inside_rect(row: dict, rect: tuple[int, int, int, int] | None) -> bool:
    if rect is None:
        return False
    center = row_center(row)
    if center is None:
        return False
    x, y, w, h = rect
    cx, cy = center
    return x <= cx <= x + w and y <= cy <= y + h


def row_kind(row: dict) -> str:
    text = (row.get("text") or "").strip()
    conf = row.get("confidence")
    if conf is not None and conf < LOW_CONFIDENCE_THRESHOLD:
        return "low_confidence"
    if text and len(text) <= SHORT_FRAGMENT_MAX_LEN:
        return "short_fragment"
    return "normal"


def draw_overlay(image_path: Path, rows: list[dict], rect, out_path: Path) -> None:
    image = Image.open(image_path).convert("RGB")
    draw = ImageDraw.Draw(image)
    if rect:
        x, y, w, h = rect
        draw.rectangle([x, y, x + w, y + h], outline=(0, 128, 255), width=4)
    for row in rows:
        vals = [row.get("bbox_x1"), row.get("bbox_y1"), row.get("bbox_x2"), row.get("bbox_y2")]
        if any(v is None for v in vals):
            continue
        x1, y1, x2, y2 = [int(v) for v in vals]
        kind = row_kind(row)
        color = {
            "normal": (0, 190, 90),
            "short_fragment": (255, 165, 0),
            "low_confidence": (255, 60, 60),
        }[kind]
        draw.rectangle([x1, y1, x2, y2], outline=color, width=2)
    image.save(out_path)


def crop_roi(image_path: Path, rect, out_path: Path) -> Path | None:
    if rect is None:
        return None
    image = Image.open(image_path).convert("RGB")
    x, y, w, h = rect
    x1 = max(0, x)
    y1 = max(0, y)
    x2 = min(image.width, x + w)
    y2 = min(image.height, y + h)
    if x2 <= x1 or y2 <= y1:
        return None
    image.crop((x1, y1, x2, y2)).save(out_path)
    return out_path


def group_lines(rows: list[dict]) -> list[str]:
    grouped: list[list[dict]] = []
    for row in rows:
        if row.get("bbox_y1") is None:
            continue
        placed = False
        for group in grouped:
            base_y = group[0]["bbox_y1"]
            if abs(row["bbox_y1"] - base_y) <= LINE_Y_TOLERANCE:
                group.append(row)
                placed = True
                break
        if not placed:
            grouped.append([row])
    lines = []
    for group in grouped:
        group.sort(key=lambda r: (r.get("bbox_x1") is None, r.get("bbox_x1") or 0))
        text = " ".join((r.get("text") or "").strip() for r in group if (r.get("text") or "").strip())
        if text:
            lines.append(text)
    return lines


def summarize_rows(rows: list[dict], rect) -> dict:
    inside = [r for r in rows if row_inside_rect(r, rect)]
    outside = [r for r in rows if not row_inside_rect(r, rect)]

    def counts(items):
        low = [r for r in items if r.get("confidence") is not None and r["confidence"] < LOW_CONFIDENCE_THRESHOLD]
        short = [r for r in items if (r.get("text") or "").strip() and len((r.get("text") or "").strip()) <= SHORT_FRAGMENT_MAX_LEN]
        single = [r for r in items if (r.get("text") or "").strip() and len((r.get("text") or "").strip()) == 1]
        return {
            "rows": len(items),
            "low_confidence": len(low),
            "short_fragments": len(short),
            "single_symbols": len(single),
        }

    return {
        "all": counts(rows),
        "inside_roi": counts(inside),
        "outside_roi": counts(outside),
    }


def rel(path: Path, base: Path) -> str:
    try:
        return str(path.relative_to(base))
    except ValueError:
        return str(path)


def format_report(result: dict, repo_root: Path) -> str:
    lines = []
    p = lines.append
    p("# OCR Alignment Evidence Report")
    p("")
    p(f"**Generated**: {result['generated_at']}")
    p(f"**Database**: `{result['db_path']}`")
    p(f"**Sampled frames**: {result['sampled_frames']}")
    p(f"**Images extracted**: {result['images_extracted']}")
    p("")
    p("## Legend")
    p("")
    p("- Blue rectangle: runtime OCR ROI (`ocr_rect_*`).")
    p("- Green boxes: normal OCR rows.")
    p("- Orange boxes: short fragments (`len(text) <= 3`).")
    p("- Red boxes: low confidence (`confidence < 0.5`).")
    p("")
    p("## Samples")
    p("")
    for i, sample in enumerate(result["samples"], start=1):
        p(f"### {i}. `{sample['frame_id']}`")
        p("")
        p(f"- Window: {sample.get('window_title') or 'N/A'}")
        p(f"- Process: {sample.get('process_name') or 'N/A'}")
        p(f"- OCR rect: {sample['ocr_rect']}")
        p(f"- Window rect: {sample['window_rect']}")
        p(f"- Extraction error: {sample.get('extraction_error') or 'N/A'}")
        p(f"- Counts: `{json.dumps(sample['counts'], ensure_ascii=False)}`")
        if sample.get("image"):
            p(f"- Original: [{Path(sample['image']).name}]({rel(Path(sample['image']), repo_root)})")
        if sample.get("overlay"):
            p(f"- Overlay: [{Path(sample['overlay']).name}]({rel(Path(sample['overlay']), repo_root)})")
        if sample.get("roi_crop"):
            p(f"- ROI crop: [{Path(sample['roi_crop']).name}]({rel(Path(sample['roi_crop']), repo_root)})")
        p("")
        p("OCR reconstructed lines:")
        p("")
        if sample["lines"]:
            for line in sample["lines"][:24]:
                p(f"- {line}")
        else:
            p("- N/A")
        p("")
        p("Lowest-confidence / shortest rows:")
        p("")
        p("| text | bbox | confidence | kind | in_roi |")
        p("|------|------|------------|------|--------|")
        for row in sample["notable_rows"][:20]:
            text = (row["text"] or "").replace("|", "\\|")[:80]
            bbox = row["bbox"]
            conf = "N/A" if row["confidence"] is None else f"{row['confidence']:.3f}"
            p(f"| {text} | {bbox} | {conf} | {row['kind']} | {row['in_roi']} |")
        p("")
    return "\n".join(lines)


def main() -> int:
    args = parse_args()
    data_root = args.data_root.resolve()
    repo_root = Path.cwd().resolve()
    db_path = data_root / "screen_memory" / "screen_memory.db"
    if not db_path.exists():
        print(f"[ERROR] database missing: {db_path}", file=sys.stderr)
        return 1

    args.out_dir.mkdir(parents=True, exist_ok=True)
    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    cur = conn.cursor()
    frame_cols = table_columns(cur, "frames")
    window_cols = table_columns(cur, "window_events")
    has_ocr_rect = {"ocr_rect_x", "ocr_rect_y", "ocr_rect_w", "ocr_rect_h", "ocr_rect_reason"}.issubset(frame_cols)
    has_window_rect = {"screen_rect_x", "screen_rect_y", "screen_rect_w", "screen_rect_h"}.issubset(window_cols)

    cur.execute("SELECT video_path, MIN(offset_ms) FROM frames GROUP BY video_path")
    video_min_offsets = {row[0]: row[1] for row in cur.fetchall() if row[0]}

    frames = sample_frames(cur, args, has_ocr_rect, has_window_rect)
    samples = []
    extracted = 0
    for frame in frames:
        frame = dict(frame)
        ocr_source_frame_id = frame.get("ocr_source_frame_id") or frame["frame_id"]
        rows = get_ocr_rows(cur, ocr_source_frame_id)
        rect = rect_from_frame(frame)
        image_path, extraction_error = extract_frame_image(data_root, frame, args.out_dir, video_min_offsets)
        overlay_path = None
        roi_path = None
        if image_path:
            extracted += 1
            overlay_path = args.out_dir / f"{frame['frame_id']}_overlay.png"
            draw_overlay(image_path, rows, rect, overlay_path)
            roi_candidate = args.out_dir / f"{frame['frame_id']}_roi.png"
            roi_path = crop_roi(image_path, rect, roi_candidate)

        sorted_notable = sorted(
            rows,
            key=lambda r: (
                0 if row_kind(r) == "low_confidence" else 1 if row_kind(r) == "short_fragment" else 2,
                r.get("confidence") if r.get("confidence") is not None else 9,
                len((r.get("text") or "").strip()),
            ),
        )
        notable = []
        for row in sorted_notable[:30]:
            notable.append(
                {
                    "text": row.get("text") or "",
                    "bbox": [row.get("bbox_x1"), row.get("bbox_y1"), row.get("bbox_x2"), row.get("bbox_y2")],
                    "confidence": row.get("confidence"),
                    "kind": row_kind(row),
                    "in_roi": row_inside_rect(row, rect),
                }
            )

        samples.append(
            {
                "frame_id": frame["frame_id"],
                "ocr_source_frame_id": ocr_source_frame_id,
                "ocr_status": frame.get("ocr_status"),
                "ocr_inherited_from_frame_id": frame.get("ocr_inherited_from_frame_id"),
                "timestamp_ms": frame["timestamp_ms"],
                "video_path": frame["video_path"],
                "offset_ms": frame["offset_ms"],
                "window_title": frame.get("window_title"),
                "process_name": frame.get("process_name"),
                "ocr_rect": {
                    "x": frame.get("ocr_rect_x"),
                    "y": frame.get("ocr_rect_y"),
                    "w": frame.get("ocr_rect_w"),
                    "h": frame.get("ocr_rect_h"),
                    "reason": frame.get("ocr_rect_reason"),
                },
                "window_rect": {
                    "x": frame.get("screen_rect_x"),
                    "y": frame.get("screen_rect_y"),
                    "w": frame.get("screen_rect_w"),
                    "h": frame.get("screen_rect_h"),
                },
                "image": str(image_path) if image_path else None,
                "overlay": str(overlay_path) if overlay_path else None,
                "roi_crop": str(roi_path) if roi_path else None,
                "extraction_error": extraction_error,
                "counts": summarize_rows(rows, rect),
                "lines": group_lines(rows),
                "notable_rows": notable,
            }
        )

    conn.close()
    result = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "db_path": str(db_path),
        "sampled_frames": len(frames),
        "images_extracted": extracted,
        "samples": samples,
    }
    json_path = args.out_dir / "alignment.json"
    json_path.write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding="utf-8")
    report = format_report(result, repo_root)
    out_path = args.out or (args.out_dir / "alignment.md")
    out_path.write_text(report, encoding="utf-8")

    print(f"sampled_frames: {len(frames)}")
    print(f"images_extracted: {extracted}")
    print(f"report: {out_path}")
    print(f"json: {json_path}")
    if len(frames) == 0:
        return 1
    if extracted == 0:
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
