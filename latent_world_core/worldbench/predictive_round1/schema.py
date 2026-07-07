from __future__ import annotations

import argparse
import json
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any, Literal

from .canonical import STATE_FEATURES, sha256_json


SCHEMA_VERSION = "cozmio_predictive_round1_transition_v2"
CANDIDATE_INPUT_SCHEMA_VERSION = "cozmio_predictive_round1_candidate_input_v2"
VISUAL_SIDECAR_SCHEMA_VERSION = "cozmio_predictive_round1_visual_sidecar_v1"
SPLITS = ("train", "validation", "test", "stress")
SplitName = Literal["train", "validation", "test", "stress"]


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


@dataclass(frozen=True)
class VisualSidecarRef:
    visual_ref: str
    visual_hash: str
    visual_feature_ref: str
    visual_feature_method: str
    visual_evidence_present: bool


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
class ProjectionRef:
    world_current_ref: str
    freshness_status: str
    source_range: dict[str, Any]
    projection_hash: str


@dataclass(frozen=True)
class ObservationBundleV2:
    frame_ref: FrameRef
    window_ref: WindowRef
    ocr_ref: OcrRef
    visual_sidecar_ref: VisualSidecarRef
    fact_stream_ref: dict[str, Any]
    projection_ref: ProjectionRef
    observation_hash: str


@dataclass(frozen=True)
class CanonicalStateV2:
    schema_version: str
    projection: str
    features: list[str]
    values: dict[str, float]
    state_hash: str


@dataclass(frozen=True)
class TransitionHashesV2:
    source_artifact_hash: str
    candidate_input_hash: str
    gold_hash: str


@dataclass(frozen=True)
class TransitionRowV2:
    schema_version: str
    dataset_id: str
    transition_id: str
    sequence_id: str
    sequence_index: int
    timestamp_ms: int
    timestamp_gap_ms: int
    observation_t: ObservationBundleV2
    state_t: CanonicalStateV2
    actual_observation_t1: ObservationBundleV2
    actual_state_t1: CanonicalStateV2
    source_refs: dict[str, Any]
    mechanical_strata: dict[str, Any]
    split: SplitName
    hashes: TransitionHashesV2


@dataclass(frozen=True)
class CandidateInputV2:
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
    mechanical_strata: dict[str, Any]
    split: SplitName
    hashes: dict[str, str]


@dataclass(frozen=True)
class CandidatePredictionV2:
    schema_version: str
    candidate_id: str
    transition_id: str
    predicted_observation_features_t1: dict[str, Any]
    predicted_state_t1: dict[str, Any]
    prediction_ref: str
    diagnostics: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class CandidateManifestV2:
    schema_version: str
    candidate_id: str
    candidate_kind: str
    transition_model_family: str
    learned_dynamics: bool
    online_update_supported: bool
    parameter_count: int
    trainable_parameter_hash: str
    checkpoint_ref: str
    learning_curve_ref: str
    optimizer_config_hash: str
    train_split_id: str
    validation_split_id: str
    final_test_once: bool
    input_schema_version: str
    output_schema_version: str


@dataclass(frozen=True)
class ScoreReportV2:
    schema_version: str
    dataset_id: str
    run_id: str
    scored_transition_count: int
    split_counts: dict[str, int]
    strata_counts: dict[str, Any]
    coverage_failures: list[dict[str, Any]]


def dataclass_to_dict(value: Any) -> dict[str, Any]:
    data = asdict(value)
    if not isinstance(data, dict):
        raise TypeError("expected dataclass object")
    return data


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True, ensure_ascii=False)
        handle.write("\n")


