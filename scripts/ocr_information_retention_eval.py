#!/usr/bin/env python
# -*- coding: utf-8 -*-

import argparse
import json
import os
import sys
import uuid
import math
from datetime import datetime
from pathlib import Path

# Add scripts directory to sys.path to import ocr_benchmark utilities
sys.path.append(os.path.dirname(os.path.abspath(__file__)))
import ocr_benchmark

def levenshtein(s1, s2):
    if len(s1) < len(s2):
        return levenshtein(s2, s1)
    if len(s2) == 0:
        return len(s1)
    previous_row = range(len(s2) + 1)
    for i, c1 in enumerate(s1):
        current_row = [i + 1]
        for j, c2 in enumerate(s2):
            insertions = previous_row[j + 1] + 1
            deletions = current_row[j] + 1
            substitutions = previous_row[j] + (c1 != c2)
            current_row.append(min(insertions, deletions, substitutions))
        previous_row = current_row
    return previous_row[-1]

def calculate_cer(recognized, expected):
    if len(expected) == 0:
        return 1.0 if len(recognized) > 0 else 0.0
    return levenshtein(recognized, expected) / len(expected)

def percentile(values, q):
    data = sorted(float(value) for value in values)
    if not data:
        return None
    if len(data) == 1:
        return data[0]
    rank = (len(data) - 1) * q
    lower = math.floor(rank)
    upper = math.ceil(rank)
    if lower == upper:
        return data[int(rank)]
    return data[lower] + (data[upper] - data[lower]) * (rank - lower)

def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--fixtures", required=True)
    parser.add_argument("--ground-truth", required=True)
    parser.add_argument("--backend", default="paddle_cpu_safe")
    parser.add_argument("--output", required=True)
    args = parser.parse_args()

    fixtures_dir = Path(args.fixtures)
    gt_dir = Path(args.ground_truth)
    output_dir = Path(args.output)
    output_dir.mkdir(parents=True, exist_ok=True)

    run_id = output_dir.name
    now_str = datetime.now().strftime('%Y-%m-%dT%H:%M:%S+08:00')

    report = {
        "run_id": run_id,
        "created_at": now_str,
        "backend": args.backend,
        "backend_usable": False,
        "image_count": 0,
        "ground_truth_item_count": 0,
        "ocr_hit_recall": 0.0,
        "mean_cer": 0.0,
        "p95_cer": 0.0,
        "retention_rate": 0.0,
        "loss_rate": 0.0,
        "cases": []
    }

    # Load ground truth
    gt_files = list(gt_dir.glob("*.json")) if gt_dir.exists() else []
    gt_data = {}
    for gt_file in gt_files:
        try:
            with open(gt_file, "r", encoding="utf-8") as f:
                data = json.load(f)
                gt_data[os.path.basename(data.get("image", ""))] = data
        except Exception:
            pass

    report["image_count"] = len(gt_data)
    expected_items = 0
    for data in gt_data.values():
        expected_items += len(data.get("items", []))
    report["ground_truth_item_count"] = expected_items

    # 0. Check ground truth count
    if report["image_count"] < 10:
        # Not enough ground truth
        report["loss_rate"] = 1.0
        with open(output_dir / "report.json", "w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=2)
        with open(output_dir / "report.md", "w", encoding="utf-8") as f:
            f.write("# OCR Information Retention Report\n\nWARN: Insufficient ground truth (< 10).")
        return 2

    # 1. Init OCR
    backend_config = ocr_benchmark.BACKENDS.get(args.backend)
    if not backend_config:
        print(f"Unknown backend: {args.backend}")
        return 1

    try:
        PaddleOCR, _ = ocr_benchmark.import_ocr_runtime()
        ocr = ocr_benchmark.build_ocr(backend_config, PaddleOCR)
        report["backend_usable"] = True
    except Exception as e:
        report["backend_usable"] = False
        with open(output_dir / "report.json", "w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=2)
        with open(output_dir / "report.md", "w", encoding="utf-8") as f:
            f.write(f"# OCR Information Retention Report\n\nFAIL: Backend unusable. Error: {e}")
        return 1

    # 2. Process images
    all_cers = []
    pass_or_warn_items = 0
    failed_items = 0

    for img_name, data in gt_data.items():
        img_path = fixtures_dir / img_name
        if not img_path.exists():
            continue

        try:
            results = ocr.predict(input=str(img_path))
            parsed = ocr_benchmark.parse_results(results)
            # Extract texts using the project's standard PaddleX result parsing logic (res.json['res']['rec_texts'])
            raw_texts = []
            for res in results or []:
                j = getattr(res, "json", None)
                if isinstance(j, dict):
                    inner = j.get("res", {}) or {}
                    texts = inner.get("rec_texts", []) or []
                    for t in texts:
                        if isinstance(t, str) and t.strip():
                            raw_texts.append(t)
        except Exception as e:
            raw_texts = []

        for item in data.get("items", []):
            expected = item.get("text", "")
            if not expected:
                continue
            
            best_cer = 1.0
            best_match = ""
            for r_text in raw_texts:
                c = calculate_cer(r_text, expected)
                if c < best_cer:
                    best_cer = c
                    best_match = r_text
            
            status = "FAIL"
            if best_cer <= 0.10:
                status = "PASS"
                pass_or_warn_items += 1
            elif best_cer <= 0.30:
                status = "WARN"
                pass_or_warn_items += 1
            else:
                failed_items += 1
                
            all_cers.append(best_cer)
            
            report["cases"].append({
                "id": item.get("id"),
                "image": img_name,
                "expected_text": expected,
                "matched_text": best_match,
                "cer": best_cer,
                "status": status
            })

    # 3. Calculate metrics
    if expected_items > 0:
        report["ocr_hit_recall"] = pass_or_warn_items / expected_items
        report["loss_rate"] = failed_items / expected_items
        report["retention_rate"] = 1.0 - report["loss_rate"]
    
    if all_cers:
        report["mean_cer"] = sum(all_cers) / len(all_cers)
        report["p95_cer"] = percentile(all_cers, 0.95)

    # Write report.json
    with open(output_dir / "report.json", "w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=2)

    # Write report.md
    md_content = f"# OCR Information Retention Report\n\n"
    md_content += f"- **Run ID**: {run_id}\n"
    md_content += f"- **Backend**: {args.backend}\n"
    md_content += f"- **Usable**: {report['backend_usable']}\n"
    md_content += f"- **Image Count**: {report['image_count']}\n"
    md_content += f"- **Ground Truth Items**: {report['ground_truth_item_count']}\n"
    md_content += f"- **Loss Rate**: {report['loss_rate']:.2%}\n"
    md_content += f"- **Retention Rate**: {report['retention_rate']:.2%}\n"
    md_content += f"- **Mean CER**: {report['mean_cer']:.3f}\n\n"
    
    md_content += "## Cases\n\n"
    md_content += "| Image | Expected | Matched | CER | Status |\n"
    md_content += "|---|---|---|---|---|\n"
    for case in report["cases"]:
        md_content += f"| {case['image']} | `{case['expected_text']}` | `{case['matched_text']}` | {case['cer']:.3f} | {case['status']} |\n"
        
    with open(output_dir / "report.md", "w", encoding="utf-8") as f:
        f.write(md_content)

    # 4. Exit code
    if not report["backend_usable"] or report["loss_rate"] > 0.30:
        return 1
    elif report["loss_rate"] > 0.10:
        return 2
    else:
        return 0

if __name__ == "__main__":
    sys.exit(main())
