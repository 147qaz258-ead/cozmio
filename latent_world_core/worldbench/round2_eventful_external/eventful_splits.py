from __future__ import annotations

import argparse
from collections import defaultdict
from pathlib import Path
from typing import Any

from .schema import SPLITS, iter_jsonl, write_json, write_jsonl


ROLLOUT_HORIZON = 5


def split_for_group_index(index: int, total: int) -> str:
    if total <= 1:
        return "train"
    ratio = index / total
    if ratio < 0.60:
        return "train"
    if ratio < 0.75:
        return "validation"
    if ratio < 0.90:
        return "test"
    return "stress"


def segment_key(record: dict[str, Any]) -> str:
    frame = record.get("observation_t", {}).get("frame_ref", {})
    segment = str(frame.get("segment_id") or "")
    return segment or f"frame:{frame.get('frame_id', record.get('transition_id', 'unknown'))}"


def assign_splits(records: list[dict[str, Any]]) -> dict[str, Any]:
    groups: list[tuple[str, list[int]]] = []
    current_key: str | None = None
    current_indices: list[int] = []
    for index, record in enumerate(records):
        key = segment_key(record)
        if current_key is None or key == current_key:
            current_key = key
            current_indices.append(index)
            continue
        groups.append((current_key, current_indices))
        current_key = key
        current_indices = [index]
    if current_key is not None:
        groups.append((current_key, current_indices))

    for group_index, (_, indices) in enumerate(groups):
        split = split_for_group_index(group_index, len(groups))
        for index in indices:
            records[index]["split"] = split

    split_counts = {split: 0 for split in SPLITS}
    segment_splits: dict[str, set[str]] = defaultdict(set)
    for record in records:
        split = str(record.get("split", "train"))
        split_counts[split] += 1
        segment_splits[segment_key(record)].add(split)

    ranges: dict[str, dict[str, Any]] = {}
    for split in SPLITS:
        indices = [index for index, record in enumerate(records) if record.get("split") == split]
        if not indices:
            ranges[split] = {
                "count": 0,
                "start_index": None,
                "end_index": None,
                "transition_id_start": "",
                "transition_id_end": "",
                "rollout_horizon": ROLLOUT_HORIZON,
                "rollout_start_indices": [],
            }
            continue
        start = min(indices)
        end = max(indices)
        ranges[split] = {
            "count": len(indices),
            "start_index": start,
            "end_index": end,
            "transition_id_start": records[start]["transition_id"],
            "transition_id_end": records[end]["transition_id"],
            "rollout_horizon": ROLLOUT_HORIZON,
            "rollout_start_indices": [index for index in indices if index + ROLLOUT_HORIZON - 1 <= end],
        }

    crossing = {
        segment: sorted(values)
        for segment, values in segment_splits.items()
        if len(values) > 1
    }
    return {
        "schema_version": "cozmio_worldbench_round2_split_audit_v1",
        "split_names": list(SPLITS),
        "policy": "chronological_segment_grouped_60_15_15_10",
        "rollout_window_policy": "split_local_no_crossing",
        "segment_group_count": len(groups),
        "split_counts": split_counts,
        "splits": ranges,
        "segment_crossing_count": len(crossing),
        "segment_crossing_examples": dict(list(crossing.items())[:8]),
    }


def run(dataset: Path, out_dir: Path) -> dict[str, Any]:
    records = list(iter_jsonl(dataset))
    audit = assign_splits(records)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_json(out_dir / "split_audit.json", audit)
    write_jsonl(out_dir / "eventful_transition_dataset.jsonl", records)
    return audit


def main() -> None:
    parser = argparse.ArgumentParser(description="Assign Round 2 chronological splits")
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    audit = run(args.dataset, args.out)
    print(f"split_audit={args.out / 'split_audit.json'}")
    print(f"split_counts={audit['split_counts']}")


if __name__ == "__main__":
    main()