def write_jsonl(path: Path, records: list[dict[str, Any]]) -> int:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            json.dump(record, handle, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
            handle.write("\n")
    return len(records)


def iter_jsonl(path: Path):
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
    for key in ("schema_version", "projection", "features", "values", "state_hash"):
        if key not in value:
            raise ValueError(f"{path} missing {key}")
    if value["features"] != list(STATE_FEATURES):
        raise ValueError(f"{path}.features must match canonical features")
    validate_hash(value["state_hash"], f"{path}.state_hash")


def validate_observation(value: Any, path: str) -> None:
    if not isinstance(value, dict):
        raise ValueError(f"{path} must be an object")
    for key in ("frame_ref", "window_ref", "ocr_ref", "visual_sidecar_ref", "projection_ref", "observation_hash"):
        if key not in value:
            raise ValueError(f"{path} missing {key}")
    validate_hash(value["observation_hash"], f"{path}.observation_hash")
    text_hash = value.get("ocr_ref", {}).get("text_hash")
    validate_hash(text_hash, f"{path}.ocr_ref.text_hash")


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
        raise ValueError("unexpected schema_version")
    if value["split"] not in SPLITS:
        raise ValueError("unexpected split")
    validate_hash(value["dataset_id"], "dataset_id")
    validate_observation(value["observation_t"], "observation_t")
    validate_observation(value["actual_observation_t1"], "actual_observation_t1")
    validate_state(value["state_t"], "state_t")
    validate_state(value["actual_state_t1"], "actual_state_t1")
    for key in ("source_artifact_hash", "candidate_input_hash", "gold_hash"):
        validate_hash(value.get("hashes", {}).get(key), f"hashes.{key}")


def candidate_input_from_transition(record: dict[str, Any]) -> dict[str, Any]:
    candidate = CandidateInputV2(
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
        split=record["split"],
        hashes={
            "source_artifact_hash": record["hashes"]["source_artifact_hash"],
        },
    )
    data = dataclass_to_dict(candidate)
    data["hashes"]["candidate_input_hash"] = sha256_json(data)
    return data


def gold_from_transition(record: dict[str, Any]) -> dict[str, Any]:
    return {
        "schema_version": "cozmio_predictive_round1_gold_v1",
        "dataset_id": record["dataset_id"],
        "transition_id": record["transition_id"],
        "split": record["split"],
        "actual_observation_t1": record["actual_observation_t1"],
        "actual_state_t1": record["actual_state_t1"],
        "gold_hash": record["hashes"]["gold_hash"],
    }


def validate_candidate_input_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("candidate input must be an object")
    if "actual_state_t1" in value or "actual_observation_t1" in value:
        raise ValueError("candidate input must not contain target fields")
    if value.get("candidate_input_schema_version") != CANDIDATE_INPUT_SCHEMA_VERSION:
        raise ValueError("unexpected candidate input schema")
    validate_state(value["state_t"], "state_t")
    validate_observation(value["observation_t"], "observation_t")
    validate_hash(value["hashes"]["candidate_input_hash"], "hashes.candidate_input_hash")


def validate_gold_record(value: Any) -> None:
    if not isinstance(value, dict):
        raise ValueError("gold record must be an object")
    if value.get("schema_version") != "cozmio_predictive_round1_gold_v1":
        raise ValueError("unexpected gold schema")
    for key in ("dataset_id", "transition_id", "split", "actual_observation_t1", "actual_state_t1", "gold_hash"):
        if key not in value:
            raise ValueError(f"gold record missing {key}")
    if value["split"] not in SPLITS:
        raise ValueError("unexpected gold split")
    validate_hash(value["dataset_id"], "dataset_id")
    validate_observation(value["actual_observation_t1"], "actual_observation_t1")
    validate_state(value["actual_state_t1"], "actual_state_t1")
    validate_hash(value["gold_hash"], "gold_hash")


def self_test_payload() -> dict[str, Any]:
    empty_hash = sha256_json({"empty": True})
    visual = VisualSidecarRef("", empty_hash, "", "not_computed", False)
    frame = FrameRef("frame-1", 1, "seg-1", "win-1", "videos/x", 0, "jpeg_sequence", "", empty_hash, 0)
    window = WindowRef("win-1", "WindowChange", empty_hash, 4, "proc.exe", [0, 0, 100, 100], "", "", "")
    ocr = OcrRef("frame-1", "", [], 0, 0, empty_hash, {"char_count": 0}, {}, {}, 0.0, {})
    projection = ProjectionRef("", "missing", {}, empty_hash)
    observation = ObservationBundleV2(frame, window, ocr, visual, {"available": False}, projection, sha256_json({"obs": 1}))
    state = CanonicalStateV2(
        "cozmio_round1_canonical_state_v1",
        "mechanical_observation_state_v1",
        list(STATE_FEATURES),
        {key: 0.0 for key in STATE_FEATURES},
        sha256_json({"state": 1}),
    )
    record = dataclass_to_dict(
        TransitionRowV2(
            SCHEMA_VERSION,
            sha256_json({"dataset": 1}),
            "transition-1",
            "sequence-1",
            0,
            1,
            0,
            observation,
            state,
            observation,
            state,
            {"source_root": "self_test"},
            {"all": "all"},
            "train",
            TransitionHashesV2(empty_hash, empty_hash, state.state_hash),
        )
    )
    candidate = candidate_input_from_transition(record)
    record["hashes"]["candidate_input_hash"] = candidate["hashes"]["candidate_input_hash"]
    validate_transition_record(record)
    validate_candidate_input_record(candidate)
    validate_gold_record(gold_from_transition(record))
    return {"transition": record, "candidate_input": candidate, "gold": gold_from_transition(record)}


def main() -> None:
    parser = argparse.ArgumentParser(description="Predictive Round 1 schema helper")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    if not args.self_test:
        raise SystemExit("provide --self-test")
    payload = self_test_payload()
    if args.out:
        write_json(args.out, {"schema_version": "cozmio_predictive_round1_schema_self_test_v1", **payload})
    print("schema_self_test=pass")
    print(f"transition_schema={payload['transition']['schema_version']}")
    print(f"candidate_input_schema={payload['candidate_input']['candidate_input_schema_version']}")


if __name__ == "__main__":
    main()
