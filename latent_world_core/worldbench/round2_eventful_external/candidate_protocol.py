from __future__ import annotations

import argparse
import json
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable, Protocol, runtime_checkable

from .leakage import assert_no_leakage
from .schema import (
    CANDIDATE_INPUT_SCHEMA_VERSION,
    CANDIDATE_MANIFEST_SCHEMA_VERSION,
    CANDIDATE_OUTPUT_SCHEMA_VERSION,
    canonical_json,
    sha256_json,
    validate_candidate_input_record,
    write_json,
    write_jsonl,
)


ALLOWED_FAILURE_STATUSES = {
    "failed_dependency",
    "interface_mismatch",
    "skipped_by_config",
    "encoder_unavailable",
    "action_trace_boundary_violation",
    "runtime_failure",
}


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def transition_id(sample: dict[str, Any]) -> str:
    return str(sample.get("transition_id") or "")


def state_from_sample(sample: dict[str, Any]) -> dict[str, Any]:
    value = sample.get("state_t")
    return value if isinstance(value, dict) else {}


def observation_from_sample(sample: dict[str, Any]) -> dict[str, Any]:
    value = sample.get("observation_t")
    return value if isinstance(value, dict) else {}


def make_prediction_record(
    candidate_id: str,
    sample: dict[str, Any],
    predicted_state_t1: dict[str, Any],
    *,
    predicted_observation_features_t1: dict[str, Any] | None = None,
    diagnostics: dict[str, Any] | None = None,
) -> dict[str, Any]:
    validate_candidate_input_record(sample)
    payload = {
        "schema_version": CANDIDATE_OUTPUT_SCHEMA_VERSION,
        "record_kind": "prediction",
        "candidate_id": candidate_id,
        "transition_id": transition_id(sample),
        "predicted_state_t1": predicted_state_t1,
        "predicted_observation_features_t1": predicted_observation_features_t1 or {},
        "diagnostics": diagnostics or {},
        "created_at": now_iso(),
    }
    payload["prediction_hash"] = sha256_json(
        {
            "candidate_id": candidate_id,
            "transition_id": payload["transition_id"],
            "predicted_state_t1": predicted_state_t1,
            "predicted_observation_features_t1": payload["predicted_observation_features_t1"],
        }
    )
    return payload


def make_failure_record(
    candidate_id: str,
    status: str,
    stage: str,
    error: BaseException | str,
    metadata: dict[str, Any] | None = None,
) -> dict[str, Any]:
    if status not in ALLOWED_FAILURE_STATUSES:
        raise ValueError(f"unsupported failure status: {status}")
    return {
        "schema_version": CANDIDATE_OUTPUT_SCHEMA_VERSION,
        "record_kind": "failure",
        "candidate_id": candidate_id,
        "status": status,
        "stage": stage,
        "error_type": type(error).__name__ if isinstance(error, BaseException) else "Failure",
        "error_message": str(error),
        "metadata": metadata or {},
        "created_at": now_iso(),
    }


