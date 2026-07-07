from __future__ import annotations

import argparse
from collections import Counter
from pathlib import Path
from typing import Any

from .canonical import (
    blank_or_symbol_bucket,
    numeric_bucket,
    relation_bucket,
    safe_float,
    safe_int,
    sequence_position_bucket,
    state_delta,
    text_delta_bucket,
    text_length_bucket,
    timestamp_gap_bucket,
    visual_change_bucket,
)
from .schema import iter_jsonl, write_json
from .splits import assign_splits


MIN_SCORED_BUCKET_ROWS = 20


def strata_for_transition(record: dict[str, Any], previous: dict[str, Any] | None, index: int, total: int) -> dict[str, Any]:
    obs = record["observation_t"]
    next_obs = record["actual_observation_t1"]
    frame = obs["frame_ref"]
    next_frame = next_obs["frame_ref"]
    ocr = obs["ocr_ref"]
    next_ocr = next_obs["ocr_ref"]
    window = obs["window_ref"]
    previous_obs = previous["observation_t"] if previous else None
    previous_frame = previous_obs["frame_ref"] if previous_obs else {}
    previous_ocr = previous_obs["ocr_ref"] if previous_obs else {}
    previous_visual = previous_obs["frame_ref"] if previous_obs else {}
    current_text_hash = str(ocr.get("text_hash", ""))
    previous_text_hash = str(previous_ocr.get("text_hash", "")) if previous else None
    delta = state_delta(record["state_t"], record["actual_state_t1"])
    prediction_error_delta = abs(
        safe_float(record["actual_state_t1"]["values"].get("ocr_char_count"))
        - safe_float(record["state_t"]["values"].get("ocr_char_count"))
    )
    source_relation = relation_bucket(str(previous_frame.get("frame_id", "")) if previous else None, str(frame.get("frame_id", "")))
    window_relation = relation_bucket(str(window.get("previous_window_event_id", "")), str(window.get("window_event_id", "")))
    visual_relation = visual_change_bucket(
        str(previous_visual.get("visual_hash", "")) if previous else None,
        str(frame.get("visual_hash", "")),
    )
    ocr_change = "ocr_same_hash" if current_text_hash == str(next_ocr.get("text_hash", "")) else "ocr_hash_changed"
    timestamp_gap_ms = safe_int(record.get("timestamp_gap_ms"))
    return {
        "all": "all",
        "source_type": str(frame.get("storage_kind", "unknown")),
        "source_id_relation": source_relation,
        "timestamp_gap_bucket": timestamp_gap_bucket(timestamp_gap_ms),
        "text_length_bucket": text_length_bucket("x" * safe_int(ocr.get("char_count"))),
        "text_delta_bucket": text_delta_bucket(
            previous_text_hash,
            current_text_hash,
            safe_int(previous_ocr.get("char_count")) if previous else 0,
            safe_int(ocr.get("char_count")),
        ),
        "blank_or_symbol_bucket": "blank_text"
        if safe_int(ocr.get("char_count")) == 0
        else ("mostly_symbolic" if safe_float(ocr.get("symbol_ratio")) >= 0.90 else ("one_visible_unit" if safe_int(ocr.get("char_count")) <= 1 else "mixed_or_textual")),
        "unicode_profile": ocr.get("unicode_profile", {}),
        "field_delta_bucket": numeric_bucket(
            delta,
            ((0.001, "field_delta_tiny"), (0.01, "field_delta_small"), (0.05, "field_delta_medium")),
            "field_delta_high",
        ),
        "prediction_error_delta_bucket": numeric_bucket(
            prediction_error_delta,
            ((0.001, "prediction_error_delta_tiny"), (0.01, "prediction_error_delta_small"), (0.05, "prediction_error_delta_medium")),
            "prediction_error_delta_high",
        ),
        "duplicate_run_bucket": "same_as_previous_text" if previous_text_hash == current_text_hash else "new_text_hash",
        "sequence_position_bucket": sequence_position_bucket(index, total),
        "visual_change_bucket": visual_relation,
        "window_event_relation": window_relation,
        "window_or_source_switch": "switch" if window_relation == "changed" or source_relation == "changed" else "same_or_missing",
        "ocr_change": ocr_change,
        "visual_ref_present": "visual_ref_present" if frame.get("visual_ref") else "visual_ref_missing",
        "visual_descriptor_change": visual_relation,
        "long_gap_after_source_change": "yes" if timestamp_gap_ms >= 60_000 and source_relation == "changed" else "no",
        "repeated_mechanical_sequence": "yes" if previous_text_hash == current_text_hash and relation_bucket(str(previous_frame.get("segment_id", "")) if previous else None, str(frame.get("segment_id", ""))) == "same" else "no",
        "high_field_delta": "yes" if delta > 0.05 else "no",
        "prediction_error_spike": "yes" if prediction_error_delta > 0.05 else "no",
        "target_frame_relation": relation_bucket(str(frame.get("frame_id", "")), str(next_frame.get("frame_id", ""))),
    }


