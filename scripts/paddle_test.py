"""Minimal sanity check for PaddleOCR 3.x Python API."""
from paddleocr import PaddleOCR
import sys, json, os

img = sys.argv[1] if len(sys.argv) > 1 else r"C:\Users\29913\AppData\Local\Temp\paddle_probe\test.png"
print(f"image: {img}", file=sys.stderr)

# Use defaults - PP-OCRv5 + Chinese+English
# enable_mkldnn=False: PaddlePaddle 3.3.1 + py3.13 has a OneDNN/MKLDNN
# bug "ConvertPirAttribute2RuntimeAttribute not support pir::ArrayAttribute<pir::DoubleAttribute>"
# in onednn_instruction.cc:118. Disabling MKLDNN forces the CPU fallback path.
ocr = PaddleOCR(
    use_doc_orientation_classify=False,
    use_doc_unwarping=False,
    use_textline_orientation=False,
    enable_mkldnn=False,
)
print("PaddleOCR loaded", file=sys.stderr)

result = ocr.predict(input=img)
# `predict` returns a list of one OCRResult per input image
hits = []
for res in result:
    # Each res has: rec_texts (list[str]), rec_scores (list[float]),
    # rec_polys (list of 4-corner polygons), dt_polys (detection polys)
    j = res.json
    # j is a dict-like; texts under j["res"]["rec_texts"]
    texts = j.get("res", {}).get("rec_texts", [])
    scores = j.get("res", {}).get("rec_scores", [])
    polys = j.get("res", {}).get("rec_polys", [])
    for t, s, p in zip(texts, scores, polys):
        hits.append({"text": t, "score": s, "poly": p if isinstance(p, list) else p.tolist()})

print(json.dumps(hits, ensure_ascii=False, indent=2))