def manifest_payload(
    *,
    candidate_id: str,
    family: str,
    dependency_status: str,
    integrated: bool,
    candidate_kind: str = "predictive",
    model_metadata: dict[str, Any] | None = None,
    source_artifact_refs: dict[str, str] | None = None,
    output_refs: dict[str, str] | None = None,
    log_refs: dict[str, str] | None = None,
    read_set: list[str] | None = None,
    status: str = "available",
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    payload = {
        "schema_version": CANDIDATE_MANIFEST_SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "candidate_kind": candidate_kind,
        "family": family,
        "dependency_status": dependency_status,
        "integrated": bool(integrated),
        "status": status,
        "input_schema_version": CANDIDATE_INPUT_SCHEMA_VERSION,
        "output_schema_version": CANDIDATE_OUTPUT_SCHEMA_VERSION,
        "source_artifact_refs": source_artifact_refs or {},
        "model_metadata": model_metadata or {},
        "output_refs": output_refs or {},
        "log_refs": log_refs or {},
        "read_set": read_set or [],
        "self_reported_scores_ignored": True,
        "created_at": now_iso(),
    }
    if dependency_status != "usable_candidate" and payload["integrated"]:
        raise ValueError("failed or unverified candidates cannot be marked integrated")
    payload["manifest_hash"] = sha256_json({key: value for key, value in payload.items() if key != "manifest_hash"})
    if extra:
        payload.update(extra)
        payload["manifest_hash"] = sha256_json({key: value for key, value in payload.items() if key != "manifest_hash"})
    return payload


def validate_candidate_output_record(record: dict[str, Any]) -> None:
    if record.get("schema_version") != CANDIDATE_OUTPUT_SCHEMA_VERSION:
        raise ValueError("unexpected candidate output schema")
    kind = record.get("record_kind")
    if kind == "prediction":
        for key in ("candidate_id", "transition_id", "predicted_state_t1", "prediction_hash"):
            if key not in record:
                raise ValueError(f"prediction missing {key}")
        assert_no_leakage(record.get("diagnostics", {}))
        return
    if kind == "failure":
        if record.get("status") not in ALLOWED_FAILURE_STATUSES:
            raise ValueError("failure record has unsupported status")
        return
    raise ValueError("candidate output record must be prediction or failure")


@runtime_checkable
class CandidateV3(Protocol):
    candidate_id: str

    def fit_offline(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        ...

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        ...

    def observe_after_prediction(self, transition_id: str, observed_gold: dict[str, Any]) -> dict[str, Any]:
        ...

    def rollout_k(self, sample: dict[str, Any], k: int) -> list[dict[str, Any]]:
        ...

    def metadata(self) -> dict[str, Any]:
        ...


class BaseCandidate:
    candidate_id = "base"
    family = "none"
    candidate_kind = "baseline"
    dependency_status = "usable_candidate"
    integrated = True

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        self.config = dict(config or {})
        self.artifact_dir = Path(str(self.config.get("artifact_dir") or "."))

    def fit_offline(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        del train, validation, config
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        validate_candidate_input_record(sample)
        return make_prediction_record(self.candidate_id, sample, state_from_sample(sample), diagnostics={"baseline": "persistence"})

    def observe_after_prediction(self, transition_id: str, observed_gold: dict[str, Any]) -> dict[str, Any]:
        del observed_gold
        return {"candidate_id": self.candidate_id, "transition_id": transition_id, "observed": True, "updated": False}

    def rollout_k(self, sample: dict[str, Any], k: int) -> list[dict[str, Any]]:
        return [self.predict_before_update(sample) for _ in range(max(0, int(k)))]

    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            family=self.family,
            dependency_status=self.dependency_status,
            integrated=self.integrated,
            model_metadata={"config_hash": sha256_json(self.config)},
        )


class UnavailableCandidate(BaseCandidate):
    candidate_kind = "unavailable"
    dependency_status = "failed_dependency"
    integrated = False

    def __init__(self, candidate_id: str, reason: str, metadata: dict[str, Any] | None = None) -> None:
        super().__init__({})
        self.candidate_id = candidate_id
        self.reason = reason
        self.failure_metadata = metadata or {}

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        validate_candidate_input_record(sample)
        return make_failure_record(self.candidate_id, "failed_dependency", "predict_before_update", self.reason, self.failure_metadata)

    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind="unavailable",
            family="unavailable",
            dependency_status="failed_dependency",
            integrated=False,
            status="failed",
            model_metadata=self.failure_metadata,
        )


def write_outputs(path: Path, records: Iterable[dict[str, Any]]) -> Path:
    rows = list(records)
    for row in rows:
        validate_candidate_output_record(row)
    write_jsonl(path, rows)
    return path


def run_self_test() -> dict[str, Any]:
    sample = {
        "candidate_input_schema_version": CANDIDATE_INPUT_SCHEMA_VERSION,
        "dataset_id": sha256_json({"dataset": 1}),
        "transition_id": "t0",
        "sequence_id": "s0",
        "sequence_index": 0,
        "timestamp_ms": 1,
        "timestamp_gap_ms": 0,
        "observation_t": {
            "frame_ref": {"frame_id": "f0", "visual_hash": sha256_json({"v": 0})},
            "window_ref": {},
            "ocr_ref": {"text_hash": sha256_json({"text": ""})},
            "visual_ref": {},
            "observation_hash": sha256_json({"obs": 0}),
        },
        "state_t": {
            "schema_version": "state",
            "projection": "mechanical",
            "values": {"x": 1.0},
            "state_hash": sha256_json({"state": 0}),
        },
        "source_refs": {"source_root": "self_test"},
        "mechanical_strata": {},
        "split": "train",
        "hashes": {"source_artifact_hash": sha256_json({"source": 0})},
    }
    sample["hashes"]["candidate_input_hash"] = sha256_json(sample)
    prediction = BaseCandidate().predict_before_update(sample)
    validate_candidate_output_record(prediction)
    manifest = BaseCandidate().metadata()
    return {
        "ok": True,
        "prediction_hash": prediction["prediction_hash"],
        "manifest_hash": manifest["manifest_hash"],
        "manifest_bytes": len(canonical_json(manifest).encode("utf-8")),
    }


def main() -> None:
    parser = argparse.ArgumentParser(description="Round 2 candidate protocol v3")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--manifest-out", type=Path)
    args = parser.parse_args()
    if not args.self_test:
        raise SystemExit("provide --self-test")
    result = run_self_test()
    if args.manifest_out:
        write_json(args.manifest_out, result)
    print(json.dumps(result, indent=2, sort_keys=True))


if __name__ == "__main__":
    main()
