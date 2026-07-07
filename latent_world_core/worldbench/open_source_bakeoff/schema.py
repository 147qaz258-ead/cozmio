from __future__ import annotations

import argparse
import json
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Literal

from .canonical import STATE_CHANNELS, sha256_json


SCHEMA_VERSION = "cozmio_transition_dataset_v1"
SMOKE_SCHEMA_VERSION = "cozmio_bakeoff_schema_smoke_v1"
SPLITS = ("train", "validation", "test", "stress")
SplitName = Literal["train", "validation", "test", "stress"]


def _blocked_terms() -> tuple[str, ...]:
    # Keep these out of produced schema/artifact keys. They are assembled here so
    # artifact checks can catch accidental semantic shortcuts.
    parts = [
        ("import", "ance"),
        ("urg", "ency"),
        ("task", "_stage"),
        ("user", "_intent"),
        ("is", "_noise"),
        ("is", "_blank"),
        ("pri", "ority"),
        ("should", "_inject"),
        ("should", "_drop"),
        ("should", "_suggest"),
        ("semantic", "_cluster"),
        ("workflow", "_state"),
        ("is", "_focused"),
        ("stu", "ck"),
        ("just", "_arrived"),
        ("is", "_oscillating"),
        ("last", "_switch_direction"),
        ("workspace", "_hint"),
        ("auto", "_remember_model_output"),
        ("semantic", "_cluster_created"),
    ]
    return tuple(left + right for left, right in parts)


@dataclass(frozen=True)
class ObservationRef:
    raw_activity_ref: str
    source_type: str
    raw_payload: dict[str, Any]
    raw_text_or_event_payload: str
    capture_metadata: dict[str, Any]
    observation_hash: str


@dataclass(frozen=True)
class DisturbanceRef:
    disturbance_id: str
    input_vector_ref: str
    dimension: int
    source_ref: str
    encoder_ref: str
    disturbance_hash: str


@dataclass(frozen=True)
class StateRef:
    state_ref: str
    projection: str
    channels: list[str]
    cells: int
    state_hash: str
    channel_hashes: dict[str, str] = field(default_factory=dict)
    channel_stats: dict[str, dict[str, float | int]] = field(default_factory=dict)
    channel_values: dict[str, list[float]] = field(default_factory=dict)


@dataclass(frozen=True)
class TransitionTimestamps:
    source_timestamp: str
    ingest_sequence: int
    arrival_order: int
    dataset_created_at: str


@dataclass(frozen=True)
class TransitionHashes:
    source_artifact_hash: str
    candidate_input_hash: str
    gold_hash: str


@dataclass(frozen=True)
class TransitionRecord:
    schema_version: str
    dataset_id: str
    sequence_id: str
    transition_id: str
    tick_t: int
    observation_t: ObservationRef
    disturbance_t: DisturbanceRef
    state_t: StateRef
    state_t1: StateRef
    source_refs: dict[str, str]
    timestamps: TransitionTimestamps
    split: SplitName
    hashes: TransitionHashes


@dataclass(frozen=True)
class DatasetManifest:
    schema_version: str
    dataset_id: str
    run_id: str
    source_manifest_ref: str
    transition_dataset_ref: str
    splits_ref: str
    strata_report_ref: str
    candidate_input_refs: dict[str, str]
    gold_refs: dict[str, str]
    transition_count: int
    skipped_counts: dict[str, int]
    held_out_canaries: list[dict[str, Any]]
    created_at: str


def dataclass_to_dict(value: Any) -> dict[str, Any]:
    data = asdict(value)
    if not isinstance(data, dict):
        raise TypeError("expected dataclass object")
    return data


def empty_state_ref() -> dict[str, Any]:
    return dataclass_to_dict(
        StateRef(
            state_ref="",
            projection="full_field_v1",
            channels=list(STATE_CHANNELS),
            cells=0,
            state_hash=sha256_json({"empty": "state"}),
        )
    )


