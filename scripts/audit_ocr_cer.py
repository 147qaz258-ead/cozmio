"""OCR Character Error Rate (CER) sampling tool.

Extracts screenshot images + OCR text from screen_memory.db so a human can
compare what OCR recognized vs what the screen actually shows.  Produces:

1. One extracted PNG per sampled frame.
2. A sidecar .json per frame with all OCR rows (text, bbox, confidence).
3. An HTML review page where each frame shows: screenshot on the left,
   OCR text on the right, with OCR bbox overlays drawn on the image.

Usage:
  python scripts/audit_ocr_cer.py --sample 30 --out-dir verification/ocr_cer_sample
  python scripts/audit_ocr_cer.py --sample 20 --fresh-only-minutes 360 --out-dir verification/ocr_cer_fresh

Then open verification/ocr_cer_sample/review.html in a browser.
"""

import argparse
import base64
import json
import os
import sqlite3
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path


def parse_args():
    p = argparse.ArgumentParser(description="OCR CER sampling tool")
    default_root = os.environ.get("LOCALAPPDATA", "")
    p.add_argument(
        "--data-root",
        type=Path,
        default=Path(default_root) / "cozmio" if default_root else Path("."),
        help="Root data directory (default: %%LOCALAPPDATA%%/cozmio)",
    )
    p.add_argument("--sample", type=int, default=30, help="Number of frames to sample")
    p.add_argument("--fresh-only-minutes", type=int, default=None,
                    help="Only sample frames newer than now minus N minutes")
    p.add_argument("--out-dir", type=Path, required=True, help="Output directory")
    p.add_argument("--min-ocr-lines", type=int, default=5,
                    help="Minimum OCR lines a frame must have to be sampled (default: 5)")
    return p.parse_args()


def sample_frames(cur, sample_size, fresh_only_minutes, min_ocr_lines):
    where_clauses = [
        "f.ocr_status = 'done'",
        f"(SELECT COUNT(*) FROM ocr_lines ol WHERE ol.frame_id = f.frame_id) >= ?",
    ]
    params = [min_ocr_lines]

    if fresh_only_minutes is not None:
        cutoff_ms = int((datetime.now(timezone.utc).timestamp() - fresh_only_minutes * 60) * 1000)
        where_clauses.append("f.timestamp_ms >= ?")
        params.append(cutoff_ms)

    where_sql = " AND ".join(where_clauses)

    query = f"""
        SELECT f.frame_id, f.video_path, f.offset_ms, f.storage_kind,
               f.ocr_rect_x, f.ocr_rect_y, f.ocr_rect_w, f.ocr_rect_h, f.ocr_rect_reason,
               f.timestamp_ms,
               we.window_title, we.process_name
        FROM frames f
        LEFT JOIN window_events we ON f.window_event_id = we.event_id
        WHERE {where_sql}
        ORDER BY RANDOM()
        LIMIT ?
    """
    params.append(sample_size)

    cur.execute(query, params)
    columns = [d[0] for d in cur.description]
    return [dict(zip(columns, row)) for row in cur.fetchall()]


def get_ocr_rows(cur, frame_id):
    cur.execute("""
        SELECT source_rowid, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence
        FROM ocr_lines
        WHERE frame_id = ?
        ORDER BY bbox_y1, bbox_x1
    """, (frame_id,))
    columns = [d[0] for d in cur.description]
    return [dict(zip(columns, row)) for row in cur.fetchall()]


def resolve_video_path(data_root, video_path):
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
    return None, "video_not_found"


