"""Compare PaddleOCR det_limit_side_len settings on real Cozmio screenshots.

Takes pre-extracted PNG images, runs PaddleOCR at 736/1280/1920, and produces
an HTML page showing side-by-side OCR output for each image under each config.

Usage:
  python scripts/compare_ocr_det_len.py --images verification/ocr_cer_sample --out-dir verification/ocr_det_compare
"""

import argparse
import base64
import contextlib
import json
import sys
import time
from pathlib import Path

CANDIDATES = [
    {"id": "det736", "label": "det=736 (current)", "det_limit_side_len": 736},
    {"id": "det1280", "label": "det=1280", "det_limit_side_len": 1280},
    {"id": "det1920", "label": "det=1920", "det_limit_side_len": 1920},
]

DEFAULT_DET_MODEL = "PP-OCRv5_mobile_det"
DEFAULT_REC_MODEL = "PP-OCRv5_mobile_rec"


def parse_args():
    p = argparse.ArgumentParser(description="Compare OCR det_limit_side_len on real screenshots")
    p.add_argument("--images", type=Path, required=True, help="Directory with PNG images")
    p.add_argument("--out-dir", type=Path, required=True, help="Output directory")
    p.add_argument("--max-images", type=int, default=12, help="Max images to process")
    return p.parse_args()