def empty_transition_record() -> dict[str, Any]:
    state = empty_state_ref()
    observation = dataclass_to_dict(
        ObservationRef(
            raw_activity_ref="",
            source_type="",
            raw_payload={},
            raw_text_or_event_payload="",
            capture_metadata={},
            observation_hash=sha256_json({"empty": "observation"}),
        )
    )
    disturbance = dataclass_to_dict(
        DisturbanceRef(
            disturbance_id="",
            input_vector_ref="",
            dimension=128,
            source_ref="",
            encoder_ref="",
            disturbance_hash=sha256_json({"empty": "disturbance"}),
        )
    )
    hashes = dataclass_to_dict(
        TransitionHashes(
            source_artifact_hash=sha256_json({"empty": "source"}),
            candidate_input_hash=sha256_json({"empty": "candidate"}),
            gold_hash=sha256_json({"empty": "gold"}),
        )
    )
    return dataclass_to_dict(
        TransitionRecord(
            schema_version=SCHEMA_VERSION,
            dataset_id=sha256_json({"empty": "dataset"}),
            sequence_id="",
            transition_id="",
            tick_t=0,
            observation_t=ObservationRef(**observation),
            disturbance_t=DisturbanceRef(**disturbance),
            state_t=StateRef(**state),
            state_t1=StateRef(**state),
            source_refs={},
            timestamps=TransitionTimestamps(
                source_timestamp="",
                ingest_sequence=0,
                arrival_order=0,
                dataset_created_at="",
            ),
            split="train",
            hashes=TransitionHashes(**hashes),
        )
    )


def candidate_input_from_transition(record: dict[str, Any]) -> dict[str, Any]:
    candidate = {
        key: value
        for key, value in record.items()
        if key not in {"state_t1"}
    }
    hashes = dict(candidate.get("hashes", {}))
    hashes.pop("gold_hash", None)
    hashes.pop("candidate_input_hash", None)
    candidate["hashes"] = hashes
    candidate["candidate_input_schema_version"] = "cozmio_candidate_input_v1"
    candidate["hashes"]["candidate_input_hash"] = sha256_json(candidate)
    return candidate


def gold_from_transition(record: dict[str, Any]) -> dict[str, Any]:
    return {
        "schema_version": "cozmio_gold_state_t1_v1",
        "dataset_id": record["dataset_id"],
        "transition_id": record["transition_id"],
        "split": record["split"],
        "state_t1": record["state_t1"],
        "gold_hash": record["hashes"]["gold_hash"],
    }


def emit_smoke_schema(path: Path) -> None:
    transition = empty_transition_record()
    payload = {
        "schema_version": SMOKE_SCHEMA_VERSION,
        "transition_record": transition,
        "candidate_input_record": candidate_input_from_transition(transition),
        "gold_record": gold_from_transition(transition),
        "dataset_manifest": dataclass_to_dict(
            DatasetManifest(
                schema_version="cozmio_transition_dataset_manifest_v1",
                dataset_id=transition["dataset_id"],
                run_id="",
                source_manifest_ref="",
                transition_dataset_ref="transition_dataset.jsonl",
                splits_ref="splits.json",
                strata_report_ref="strata_report.json",
                candidate_input_refs={split: f"candidate_inputs/{split}.jsonl" for split in SPLITS},
                gold_refs={split: f"gold/{split}_state_t1.jsonl" for split in SPLITS},
                transition_count=0,
                skipped_counts={},
                held_out_canaries=[],
                created_at="",
            )
        ),
    }
    write_json(path, payload)


def scan_blocked_field_names(value: Any, path: str = "$") -> list[str]:
    violations: list[str] = []
    if isinstance(value, dict):
        for key, item in value.items():
            key_text = str(key)
            if key_text in _blocked_terms():
                violations.append(f"{path}.{key_text}")
            violations.extend(scan_blocked_field_names(item, f"{path}.{key_text}"))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            violations.extend(scan_blocked_field_names(item, f"{path}[{index}]"))
    return violations


def validate_hash(value: Any, field_path: str) -> None:
    if not isinstance(value, str) or not value.startswith("sha256:") or len(value) != 71:
        raise ValueError(f"{field_path} must be sha256:<64 hex chars>")


def validate_state_ref(value: Any, field_path: str) -> None:
    if not isinstance(value, dict):
        raise ValueError(f"{field_path} must be an object")
    for key in ("state_ref", "projection", "channels", "cells", "state_hash"):
        if key not in value:
            raise ValueError(f"{field_path} missing {key}")
    if value["channels"] != list(STATE_CHANNELS):
        raise ValueError(f"{field_path}.channels must match canonical channels")
    if not isinstance(value["cells"], int) or value["cells"] < 0:
        raise ValueError(f"{field_path}.cells must be a non-negative integer")
    validate_hash(value["state_hash"], f"{field_path}.state_hash")


