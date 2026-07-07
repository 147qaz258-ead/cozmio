from __future__ import annotations

import argparse
import hashlib
import json
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Iterable, Literal

from .input_features import build_candidate_input_features


SCHEMA_VERSION = "cozmio_worldbench_round2_eventful_transition_v1"
CANDIDATE_INPUT_SCHEMA_VERSION = "cozmio_worldbench_round2_candidate_input_v4"
GOLD_SCHEMA_VERSION = "cozmio_worldbench_round2_gold_v1"
CANDIDATE_OUTPUT_SCHEMA_VERSION = "cozmio_worldbench_round2_candidate_output_v3"
CANDIDATE_MANIFEST_SCHEMA_VERSION = "cozmio_worldbench_round2_candidate_manifest_v3"
SPLITS = ("train", "validation", "test", "stress")
SplitName = Literal["train", "validation", "test", "stress"]

REQUIRED_STRATA = (
    "stable_no_change",
    "window_switch",
    "process_change",
    "ocr_text_delta",
    "visual_delta_high",
    "visual_only_empty_ocr",
    "long_gap",
    "resume_after_gap",
    "repeated_mechanical_sequence",
)


def blocked_field_names() -> tuple[str, ...]:
    parts = [
        ("is", "_oscillating"),
        ("just", "_arrived"),
        ("last", "_switch_direction"),
        ("stu", "ck"),
        ("task", "_stage"),
        ("user", "_intent"),
        ("workspace", "_hint"),
        ("urg", "ency"),
        ("import", "ance"),
        ("is", "_focused"),
        ("auto", "_remember_model_output"),
    ]
    return tuple(left + right for left, right in parts)


