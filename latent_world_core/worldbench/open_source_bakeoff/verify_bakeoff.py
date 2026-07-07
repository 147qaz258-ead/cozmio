from __future__ import annotations

import argparse
import json
import time
from pathlib import Path
from typing import Any

from .candidate import CHANNELS, validate_state_shape
from .schema import scan_blocked_field_names, validate_candidate_input_record, validate_gold_record


REQUIRED_REFS = (
    "dataset_manifest.json",
    "transition_dataset.jsonl",
    "splits.json",
    "candidate_inputs/test.jsonl",
    "gold/test_state_t1.jsonl",
    "results/run_manifest.json",
    "results/leaderboard.json",
    "results/evaluation_trace.jsonl",
)


def read_json(path: Path) -> Any:
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def read_jsonl(path: Path, limit: int | None = None) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            text = line.strip()
            if not text:
                continue
            value = json.loads(text)
            if isinstance(value, dict):
                rows.append(value)
            if limit is not None and len(rows) >= limit:
                break
    return rows


def nested_contains_key(value: Any, key_name: str) -> bool:
    if isinstance(value, dict):
        return any(str(key) == key_name or nested_contains_key(item, key_name) for key, item in value.items())
    if isinstance(value, list):
        return any(nested_contains_key(item, key_name) for item in value)
    return False


def leaderboard_rows(value: Any) -> list[dict[str, Any]]:
    if isinstance(value, dict):
        for key in ("rows", "entries", "leaderboard", "results"):
            rows = value.get(key)
            if isinstance(rows, list):
                return [row for row in rows if isinstance(row, dict)]
    if isinstance(value, list):
        return [row for row in value if isinstance(row, dict)]
    return []


def verify_bakeoff_run(run_root: Path, max_age_hours: float | None = None) -> dict[str, Any]:
    root = run_root.resolve()
    failures: list[str] = []
    warnings: list[str] = []

    missing = [ref for ref in REQUIRED_REFS if not (root / ref).exists()]
    failures.extend(f"missing:{ref}" for ref in missing)

    if max_age_hours is not None and (root / "results" / "leaderboard.json").exists():
        age_hours = (time.time() - (root / "results" / "leaderboard.json").stat().st_mtime) / 3600.0
        if age_hours > max_age_hours:
            warnings.append(f"leaderboard_age_hours:{age_hours:.2f}")

    candidate_inputs = read_jsonl(root / "candidate_inputs" / "test.jsonl", limit=32) if (root / "candidate_inputs" / "test.jsonl").exists() else []
    gold_rows = read_jsonl(root / "gold" / "test_state_t1.jsonl", limit=32) if (root / "gold" / "test_state_t1.jsonl").exists() else []

    if not candidate_inputs:
        failures.append("empty:candidate_inputs/test.jsonl")
    if not gold_rows:
        failures.append("empty:gold/test_state_t1.jsonl")

    for index, row in enumerate(candidate_inputs):
        try:
            validate_candidate_input_record(row)
            validate_state_shape(row["state_t"])
        except Exception as exc:
            failures.append(f"candidate_input[{index}]:{type(exc).__name__}:{exc}")
        if nested_contains_key(row, "state_t1"):
            failures.append(f"candidate_input[{index}]:contains_state_t1")
        if scan_blocked_field_names(row):
            failures.append(f"candidate_input[{index}]:blocked_field_name")

    for index, row in enumerate(gold_rows):
        try:
            validate_gold_record(row)
            validate_state_shape(row["state_t1"])
        except Exception as exc:
            failures.append(f"gold[{index}]:{type(exc).__name__}:{exc}")

    leaderboard = read_json(root / "results" / "leaderboard.json") if (root / "results" / "leaderboard.json").exists() else {}
    rows = leaderboard_rows(leaderboard)
    if not rows:
        failures.append("empty:results/leaderboard.json")
    for row in rows:
        candidate_id = str(row.get("candidate_id", ""))
        if candidate_id == "candidate_a" and row.get("display_name") != "Candidate A: Cozmio Field Prototype":
            failures.append("candidate_a:display_name_must_not_claim_worldcore")
        if row.get("candidate_self_score_used") is True:
            failures.append(f"{candidate_id}:candidate_self_score_used")
        if row.get("status") == "failed":
            failure_path = root / "results" / "candidate_failures" / f"{candidate_id}.json"
            if not failure_path.exists():
                failures.append(f"{candidate_id}:failed_without_failure_artifact")
            continue
        if row.get("primary_error") is None and row.get("primary_score") is None and row.get("one_step_mean") is None:
            failures.append(f"{candidate_id}:missing_primary_error")

    trace_rows = read_jsonl(root / "results" / "evaluation_trace.jsonl", limit=64) if (root / "results" / "evaluation_trace.jsonl").exists() else []
    if not trace_rows:
        failures.append("empty:results/evaluation_trace.jsonl")
    for row in trace_rows:
        if row.get("computed_by") != "official_evaluator":
            failures.append(f"evaluation_trace:{row.get('transition_id', '')}:not_official_evaluator")
        if row.get("candidate_self_score_used") is not False:
            failures.append(f"evaluation_trace:{row.get('transition_id', '')}:candidate_self_score_not_false")
        per_channel = row.get("per_channel_error")
        if isinstance(per_channel, dict):
            missing_channels = [channel for channel in CHANNELS if channel not in per_channel]
            if missing_channels:
                failures.append(f"evaluation_trace:{row.get('transition_id', '')}:missing_channels:{','.join(missing_channels)}")

    report = {
        "status": "pass" if not failures else "fail",
        "run_root": str(root),
        "required_refs_checked": list(REQUIRED_REFS),
        "candidate_input_samples_checked": len(candidate_inputs),
        "gold_samples_checked": len(gold_rows),
        "leaderboard_rows_checked": len(rows),
        "evaluation_trace_rows_checked": len(trace_rows),
        "failures": failures,
        "warnings": warnings,
    }
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Verify a Cozmio open-source world model bakeoff run")
    parser.add_argument("--run", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--max-age-hours", type=float)
    args = parser.parse_args()

    report = verify_bakeoff_run(args.run, args.max_age_hours)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    print(json.dumps(report, sort_keys=True, ensure_ascii=False))
    raise SystemExit(0 if report["status"] == "pass" else 1)


if __name__ == "__main__":
    main()