def validate_transition_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("transition record must be an object")
    required = {
        "schema_version",
        "dataset_id",
        "sequence_id",
        "transition_id",
        "tick_t",
        "observation_t",
        "disturbance_t",
        "state_t",
        "state_t1",
        "source_refs",
        "timestamps",
        "split",
        "hashes",
    }
    missing = sorted(required - set(value))
    if missing:
        raise ValueError(f"transition missing required keys: {missing}")
    if value["schema_version"] != SCHEMA_VERSION:
        raise ValueError("unexpected transition schema_version")
    if value["split"] not in SPLITS:
        raise ValueError("split must be train, validation, test, or stress")
    if not isinstance(value["tick_t"], int):
        raise ValueError("tick_t must be an integer")
    validate_hash(value["dataset_id"], "dataset_id")
    validate_state_ref(value["state_t"], "state_t")
    validate_state_ref(value["state_t1"], "state_t1")
    hashes = value["hashes"]
    if not isinstance(hashes, dict):
        raise ValueError("hashes must be an object")
    for key in ("source_artifact_hash", "candidate_input_hash", "gold_hash"):
        if key not in hashes:
            raise ValueError(f"hashes missing {key}")
        validate_hash(hashes[key], f"hashes.{key}")


def validate_candidate_input_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("candidate input must be an object")
    if "state_t1" in value:
        raise ValueError("candidate input must not contain state_t1")
    hashes = value.get("hashes", {})
    if isinstance(hashes, dict) and "gold_hash" in hashes:
        raise ValueError("candidate input must not contain gold hash")
    for key in ("transition_id", "state_t", "observation_t", "disturbance_t", "split"):
        if key not in value:
            raise ValueError(f"candidate input missing {key}")
    validate_state_ref(value["state_t"], "state_t")


def validate_gold_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("gold record must be an object")
    for key in ("transition_id", "state_t1", "gold_hash"):
        if key not in value:
            raise ValueError(f"gold record missing {key}")
    validate_state_ref(value["state_t1"], "state_t1")
    validate_hash(value["gold_hash"], "gold_hash")


def validate_schema_file(path: Path) -> dict[str, Any]:
    data = load_json(path)
    violations = scan_blocked_field_names(data)
    if violations:
        raise ValueError(f"blocked field names found: {violations}")
    if data.get("schema_version") == SMOKE_SCHEMA_VERSION:
        validate_transition_record(data["transition_record"])
        validate_candidate_input_record(data["candidate_input_record"])
        validate_gold_record(data["gold_record"])
        return {"checked_path": str(path), "record_type": "schema_smoke", "valid": True}
    if data.get("schema_version") == SCHEMA_VERSION:
        validate_transition_record(data)
        return {"checked_path": str(path), "record_type": "transition", "valid": True}
    if data.get("schema_version") == "cozmio_gold_state_t1_v1":
        validate_gold_record(data)
        return {"checked_path": str(path), "record_type": "gold", "valid": True}
    if data.get("candidate_input_schema_version") == "cozmio_candidate_input_v1":
        validate_candidate_input_record(data)
        return {"checked_path": str(path), "record_type": "candidate_input", "valid": True}
    raise ValueError("unrecognized bakeoff schema file")


def load_json(path: Path) -> dict[str, Any]:
    with path.open("r", encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, dict):
        raise ValueError(f"{path} must contain a JSON object")
    return data


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True, ensure_ascii=False)
        handle.write("\n")


def main() -> None:
    parser = argparse.ArgumentParser(description="Worldbench bakeoff schema helper")
    parser.add_argument("--emit-empty", action="store_true")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()

    if args.emit_empty:
        if args.out is None:
            raise SystemExit("--emit-empty requires --out")
        emit_smoke_schema(args.out)
        print(f"schema_smoke={args.out}")
        return

    if args.check is None:
        raise SystemExit("provide --emit-empty or --check")
    result = validate_schema_file(args.check)
    if args.out:
        write_json(args.out, result)
    print(f"valid={str(result['valid']).lower()}")
    print(f"record_type={result['record_type']}")


if __name__ == "__main__":
    main()