def canonical_json(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def sha256_json(value: Any) -> str:
    return "sha256:" + hashlib.sha256(canonical_json(value).encode("utf-8")).hexdigest()


def sha256_text(value: str) -> str:
    return "sha256:" + hashlib.sha256(value.encode("utf-8", errors="replace")).hexdigest()


def safe_int(value: Any, default: int = 0) -> int:
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


def safe_float(value: Any, default: float = 0.0) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return default


@dataclass(frozen=True)
class FrameRef:
    frame_id: str
    timestamp_ms: int
    segment_id: str
    window_event_id: str
    video_path_ref: str
    offset_ms: int
    storage_kind: str
    visual_ref: str
    visual_hash: str
    file_size_bytes: int


@dataclass(frozen=True)
class WindowRef:
    window_event_id: str
    trigger_reason: str
    window_title_hash: str
    window_title_length: int
    process_name: str
    screen_rect: list[int | None]
    previous_window_event_id: str
    previous_window_title_hash: str
    previous_process_name: str


@dataclass(frozen=True)
class OcrRef:
    frame_id: str
    inherited_from_frame_id: str
    ocr_line_ids: list[int]
    line_count: int
    char_count: int
    text_hash: str
    text_preview_ref: dict[str, Any]
    bbox_stats: dict[str, float | int]
    confidence_stats: dict[str, float | int]
    symbol_ratio: float
    unicode_profile: dict[str, int]


@dataclass(frozen=True)
class ObservationBundleV3:
    frame_ref: FrameRef
    window_ref: WindowRef
    ocr_ref: OcrRef
    visual_ref: dict[str, Any]
    fact_stream_ref: dict[str, Any]
    projection_ref: dict[str, Any]
    observation_hash: str


@dataclass(frozen=True)
class MechanicalStateV1:
    schema_version: str
    projection: str
    values: dict[str, float]
    state_hash: str


@dataclass(frozen=True)
class TransitionHashesV1:
    source_artifact_hash: str
    candidate_input_hash: str
    gold_hash: str


@dataclass(frozen=True)
class TransitionRowV1:
    schema_version: str
    dataset_id: str
    transition_id: str
    sequence_id: str
    sequence_index: int
    timestamp_ms: int
    timestamp_gap_ms: int
    observation_t: ObservationBundleV3
    state_t: MechanicalStateV1
    actual_observation_t1: ObservationBundleV3
    actual_state_t1: MechanicalStateV1
    source_refs: dict[str, Any]
    mechanical_strata: dict[str, str]
    split: SplitName
    hashes: TransitionHashesV1


@dataclass(frozen=True)
class CandidateInputV4:
    candidate_input_schema_version: str
    dataset_id: str
    transition_id: str
    sequence_id: str
    sequence_index: int
    timestamp_ms: int
    timestamp_gap_ms: int
    observation_t: dict[str, Any]
    state_t: dict[str, Any]
    source_refs: dict[str, Any]
    mechanical_strata: dict[str, str]
    feature_schema_ref: dict[str, Any]
    history_t: list[dict[str, Any]]
    mechanical_deltas_t: dict[str, Any]
    ocr_surface_t: dict[str, Any]
    visual_descriptor_t: dict[str, Any]
    split: SplitName
    hashes: dict[str, str] = field(default_factory=dict)


def dataclass_to_dict(value: Any) -> dict[str, Any]:
    data = asdict(value)
    if not isinstance(data, dict):
        raise TypeError("expected dataclass object")
    return data


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def write_jsonl(path: Path, records: Iterable[dict[str, Any]]) -> int:
    count = 0
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            handle.write(canonical_json(record))
            handle.write("\n")
            count += 1
    return count


def iter_jsonl(path: Path) -> Iterable[dict[str, Any]]:
    with path.open("r", encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, start=1):
            line = line.rstrip("\n")
            if not line:
                continue
            data = json.loads(line)
            if not isinstance(data, dict):
                raise ValueError(f"{path}:{line_number} must contain a JSON object")
            yield data


def scan_blocked_field_names(value: Any, path: str = "$") -> list[str]:
    violations: list[str] = []
    if isinstance(value, dict):
        for key, item in value.items():
            if str(key) in blocked_field_names():
                violations.append(f"{path}.{key}")
            violations.extend(scan_blocked_field_names(item, f"{path}.{key}"))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            violations.extend(scan_blocked_field_names(item, f"{path}[{index}]"))
    return violations


def validate_hash(value: Any, path: str) -> None:
    if not isinstance(value, str) or not value.startswith("sha256:") or len(value) != 71:
        raise ValueError(f"{path} must be sha256:<64 hex chars>")


def validate_state(value: Any, path: str) -> None:
    if not isinstance(value, dict):
        raise ValueError(f"{path} must be an object")
    for key in ("schema_version", "projection", "values", "state_hash"):
        if key not in value:
            raise ValueError(f"{path} missing {key}")
    validate_hash(value["state_hash"], f"{path}.state_hash")


def validate_observation(value: Any, path: str) -> None:
    if not isinstance(value, dict):
        raise ValueError(f"{path} must be an object")
    for key in ("frame_ref", "window_ref", "ocr_ref", "visual_ref", "observation_hash"):
        if key not in value:
            raise ValueError(f"{path} missing {key}")
    validate_hash(value["observation_hash"], f"{path}.observation_hash")
    validate_hash(value["ocr_ref"].get("text_hash"), f"{path}.ocr_ref.text_hash")


def validate_transition_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("transition must be an object")
    violations = scan_blocked_field_names(value)
    if violations:
        raise ValueError(f"blocked field names found: {violations}")
    required = {
        "schema_version",
        "dataset_id",
        "transition_id",
        "sequence_id",
        "sequence_index",
        "timestamp_ms",
        "timestamp_gap_ms",
        "observation_t",
        "state_t",
        "actual_observation_t1",
        "actual_state_t1",
        "source_refs",
        "mechanical_strata",
        "split",
        "hashes",
    }
    missing = sorted(required - set(value))
    if missing:
        raise ValueError(f"transition missing {missing}")
    if value["schema_version"] != SCHEMA_VERSION:
        raise ValueError("unexpected transition schema")
    if value["split"] not in SPLITS:
        raise ValueError("unexpected split")
    for key in REQUIRED_STRATA:
        if key not in value["mechanical_strata"]:
            raise ValueError(f"mechanical_strata missing {key}")
    validate_hash(value["dataset_id"], "dataset_id")
    validate_observation(value["observation_t"], "observation_t")
    validate_observation(value["actual_observation_t1"], "actual_observation_t1")
    validate_state(value["state_t"], "state_t")
    validate_state(value["actual_state_t1"], "actual_state_t1")
    for key in ("source_artifact_hash", "candidate_input_hash", "gold_hash"):
        validate_hash(value.get("hashes", {}).get(key), f"hashes.{key}")


def candidate_input_from_transition(record: dict[str, Any], history_records: list[dict[str, Any]] | None = None) -> dict[str, Any]:
    features = build_candidate_input_features(record, history_records=history_records)
    payload = dataclass_to_dict(
        CandidateInputV4(
            candidate_input_schema_version=CANDIDATE_INPUT_SCHEMA_VERSION,
            dataset_id=record["dataset_id"],
            transition_id=record["transition_id"],
            sequence_id=record["sequence_id"],
            sequence_index=record["sequence_index"],
            timestamp_ms=record["timestamp_ms"],
            timestamp_gap_ms=record["timestamp_gap_ms"],
            observation_t=record["observation_t"],
            state_t=record["state_t"],
            source_refs=record["source_refs"],
            mechanical_strata=record["mechanical_strata"],
            feature_schema_ref=features["feature_schema_ref"],
            history_t=features["history_t"],
            mechanical_deltas_t=features["mechanical_deltas_t"],
            ocr_surface_t=features["ocr_surface_t"],
            visual_descriptor_t=features["visual_descriptor_t"],
            split=record["split"],
            hashes={"source_artifact_hash": record["hashes"]["source_artifact_hash"]},
        )
    )
    payload["hashes"]["candidate_input_hash"] = sha256_json(payload)
    return payload


def gold_from_transition(record: dict[str, Any]) -> dict[str, Any]:
    payload = {
        "schema_version": GOLD_SCHEMA_VERSION,
        "dataset_id": record["dataset_id"],
        "transition_id": record["transition_id"],
        "split": record["split"],
        "actual_observation_t1": record["actual_observation_t1"],
        "actual_state_t1": record["actual_state_t1"],
    }
    payload["gold_hash"] = sha256_json(payload)
    return payload


def validate_candidate_input_record(value: Any) -> None:
    from .leakage import assert_no_leakage

    if not isinstance(value, dict):
        raise ValueError("candidate input must be an object")
    if value.get("candidate_input_schema_version") != CANDIDATE_INPUT_SCHEMA_VERSION:
        raise ValueError("unexpected candidate input schema")
    assert_no_leakage(value)
    validate_state(value["state_t"], "state_t")
    validate_observation(value["observation_t"], "observation_t")
    for key in ("feature_schema_ref", "history_t", "mechanical_deltas_t", "ocr_surface_t", "visual_descriptor_t"):
        if key not in value:
            raise ValueError(f"candidate input missing {key}")
    if not isinstance(value["history_t"], list) or not value["history_t"]:
        raise ValueError("candidate input history_t must be a non-empty list")
    validate_hash(value["hashes"]["candidate_input_hash"], "hashes.candidate_input_hash")


def validate_gold_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("gold record must be an object")
    if value.get("schema_version") != GOLD_SCHEMA_VERSION:
        raise ValueError("unexpected gold schema")
    for key in ("dataset_id", "transition_id", "split", "actual_observation_t1", "actual_state_t1", "gold_hash"):
        if key not in value:
            raise ValueError(f"gold record missing {key}")
    validate_observation(value["actual_observation_t1"], "actual_observation_t1")
    validate_state(value["actual_state_t1"], "actual_state_t1")
    validate_hash(value["gold_hash"], "gold_hash")


def self_test_payload() -> dict[str, Any]:
    empty_hash = sha256_json({"empty": True})
    frame = FrameRef("frame-1", 1, "segment-1", "window-1", "videos/x", 0, "jpeg_sequence", "", empty_hash, 0)
    window = WindowRef("window-1", "WindowChange", empty_hash, 4, "proc.exe", [0, 0, 100, 100], "", "", "")
    ocr = OcrRef("frame-1", "", [], 0, 0, empty_hash, {"char_count": 0}, {}, {}, 0.0, {})
    obs_payload = {
        "frame_ref": dataclass_to_dict(frame),
        "window_ref": dataclass_to_dict(window),
        "ocr_ref": dataclass_to_dict(ocr),
        "visual_ref": {"visual_ref": "", "visual_hash": empty_hash, "visual_evidence_present": False},
        "fact_stream_ref": {"available": False},
        "projection_ref": {"available": False},
    }
    obs = ObservationBundleV3(**obs_payload, observation_hash=sha256_json(obs_payload))
    state = MechanicalStateV1(
        "cozmio_worldbench_round2_mechanical_state_v1",
        "mechanical_observation_state_v1",
        {"ocr_char_count": 0.0, "visual_ref_present": 0.0},
        sha256_json({"state": 1}),
    )
    row = dataclass_to_dict(
        TransitionRowV1(
            SCHEMA_VERSION,
            sha256_json({"dataset": 1}),
            "transition-1",
            "sequence-1",
            0,
            1,
            0,
            obs,
            state,
            obs,
            state,
            {"source_root": "self_test", "frame_id": "frame-1"},
            {key: "yes" if key == "stable_no_change" else "no" for key in REQUIRED_STRATA},
            "train",
            TransitionHashesV1(empty_hash, empty_hash, empty_hash),
        )
    )
    candidate = candidate_input_from_transition(row)
    row["hashes"]["candidate_input_hash"] = candidate["hashes"]["candidate_input_hash"]
    row["hashes"]["gold_hash"] = gold_from_transition(row)["gold_hash"]
    validate_transition_record(row)
    validate_candidate_input_record(candidate)
    gold = gold_from_transition(row)
    validate_gold_record(gold)
    return {"transition": row, "candidate_input": candidate, "gold": gold}


def main() -> None:
    parser = argparse.ArgumentParser(description="Round 2 schema helpers")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if not args.self_test:
        raise SystemExit("provide --self-test")
    payload = self_test_payload()
    print(json.dumps({"ok": True, "schemas": [payload["transition"]["schema_version"], payload["candidate_input"]["candidate_input_schema_version"]]}, indent=2))


if __name__ == "__main__":
    main()