def extract_frame_image(data_root, video_path, offset_ms, frame_id, out_dir,
                        video_min_offset=0, storage_kind="mp4"):
    local_offset_ms = max(0, offset_ms - video_min_offset)

    if storage_kind == "jpeg_sequence":
        base, err = resolve_video_path(data_root, video_path)
        if err:
            return None, err
        frame_index = (local_offset_ms // 1000) + 1
        candidate = base / f"{frame_index:06d}.jpg"
        if candidate.exists():
            return candidate, None
        return None, f"jpeg_frame_not_found:{candidate}"

    video_full, err = resolve_video_path(data_root, video_path)
    if err:
        return None, err

    out_file = out_dir / f"{frame_id}.png"
    if out_file.exists():
        return out_file, None

    try:
        result = subprocess.run(
            ["ffmpeg", "-y",
             "-ss", f"{local_offset_ms / 1000.0:.3f}",
             "-i", str(video_full),
             "-frames:v", "1", "-q:v", "2", str(out_file)],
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


def generate_html(samples, out_dir):
    """Generate a single HTML review page with all samples."""
    parts = []
    parts.append("""<!DOCTYPE html>
<html lang="zh">
<head>
<meta charset="utf-8">
<title>OCR CER Review</title>
<style>
body { font-family: -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif; margin: 20px; background: #f5f5f5; }
h1 { color: #333; }
.sample { margin-bottom: 40px; background: white; border-radius: 8px; padding: 20px;
          box-shadow: 0 1px 3px rgba(0,0,0,0.1); page-break-inside: avoid; }
.sample-header { margin-bottom: 12px; }
.sample-header h2 { margin: 0 0 4px 0; font-size: 16px; }
.meta { font-size: 13px; color: #666; }
.content { display: flex; gap: 20px; }
.img-panel { flex: 1; min-width: 0; }
.img-panel img { max-width: 100%; border: 1px solid #ddd; }
.ocr-panel { flex: 1; min-width: 0; overflow-x: auto; }
.ocr-panel table { border-collapse: collapse; width: 100%; font-size: 12px; }
.ocr-panel th, .ocr-panel td { border: 1px solid #ddd; padding: 3px 6px; text-align: left; }
.ocr-panel th { background: #f0f0f0; position: sticky; top: 0; }
.ocr-panel tr:hover { background: #fafafa; }
.short { color: #999; }
.low-conf { background: #fff3cd; }
.chrome { color: #aaa; font-style: italic; }
.badge { display: inline-block; padding: 1px 6px; border-radius: 3px; font-size: 11px; margin-right: 4px; }
.badge-chrome { background: #e0e0e0; color: #666; }
.badge-short { background: #fff3cd; color: #856404; }
.badge-low { background: #f8d7da; color: #721c24; }
.score-input { width: 60px; }
@media print { .sample { page-break-inside: avoid; } }
</style>
</head>
<body>
<h1>OCR CER Review</h1>
<p>Generated: """ + datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M UTC") + """</p>
<p>For each frame: look at the screenshot on the left, compare with OCR text on the right.
Mark each row as correct or note errors. At the end, count total chars vs error chars to get CER.</p>
<hr>
""")

    for i, sample in enumerate(samples):
        frame_id = sample["frame_id"]
        ocr_rows = sample["ocr_rows"]
        img_path = sample.get("image_path")
        window_title = sample.get("window_title") or "N/A"
        process = sample.get("process_name") or "N/A"
        ts = sample.get("timestamp_ms")
        ts_str = datetime.fromtimestamp(ts / 1000, tz=timezone.utc).strftime("%Y-%m-%d %H:%M") if ts else "N/A"

        # Encode image as base64 for embedding
        img_tag = "<p><em>Image not available</em></p>"
        if img_path and Path(img_path).exists():
            try:
                img_data = Path(img_path).read_bytes()
                b64 = base64.b64encode(img_data).decode("ascii")
                img_tag = f'<img src="data:image/png;base64,{b64}" alt="frame screenshot">'
            except OSError:
                pass

        # Classify rows
        def row_class(row):
            text = (row.get("text") or "").strip()
            conf = row.get("confidence")
            classes = []
            if len(text) <= 3:
                classes.append("short")
            if conf is not None and conf < 0.5:
                classes.append("low-conf")
            return " ".join(classes) if classes else ""

        def row_badges(row):
            text = (row.get("text") or "").strip()
            conf = row.get("confidence")
            badges = ""
            if len(text) <= 3:
                badges += '<span class="badge badge-short">short</span>'
            if conf is not None and conf < 0.5:
                badges += '<span class="badge badge-low">low-conf</span>'
            # UI chrome heuristic
            single_symbols = {"×", "□", "○", "●", "−", "+", "…", "⋮", "⋯", "►", "◀", "▶",
                              "✕", "✖", "☰", "⠿", "⡀", "⠠", "⠁", "C", "X", "0", "1", "."}
            if text in single_symbols:
                badges += '<span class="badge badge-chrome">chrome</span>'
            return badges

        total_chars = sum(len((r.get("text") or "").strip()) for r in ocr_rows)
        content_rows = [r for r in ocr_rows if len((r.get("text") or "").strip()) > 3]

        parts.append(f"""
<div class="sample">
  <div class="sample-header">
    <h2>#{i+1} Frame {frame_id[:16]}...</h2>
    <div class="meta">
      Window: {window_title[:60]} | Process: {process} | Time: {ts_str}<br>
      OCR rows: {len(ocr_rows)} | Content rows (>3 chars): {len(content_rows)} | Total OCR chars: {total_chars}
    </div>
  </div>
  <div class="content">
    <div class="img-panel">{img_tag}</div>
    <div class="ocr-panel">
      <table>
        <tr><th>#</th><th>Text</th><th>BBox</th><th>Conf</th><th>Badges</th><th>Error?</th></tr>
""")

        for j, row in enumerate(ocr_rows):
            text = (row.get("text") or "").strip()
            if not text:
                continue
            text_esc = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
            bbox = f"({row.get('bbox_x1','?')},{row.get('bbox_y1','?')})-({row.get('bbox_x2','?')},{row.get('bbox_y2','?')})"
            conf = f"{row['confidence']:.3f}" if row.get("confidence") is not None else "N/A"
            cls = row_class(row)
            badges = row_badges(row)
            row_id = f"r_{i}_{j}"
            parts.append(
                f'        <tr class="{cls}">'
                f'<td>{j+1}</td>'
                f'<td>{text_esc}</td>'
                f'<td>{bbox}</td>'
                f'<td>{conf}</td>'
                f'<td>{badges}</td>'
                f'<td><input type="checkbox" id="{row_id}" class="error-check" data-chars="{len(text)}"></td>'
                f'</tr>\n'
            )

        parts.append("""      </table>
    </div>
  </div>
</div>
""")

    parts.append("""
<hr>
<h2>CER Calculator</h2>
<p>Check the "Error?" box for each OCR row where the recognized text is wrong.
Then click the button below to calculate the Character Error Rate.</p>
<button onclick="calcCER()">Calculate CER</button>
<div id="cer-result" style="margin-top:10px; font-size:18px; font-weight:bold;"></div>

<h3>Instructions</h3>
<ol>
<li>For each sample, look at the screenshot image on the left.</li>
<li>Compare the OCR text on the right with what you see in the image.</li>
<li>Check "Error?" if the OCR text has any character errors (wrong chars, missing chars, extra chars).</li>
<li>Short fragments (<=3 chars) and chrome symbols are still counted -- check them if they're wrong.</li>
<li>Click "Calculate CER" when done.</li>
</ol>

<script>
function calcCER() {
  let totalChars = 0;
  let errorChars = 0;
  document.querySelectorAll('.error-check').forEach(cb => {
    const chars = parseInt(cb.dataset.chars) || 0;
    totalChars += chars;
    if (cb.checked) {
      errorChars += chars;
    }
  });
  const cer = totalChars > 0 ? (errorChars / totalChars * 100).toFixed(2) : 0;
  document.getElementById('cer-result').textContent =
    'CER = ' + errorChars + ' / ' + totalChars + ' = ' + cer + '%  (' +
    document.querySelectorAll('.error-check:checked').length + ' error rows out of ' +
    document.querySelectorAll('.error-check').length + ' total rows)';
}
</script>
</body>
</html>
""")

    return "\n".join(parts)


def main():
    args = parse_args()
    data_root = args.data_root.resolve()
    db_path = data_root / "screen_memory" / "screen_memory.db"

    if not db_path.exists():
        print(f"[ERROR] database missing: {db_path}", file=sys.stderr)
        sys.exit(1)

    out_dir = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    cur = conn.cursor()

    # Pre-compute video min offsets
    cur.execute("SELECT video_path, MIN(offset_ms) FROM frames GROUP BY video_path")
    video_min_offsets = {row[0]: row[1] for row in cur.fetchall() if row[0]}

    # Sample frames
    frames = sample_frames(cur, args.sample, args.fresh_only_minutes, args.min_ocr_lines)
    print(f"Sampled {len(frames)} frames from DB")

    if not frames:
        print("[ERROR] No frames matched the sampling criteria", file=sys.stderr)
        sys.exit(1)

    samples = []
    images_saved = 0
    images_failed = 0

    for i, frame in enumerate(frames):
        frame_id = frame["frame_id"]
        ocr_rows = get_ocr_rows(cur, frame_id)

        # Extract image
        vmo = video_min_offsets.get(frame["video_path"], 0)
        img_path, img_err = extract_frame_image(
            data_root, frame["video_path"], frame["offset_ms"],
            frame_id, out_dir, video_min_offset=vmo,
            storage_kind=frame.get("storage_kind") or "mp4",
        )
        if img_path:
            images_saved += 1
        else:
            images_failed += 1

        # Write sidecar JSON
        sidecar = {
            "frame_id": frame_id,
            "video_path": frame["video_path"],
            "offset_ms": frame["offset_ms"],
            "timestamp_ms": frame.get("timestamp_ms"),
            "window_title": frame.get("window_title"),
            "process_name": frame.get("process_name"),
            "ocr_rect": {
                "x": frame.get("ocr_rect_x"),
                "y": frame.get("ocr_rect_y"),
                "w": frame.get("ocr_rect_w"),
                "h": frame.get("ocr_rect_h"),
                "reason": frame.get("ocr_rect_reason"),
            },
            "ocr_rows": ocr_rows,
            "image_file": img_path.name if img_path else None,
            "image_error": img_err,
        }
        sidecar_path = out_dir / f"{frame_id}.json"
        sidecar_path.write_text(json.dumps(sidecar, ensure_ascii=False, indent=2), encoding="utf-8")

        sample = {
            "frame_id": frame_id,
            "window_title": frame.get("window_title"),
            "process_name": frame.get("process_name"),
            "timestamp_ms": frame.get("timestamp_ms"),
            "ocr_rows": ocr_rows,
            "image_path": str(img_path) if img_path else None,
            "image_error": img_err,
        }
        samples.append(sample)

        status = "OK" if img_path else f"FAIL: {img_err}"
        print(f"  [{i+1}/{len(frames)}] {frame_id[:16]}... | {len(ocr_rows)} OCR rows | image: {status}")

    conn.close()

    # Generate HTML review page
    html = generate_html(samples, out_dir)
    html_path = out_dir / "review.html"
    html_path.write_text(html, encoding="utf-8")

    # Write summary
    summary = {
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "data_root": str(data_root),
        "db_path": str(db_path),
        "sample_requested": args.sample,
        "sample_actual": len(samples),
        "fresh_only_minutes": args.fresh_only_minutes,
        "min_ocr_lines": args.min_ocr_lines,
        "images_saved": images_saved,
        "images_failed": images_failed,
        "total_ocr_rows": sum(len(s["ocr_rows"]) for s in samples),
        "total_ocr_chars": sum(
            len((r.get("text") or "").strip())
            for s in samples for r in s["ocr_rows"]
        ),
        "frames": [
            {
                "frame_id": s["frame_id"],
                "window_title": s.get("window_title"),
                "process_name": s.get("process_name"),
                "ocr_row_count": len(s["ocr_rows"]),
                "image_available": s["image_path"] is not None,
            }
            for s in samples
        ],
    }
    summary_path = out_dir / "cer_sample_summary.json"
    summary_path.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")

    print(f"\nDone. Images: {images_saved} saved, {images_failed} failed")
    print(f"Total OCR rows: {summary['total_ocr_rows']}, Total OCR chars: {summary['total_ocr_chars']}")
    print(f"Review page: {html_path}")
    print(f"Summary: {summary_path}")
    print(f"\nOpen review.html in a browser, check errors, then click Calculate CER.")


if __name__ == "__main__":
    main()
