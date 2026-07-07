from __future__ import annotations

import argparse
from collections import Counter
from pathlib import Path
from typing import Any

from .schema import REQUIRED_STRATA, iter_jsonl, safe_int, write_json, write_jsonl


LONG_GAP_MS = 60_000


def _obs(record: dict[str, Any], key: str = "observation_t") -> dict[str, Any]:
    value = record.get(key)
    return value if isinstance(value, dict) else {}


def _frame(observation: dict[str, Any]) -> dict[str, Any]:
    value = observation.get("frame_ref")
    return value if isinstance(value, dict) else {}


def _window(observation: dict[str, Any]) -> dict[str, Any]:
    value = observation.get("window_ref")
    return value if isinstance(value, dict) else {}


def _ocr(observation: dict[str, Any]) -> dict[str, Any]:
    value = observation.get("ocr_ref")
    return value if isinstance(value, dict) else {}


def _yes(value: bool) -> str:
    return "yes" if value else "no"


def strata_for_transition(record: dict[str, Any], previous: dict[str, Any] | None = None) -> dict[str, str]:
    current = _obs(record)
    target = _obs(record, "actual_observation_t1")
    prev = _obs(previous) if previous else {}
    current_frame = _frame(current)
    target_frame = _frame(target)
    prev_frame = _frame(prev)
    current_window = _window(current)
    target_window = _window(target)
    prev_window = _window(prev)
    current_ocr = _ocr(current)
    target_ocr = _ocr(target)
    prev_ocr = _ocr(prev)

    window_switch = str(current_window.get("window_event_id", "")) != str(target_window.get("window_event_id", ""))
    process_change = str(current_window.get("process_name", "")) != str(target_window.get("process_name", ""))
    ocr_text_delta = str(current_ocr.get("text_hash", "")) != str(target_ocr.get("text_hash", ""))
    visual_delta = str(current_frame.get("visual_hash", "")) != str(target_frame.get("visual_hash", ""))
    visual_present = bool(current_frame.get("visual_ref") or current.get("visual_ref", {}).get("visual_ref"))
    visual_only_empty_ocr = visual_present and safe_int(current_ocr.get("line_count")) == 0 and safe_int(current_ocr.get("char_count")) == 0
    long_gap = safe_int(record.get("timestamp_gap_ms")) >= LONG_GAP_MS
    previous_gap = safe_int(previous.get("timestamp_gap_ms")) if previous else 0
    resume_after_gap = previous_gap >= LONG_GAP_MS
    repeated = (
        previous is not None
        and str(prev_ocr.get("text_hash", "")) == str(current_ocr.get("text_hash", ""))
        and str(prev_frame.get("visual_hash", "")) == str(current_frame.get("visual_hash", ""))
        and str(prev_window.get("window_event_id", "")) == str(current_window.get("window_event_id", ""))
        and str(prev_window.get("process_name", "")) == str(current_window.get("process_name", ""))
    )
    stable = not (window_switch or process_change or ocr_text_delta or visual_delta or long_gap)
    strata = {
        "stable_no_change": _yes(stable),
        "window_switch": _yes(window_switch),
        "process_change": _yes(process_change),
        "ocr_text_delta": _yes(ocr_text_delta),
        "visual_delta_high": _yes(visual_delta),
        "visual_only_empty_ocr": _yes(visual_only_empty_ocr),
        "long_gap": _yes(long_gap),
        "resume_after_gap": _yes(resume_after_gap),
        "repeated_mechanical_sequence": _yes(repeated),
    }
    missing = [key for key in REQUIRED_STRATA if key not in strata]
    if missing:
        raise ValueError(f"strata missing {missing}")
    return strata


def apply_strata(records: list[dict[str, Any]]) -> list[dict[str, Any]]:
    for index, record in enumerate(records):
        record["mechanical_strata"] = strata_for_transition(record, records[index - 1] if index > 0 else None)
    return records


def build_strata_report(records: list[dict[str, Any]]) -> dict[str, Any]:
    apply_strata(records)
    counts: dict[str, Counter[str]] = {key: Counter() for key in REQUIRED_STRATA}
    eventful_rows = 0
    for record in records:
        strata = record["mechanical_strata"]
        if strata.get("stable_no_change") != "yes":
            eventful_rows += 1
        for key in REQUIRED_STRATA:
            counts[key][str(strata.get(key, "missing"))] += 1
    return {
        "schema_version": "cozmio_worldbench_round2_eventful_strata_report_v1",
        "transition_count": len(records),
        "eventful_transition_count": eventful_rows,
        "stable_transition_count": len(records) - eventful_rows,
        "axis_counts": {axis: dict(counter) for axis, counter in counts.items()},
        "required_strata": list(REQUIRED_STRATA),
        "long_gap_ms": LONG_GAP_MS,
        "policy": "mechanical_only_no_semantic_labels_blank_ocr_visual_only_and_repeated_rows_retained",
    }


def strata_config() -> dict[str, Any]:
    return {
        "schema_version": "cozmio_worldbench_round2_eventful_strata_config_v1",
        "required_strata": list(REQUIRED_STRATA),
        "long_gap_ms": LONG_GAP_MS,
        "labels_are_mechanical": True,
    }


def run(dataset: Path, out_dir: Path) -> dict[str, Any]:
    records = list(iter_jsonl(dataset))
    report = build_strata_report(records)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_json(out_dir / "eventful_strata_config.json", strata_config())
    write_json(out_dir / "eventful_strata_report.json", report)
    write_jsonl(out_dir / "eventful_transition_dataset.jsonl", records)
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Round 2 mechanical eventful strata")
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    report = run(args.dataset, args.out)
    print(f"eventful_strata_report={args.out / 'eventful_strata_report.json'}")
    print(f"eventful_transition_count={report['eventful_transition_count']}")


if __name__ == "__main__":
    main()