def build_strata_report(records: list[dict[str, Any]]) -> dict[str, Any]:
    axis_counts: dict[str, Counter[str]] = {}
    slice_counts: Counter[str] = Counter()
    for index, record in enumerate(records):
        previous = records[index - 1] if index > 0 else None
        strata = strata_for_transition(record, previous, index, len(records))
        record["mechanical_strata"] = strata
        for axis, value in strata.items():
            if isinstance(value, dict):
                value_key = ",".join(f"{key}:{value[key]}" for key in sorted(value)) or "empty"
            else:
                value_key = str(value)
            axis_counts.setdefault(axis, Counter())[value_key] += 1
        slice_counts["all"] += 1
        if strata["window_or_source_switch"] == "switch":
            slice_counts["source_or_window_changed"] += 1
        if strata["ocr_change"] == "ocr_hash_changed":
            slice_counts["ocr_content_changed"] += 1
        if strata["blank_or_symbol_bucket"] in {"blank_text", "mostly_symbolic", "one_visible_unit"}:
            slice_counts["blank_or_one_symbol_ocr"] += 1
        if strata["long_gap_after_source_change"] == "yes":
            slice_counts["long_gap_after_source_change"] += 1
        if strata["duplicate_run_bucket"] == "same_as_previous_text":
            slice_counts["repeated_text_hash_run"] += 1
        if strata["high_field_delta"] == "yes":
            slice_counts["high_field_delta"] += 1
        if strata["visual_change_bucket"] not in {"same_visual_hash", "no_visual_ref"}:
            slice_counts["high_visual_delta"] += 1
        if strata["prediction_error_spike"] == "yes":
            slice_counts["high_prediction_error_delta"] += 1
    coverage = []
    for name, count in sorted(slice_counts.items()):
        coverage.append(
            {
                "slice": name,
                "count": count,
                "coverage_status": "scorable" if count >= MIN_SCORED_BUCKET_ROWS else "insufficient_coverage",
            }
        )
    return {
        "schema_version": "cozmio_predictive_round1_strata_report_v2",
        "transition_count": len(records),
        "axis_counts": {axis: dict(sorted(counter.items())) for axis, counter in sorted(axis_counts.items())},
        "required_slice_counts": dict(sorted(slice_counts.items())),
        "required_slice_coverage": coverage,
        "minimum_scored_bucket_rows": MIN_SCORED_BUCKET_ROWS,
        "retention_policy": "blank_symbolic_duplicate_and_visual_only_records_retained",
    }


def run(dataset: Path, out_dir: Path) -> dict[str, Any]:
    records = list(iter_jsonl(dataset))
    report = build_strata_report(records)
    split_report = assign_splits(records)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_json(out_dir / "strata_report.json", report)
    write_json(out_dir / "splits.json", split_report)
    write_json(out_dir / "strata_coverage_failures.json", {
        "schema_version": "cozmio_predictive_round1_strata_coverage_failures_v1",
        "coverage_failures": [
            item for item in report["required_slice_coverage"] if item["coverage_status"] == "insufficient_coverage"
        ],
    })
    return {"strata_report": report, "splits": split_report}


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Predictive Round 1 mechanical strata and splits")
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    result = run(args.dataset, args.out)
    print(f"strata_report={args.out / 'strata_report.json'}")
    print(f"splits={args.out / 'splits.json'}")
    print(f"transition_count={result['strata_report']['transition_count']}")
    print(f"smoke_only={str(result['splits']['smoke_only']).lower()}")


if __name__ == "__main__":
    main()
