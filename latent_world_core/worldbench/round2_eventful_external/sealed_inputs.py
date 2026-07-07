from __future__ import annotations

import argparse
from pathlib import Path
from typing import Any

from .leakage import leakage_report
from .input_features import HISTORY_WINDOW, candidate_feature_manifest
from .schema import (
    SPLITS,
    candidate_input_from_transition,
    gold_from_transition,
    iter_jsonl,
    validate_candidate_input_record,
    validate_gold_record,
    write_json,
    write_jsonl,
)


def sealed_and_gold_for_records(records: list[dict[str, Any]]) -> tuple[dict[str, list[dict[str, Any]]], dict[str, list[dict[str, Any]]]]:
    sealed: dict[str, list[dict[str, Any]]] = {split: [] for split in SPLITS}
    gold: dict[str, list[dict[str, Any]]] = {split: [] for split in SPLITS}
    for index, record in enumerate(records):
        split = str(record.get("split", "train"))
        if split not in sealed:
            split = "train"
        history = records[max(0, index - HISTORY_WINDOW + 1) : index + 1]
        candidate = candidate_input_from_transition(record, history_records=history)
        target = gold_from_transition(record)
        validate_candidate_input_record(candidate)
        validate_gold_record(target)
        sealed[split].append(candidate)
        gold[split].append(target)
    return sealed, gold


def write_sealed_inputs(out_dir: Path, records: list[dict[str, Any]]) -> dict[str, Any]:
    sealed, gold = sealed_and_gold_for_records(records)
    sealed_refs: dict[str, str] = {}
    gold_refs: dict[str, str] = {}
    for split in SPLITS:
        sealed_path = out_dir / "sealed_candidate_inputs" / f"{split}.jsonl"
        gold_path = out_dir / "gold" / f"{split}.jsonl"
        write_jsonl(sealed_path, sealed[split])
        write_jsonl(gold_path, gold[split])
        sealed_refs[split] = sealed_path.relative_to(out_dir).as_posix()
        gold_refs[split] = gold_path.relative_to(out_dir).as_posix()
    report = leakage_report(item for rows in sealed.values() for item in rows)
    write_json(out_dir / "leakage_report.json", report)
    write_json(out_dir / "candidate_input_feature_schema.json", candidate_feature_manifest())
    return {
        "schema_version": "cozmio_worldbench_round2_sealed_export_v1",
        "sealed_candidate_input_refs": sealed_refs,
        "gold_refs": gold_refs,
        "split_counts": {split: len(sealed[split]) for split in SPLITS},
        "leakage_report_ref": "leakage_report.json",
        "candidate_input_feature_schema_ref": "candidate_input_feature_schema.json",
        "forbidden_path_count": report["forbidden_path_count"],
    }


def export_from_dataset(dataset: Path, out_dir: Path) -> dict[str, Any]:
    records = list(iter_jsonl(dataset))
    manifest = write_sealed_inputs(out_dir, records)
    write_json(out_dir / "sealed_export_manifest.json", manifest)
    return manifest


def main() -> None:
    parser = argparse.ArgumentParser(description="Export Round 2 sealed candidate inputs and separate gold records")
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    manifest = export_from_dataset(args.dataset, args.out)
    print(f"sealed_export_manifest={args.out / 'sealed_export_manifest.json'}")
    print(f"forbidden_path_count={manifest['forbidden_path_count']}")
    if manifest["forbidden_path_count"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