def init_paddleocr(PaddleOCR, det_limit_side_len):
    kwargs_v3 = {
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
    kwargs_legacy = {
        "use_angle_cls": True,
        "lang": "ch",
        "use_gpu": True,
        "det_limit_side_len": det_limit_side_len,
    }
    try:
        with contextlib.redirect_stdout(sys.stderr):
            return PaddleOCR(**kwargs_v3)
    except Exception:
        with contextlib.redirect_stdout(sys.stderr):
            return PaddleOCR(**kwargs_legacy)


def poly_to_row(text, confidence, poly):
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


def run_ocr(ocr, img_path):
    with contextlib.redirect_stdout(sys.stderr):
        if hasattr(ocr, "predict"):
            results = ocr.predict(input=str(img_path))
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
        else:
            result = ocr.ocr(str(img_path), cls=True)
            rows = []
            lines = result[0] if len(result) == 1 and isinstance(result[0], list) else result
            for line in lines or []:
                if not line or len(line) < 2:
                    continue
                bbox = line[0]
                rec = line[1]
                if not rec or len(rec) < 2:
                    continue
                row = poly_to_row(rec[0], rec[1], bbox)
                if row is not None:
                    rows.append(row)
            return rows


def classify_row(row):
    text = (row.get("text") or "").strip()
    conf = row.get("confidence")
    if len(text) <= 3:
        return "short"
    if conf is not None and conf < 0.5:
        return "low_conf"
    return "ok"


def compute_frame_metrics(rows):
    total = len(rows)
    short = sum(1 for r in rows if len((r.get("text") or "").strip()) <= 3)
    low_conf = sum(1 for r in rows if r.get("confidence") is not None and r["confidence"] < 0.5)
    total_chars = sum(len((r.get("text") or "").strip()) for r in rows)
    content_chars = sum(len((r.get("text") or "").strip()) for r in rows if len((r.get("text") or "").strip()) > 3)
    return {
        "total_rows": total,
        "short_fragments": short,
        "low_confidence": low_conf,
        "total_chars": total_chars,
        "content_chars": content_chars,
    }


def generate_html(image_results, out_dir):
    parts = []
    parts.append("""<!DOCTYPE html>
<html lang="zh">
<head>
<meta charset="utf-8">
<title>OCR det_limit_side_len Comparison</title>
<style>
body { font-family: -apple-system, "Segoe UI", "PingFang SC", "Microsoft YaHei", sans-serif; margin: 20px; background: #f5f5f5; }
h1, h2 { color: #333; }
.img-section { margin-bottom: 50px; background: white; border-radius: 8px; padding: 20px;
               box-shadow: 0 1px 3px rgba(0,0,0,0.1); }
.img-section img { max-width: 100%; border: 1px solid #ddd; margin-bottom: 10px; }
.compare { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: 16px; }
.candidate { border: 1px solid #ddd; border-radius: 6px; padding: 12px; }
.candidate h3 { margin: 0 0 8px 0; font-size: 14px; }
.metrics { font-size: 12px; color: #666; margin-bottom: 8px; }
.metrics span { margin-right: 12px; }
.row-list { font-size: 11px; max-height: 400px; overflow-y: auto; }
.row-list div { padding: 2px 4px; border-bottom: 1px solid #eee; }
.row-list div.short { color: #999; }
.row-list div.low_conf { background: #fff3cd; }
.summary-table { width: 100%; border-collapse: collapse; margin-top: 20px; }
.summary-table th, .summary-table td { border: 1px solid #ddd; padding: 6px 10px; text-align: center; }
.summary-table th { background: #f0f0f0; }
.summary-table .best { background: #d4edda; font-weight: bold; }
</style>
</head>
<body>
<h1>OCR det_limit_side_len Comparison</h1>
<p>Same screenshots, different detection resolution. Higher det_limit_side_len = less downscaling = wider detection boxes.</p>
""")

    # Summary table
    parts.append('<h2>Summary</h2><table class="summary-table">')
    parts.append('<tr><th>Image</th>')
    for c in CANDIDATES:
        parts.append(f'<th>{c["label"]}</th>')
    parts.append('</tr>')

    for img_name, configs in image_results.items():
        parts.append(f'<tr><td>{img_name[:20]}...</td>')
        best_rows = min(
            (configs[c["id"]]["metrics"]["total_rows"], c["id"]) for c in CANDIDATES
        )
        for c in CANDIDATES:
            m = configs[c["id"]]["metrics"]
            cls = ' class="best"' if c["id"] == best_rows[1] else ""
            short_pct = m["short_fragments"] / max(m["total_rows"], 1) * 100
            parts.append(
                f'<td{cls}>{m["total_rows"]} rows, {short_pct:.0f}% short, '
                f'{m["content_chars"]} content chars</td>'
            )
        parts.append('</tr>')
    parts.append('</table>')

    # Per-image detail
    for img_name, configs in image_results.items():
        parts.append(f'<div class="img-section">')
        parts.append(f'<h2>{img_name}</h2>')

        # Show image once
        img_path = Path(list(configs.values())[0].get("img_path", ""))
        if img_path.exists():
            try:
                b64 = base64.b64encode(img_path.read_bytes()).decode("ascii")
                parts.append(f'<img src="data:image/png;base64,{b64}" alt="screenshot">')
            except OSError:
                pass

        parts.append('<div class="compare">')
        for c in CANDIDATES:
            cid = c["id"]
            data = configs[cid]
            m = data["metrics"]
            rows = data["rows"]
            short_pct = m["short_fragments"] / max(m["total_rows"], 1) * 100

            parts.append(f'<div class="candidate">')
            parts.append(f'<h3>{c["label"]}</h3>')
            parts.append(
                f'<div class="metrics">'
                f'<span>Rows: {m["total_rows"]}</span>'
                f'<span>Short: {m["short_fragments"]} ({short_pct:.0f}%)</span>'
                f'<span>LowConf: {m["low_confidence"]}</span>'
                f'<span>Content chars: {m["content_chars"]}</span>'
                f'<span>Latency: {data.get("latency_ms", 0):.0f}ms</span>'
                f'</div>'
            )
            parts.append('<div class="row-list">')
            for r in rows:
                text = (r.get("text") or "").strip()
                if not text:
                    continue
                cls = classify_row(r)
                text_esc = text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")
                conf = f'{r["confidence"]:.2f}' if r.get("confidence") is not None else "?"
                parts.append(f'<div class="{cls}">{text_esc} <span style="color:#aaa">[{conf}]</span></div>')
            parts.append('</div></div>')

        parts.append('</div></div>')

    parts.append('</body></html>')
    return "\n".join(parts)


def main():
    args = parse_args()
    images_dir = args.images.resolve()
    out_dir = args.out_dir.resolve()
    out_dir.mkdir(parents=True, exist_ok=True)

    # Find PNG images
    png_files = sorted(images_dir.glob("*.png"))[:args.max_images]
    if not png_files:
        print("[ERROR] No PNG images found in", images_dir, file=sys.stderr)
        sys.exit(1)

    print(f"Found {len(png_files)} images")

    # Try importing PaddleOCR
    try:
        from paddleocr import PaddleOCR
    except ImportError as e:
        print(f"[ERROR] PaddleOCR not available: {e}", file=sys.stderr)
        print("Install with: pip install paddleocr paddlepaddle-gpu", file=sys.stderr)
        sys.exit(1)

    image_results = {}

    for img_path in png_files:
        img_name = img_path.stem
        print(f"\nProcessing: {img_name}")
        image_results[img_name] = {}

        for c in CANDIDATES:
            cid = c["id"]
            det_len = c["det_limit_side_len"]
            print(f"  {c['label']}... ", end="", flush=True)

            try:
                ocr = init_paddleocr(PaddleOCR, det_len)
            except Exception as e:
                print(f"INIT FAILED: {e}")
                image_results[img_name][cid] = {
                    "rows": [], "metrics": {"total_rows": 0, "short_fragments": 0,
                    "low_confidence": 0, "total_chars": 0, "content_chars": 0},
                    "latency_ms": 0, "error": str(e), "img_path": str(img_path),
                }
                continue

            start = time.perf_counter()
            try:
                rows = run_ocr(ocr, img_path)
            except Exception as e:
                print(f"RUN FAILED: {e}")
                image_results[img_name][cid] = {
                    "rows": [], "metrics": {"total_rows": 0, "short_fragments": 0,
                    "low_confidence": 0, "total_chars": 0, "content_chars": 0},
                    "latency_ms": 0, "error": str(e), "img_path": str(img_path),
                }
                continue
            latency_ms = (time.perf_counter() - start) * 1000

            metrics = compute_frame_metrics(rows)
            print(f"{metrics['total_rows']} rows, {metrics['short_fragments']} short, {latency_ms:.0f}ms")

            image_results[img_name][cid] = {
                "rows": rows,
                "metrics": metrics,
                "latency_ms": latency_ms,
                "img_path": str(img_path),
            }

            # Save per-config JSON
            json_out = {
                "image": str(img_path),
                "det_limit_side_len": det_len,
                "latency_ms": latency_ms,
                "metrics": metrics,
                "rows": [
                    {"text": r.get("text"), "confidence": r.get("confidence"),
                     "bbox": [r.get("bbox_x1"), r.get("bbox_y1"), r.get("bbox_x2"), r.get("bbox_y2")]}
                    for r in rows
                ],
            }
            json_path = out_dir / f"{img_name}_{cid}.json"
            json_path.write_text(json.dumps(json_out, ensure_ascii=False, indent=2), encoding="utf-8")

    # Generate HTML
    html = generate_html(image_results, out_dir)
    html_path = out_dir / "compare.html"
    html_path.write_text(html, encoding="utf-8")

    # Aggregate summary
    agg = {}
    for c in CANDIDATES:
        cid = c["id"]
        all_rows = []
        total_latency = 0
        n = 0
        for img_name, configs in image_results.items():
            if cid in configs and "rows" in configs[cid]:
                all_rows.extend(configs[cid]["rows"])
                total_latency += configs[cid].get("latency_ms", 0)
                n += 1
        m = compute_frame_metrics(all_rows)
        m["avg_latency_ms"] = total_latency / max(n, 1)
        m["frames_processed"] = n
        agg[c["label"]] = m

    print("\n" + "=" * 70)
    print("AGGREGATE RESULTS")
    print("=" * 70)
    print(f"{'Metric':<30}", end="")
    for c in CANDIDATES:
        print(f"{c['label']:>20}", end="")
    print()
    for key in ["frames_processed", "total_rows", "short_fragments", "low_confidence",
                "total_chars", "content_chars", "avg_latency_ms"]:
        print(f"{key:<30}", end="")
        for c in CANDIDATES:
            val = agg[c["label"]].get(key, 0)
            if isinstance(val, float):
                print(f"{val:>20.1f}", end="")
            else:
                print(f"{val:>20}", end="")
        print()

    # Short fragment ratio
    print(f"{'short_fragment_ratio':<30}", end="")
    for c in CANDIDATES:
        m = agg[c["label"]]
        ratio = m["short_fragments"] / max(m["total_rows"], 1) * 100
        print(f"{ratio:>19.1f}%", end="")
    print()

    # Content chars per row
    print(f"{'content_chars_per_row':<30}", end="")
    for c in CANDIDATES:
        m = agg[c["label"]]
        ratio = m["content_chars"] / max(m["total_rows"], 1)
        print(f"{ratio:>20.1f}", end="")
    print()

    print(f"\nHTML comparison: {html_path}")
    print("Open compare.html in a browser to see side-by-side OCR output.")


if __name__ == "__main__":
    main()
