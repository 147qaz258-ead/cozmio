from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any, Iterable

from .schema import iter_jsonl, write_json


FORBIDDEN_EXACT_KEYS = {
    "actual_state_t1",
    "actual_observation_t1",
    "state_t1",
    "observation_t1",
    "gold_ref",
}
FORBIDDEN_PREFIXES = ("next_",)
FORBIDDEN_VALUE_TOKENS = (
    "actual_state_t1",
    "actual_observation_t1",
    "state_t1",
    "observation_t1",
    "gold_ref",
)


def scan_forbidden_paths(value: Any, path: str = "$") -> list[dict[str, str]]:
    findings: list[dict[str, str]] = []
    if isinstance(value, dict):
        for key, item in value.items():
            key_text = str(key)
            child_path = f"{path}.{key_text}"
            if key_text in FORBIDDEN_EXACT_KEYS or any(key_text.startswith(prefix) for prefix in FORBIDDEN_PREFIXES):
                findings.append({"path": child_path, "reason": "forbidden_future_key"})
            lowered = key_text.lower()
            if "future" in lowered and "visual" in lowered:
                findings.append({"path": child_path, "reason": "future_visual_ref_key"})
            findings.extend(scan_forbidden_paths(item, child_path))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            findings.extend(scan_forbidden_paths(item, f"{path}[{index}]"))
    elif isinstance(value, str):
        lowered = value.lower()
        for token in FORBIDDEN_VALUE_TOKENS:
            if token in lowered:
                findings.append({"path": path, "reason": f"forbidden_value_token:{token}"})
        if "future" in lowered and "visual" in lowered:
            findings.append({"path": path, "reason": "future_visual_ref_value"})
    return findings


def assert_no_leakage(value: Any) -> None:
    findings = scan_forbidden_paths(value)
    if findings:
        raise ValueError(f"sealed input leakage found: {findings[:8]}")


def leakage_report(records: Iterable[dict[str, Any]]) -> dict[str, Any]:
    findings: list[dict[str, Any]] = []
    scanned = 0
    for scanned, record in enumerate(records, start=1):
        transition_id = str(record.get("transition_id", f"record-{scanned}"))
        for finding in scan_forbidden_paths(record):
            findings.append({"transition_id": transition_id, **finding})
    return {
        "schema_version": "cozmio_worldbench_round2_leakage_report_v1",
        "scanned_record_count": scanned,
        "forbidden_path_count": len(findings),
        "findings": findings[:200],
        "status": "pass" if not findings else "fail",
    }


def report_for_jsonl(path: Path, out: Path | None = None) -> dict[str, Any]:
    report = leakage_report(iter_jsonl(path))
    if out:
        write_json(out, report)
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Scan sealed Round 2 inputs for future leakage")
    parser.add_argument("--jsonl", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    report = report_for_jsonl(args.jsonl, args.out)
    print(json.dumps(report, indent=2, sort_keys=True))
    if report["forbidden_path_count"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
