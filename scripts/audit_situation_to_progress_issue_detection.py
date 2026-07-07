"""Evaluate repository issue detection against a small gold set.

This script answers a narrow question:
  Can the Situation-to-Progress issue detector find known truth-surface
  problems in project text without reporting obvious non-problems?

It scans repository text files for issue-specific evidence terms and reports
recall, precision, P1 recall, and actionability.
"""

import argparse
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path


DEFAULT_GOLDSET = Path("docs/superpowers/evals/situation_to_progress_issue_goldset_v0.jsonl")
DEFAULT_SCAN_PATHS = [
    Path("claude-progress.txt"),
    Path("feature_list.json"),
    Path("verification/last_result.json"),
    Path("docs/superpowers"),
]
TEXT_SUFFIXES = {".md", ".json", ".jsonl", ".txt"}


def parse_args():
    parser = argparse.ArgumentParser(
        description="Audit Situation-to-Progress issue detection against a gold set."
    )
    parser.add_argument("--goldset", default=str(DEFAULT_GOLDSET))
    parser.add_argument("--out", default="verification/situation_to_progress/issue_detection_report.json")
    parser.add_argument(
        "--scan-path",
        action="append",
        help="Path to scan. Can be repeated. Defaults to claude-progress, feature_list, last_result, docs/superpowers.",
    )
    return parser.parse_args()


def load_goldset(path):
    goldset_path = Path(path)
    records = []
    with goldset_path.open("r", encoding="utf-8") as handle:
        for line_no, line in enumerate(handle, 1):
            line = line.strip()
            if not line:
                continue
            record = json.loads(line)
            required = [
                "issue_id",
                "kind",
                "issue_type",
                "severity",
                "source_hint",
                "evidence_terms",
                "expected_detection",
                "actionable",
            ]
            missing = [key for key in required if key not in record]
            if missing:
                raise SystemExit(f"{goldset_path}:{line_no}: missing {missing}")
            if record["kind"] not in ("positive", "negative"):
                raise SystemExit(f"{goldset_path}:{line_no}: kind must be positive/negative")
            records.append(record)
    return records


def iter_scan_files(scan_paths):
    seen = set()
    for root in scan_paths:
        path = Path(root)
        if not path.exists():
            continue
        if path.is_file():
            candidates = [path]
        else:
            candidates = [
                item
                for item in path.rglob("*")
                if item.is_file() and item.suffix.lower() in TEXT_SUFFIXES
            ]
        for item in candidates:
            resolved = str(item.resolve())
            if resolved in seen:
                continue
            seen.add(resolved)
            yield item


def read_corpus(scan_paths):
    files = []
    for path in iter_scan_files(scan_paths):
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except Exception:
            continue
        lines = text.splitlines()
        files.append({"path": str(path), "text": text, "lines": lines})
    return files


def norm(text):
    return re.sub(r"\s+", " ", text.lower()).strip()


def term_present(term, text):
    return norm(term) in norm(text)


def find_term_line(term, lines):
    target = norm(term)
    for index, line in enumerate(lines, 1):
        if target in norm(line):
            return index
    return None


def detect_record(record, corpus):
    terms = record["evidence_terms"]
    source_hint = record.get("source_hint", "")
    best = None
    for file_entry in corpus:
        path = file_entry["path"]
        if source_hint and source_hint not in path.replace("\\", "/"):
            continue
        hits = [term for term in terms if term_present(term, file_entry["text"])]
        if len(hits) == len(terms):
            suppress_terms = record.get("suppress_if_terms", [])
            suppress_hits = [
                term for term in suppress_terms if term_present(term, file_entry["text"])
            ]
            if suppress_hits:
                best = {
                    "path": path,
                    "line": find_term_line(hits[0], file_entry["lines"]),
                    "matched_terms": hits,
                    "suppressed_by": suppress_hits,
                    "suppressed": True,
                }
                break
            first_line = find_term_line(hits[0], file_entry["lines"])
            best = {
                "path": path,
                "line": first_line,
                "matched_terms": hits,
                "suppressed": False,
            }
            break
    if best and best.get("suppressed"):
        return None
    return best


def build_report(goldset, corpus):
    rows = []
    for record in goldset:
        match = detect_record(record, corpus)
        detected = match is not None
        expected_positive = record["kind"] == "positive"
        if expected_positive and detected:
            outcome = "TP"
        elif expected_positive and not detected:
            outcome = "FN"
        elif not expected_positive and detected:
            outcome = "FP"
        else:
            outcome = "TN"
        rows.append(
            {
                "issue_id": record["issue_id"],
                "kind": record["kind"],
                "issue_type": record["issue_type"],
                "severity": record["severity"],
                "expected_detection": record["expected_detection"],
                "actionable": record["actionable"],
                "detected": detected,
                "outcome": outcome,
                "match": match,
                "rationale": record.get("rationale", ""),
            }
        )

    positives = [row for row in rows if row["kind"] == "positive"]
    reported = [row for row in rows if row["detected"]]
    true_positive = [row for row in rows if row["outcome"] == "TP"]
    p1 = [row for row in positives if row["severity"] == "P1"]
    p1_found = [row for row in p1 if row["detected"]]
    actionable_tp = [row for row in true_positive if row["actionable"]]

    recall = safe_div(len(true_positive), len(positives))
    precision = safe_div(len(true_positive), len(reported))
    p1_recall = safe_div(len(p1_found), len(p1))
    actionability = safe_div(len(actionable_tp), len(true_positive))

    pass_gate = recall >= 0.70 and precision >= 0.50 and p1_recall >= 0.90 and actionability >= 0.70

    return {
        "eval_name": "situation_to_progress_issue_detection",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "goldset_size": len(goldset),
        "scanned_files": len(corpus),
        "metrics": {
            "recall": round(recall, 3),
            "precision": round(precision, 3),
            "p1_recall": round(p1_recall, 3),
            "actionability": round(actionability, 3),
        },
        "thresholds": {
            "recall": 0.70,
            "precision": 0.50,
            "p1_recall": 0.90,
            "actionability": 0.70,
        },
        "pass": pass_gate,
        "rows": rows,
    }


def safe_div(num, den):
    if den == 0:
        return 1.0
    return num / den


def main():
    args = parse_args()
    goldset = load_goldset(args.goldset)
    scan_paths = [Path(path) for path in args.scan_path] if args.scan_path else DEFAULT_SCAN_PATHS
    corpus = read_corpus(scan_paths)
    report = build_report(goldset, corpus)

    for row in report["rows"]:
        print(
            f"{row['outcome']} {row['issue_id']} detected={row['detected']} "
            f"type={row['issue_type']} severity={row['severity']}"
        )
    metrics = report["metrics"]
    print(
        "ISSUE_DETECTION "
        f"recall={metrics['recall']} precision={metrics['precision']} "
        f"p1_recall={metrics['p1_recall']} actionability={metrics['actionability']} "
        f"pass={report['pass']}"
    )

    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    print(f"wrote {out_path}")
    return 0 if report["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
