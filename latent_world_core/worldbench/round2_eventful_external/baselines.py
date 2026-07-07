from __future__ import annotations

import hashlib
import json
import math
import statistics
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable


INPUT_SCHEMA_VERSION = "cozmio_round2_eventful_external_candidate_input_v1"
OUTPUT_SCHEMA_VERSION = "cozmio_round2_eventful_external_prediction_v1"
MANIFEST_SCHEMA_VERSION = "cozmio_round2_eventful_external_candidate_manifest_v1"
FORBIDDEN_INPUT_KEYS = (
    "actual_next_state",
    "actual_observation_t1",
    "gold_ref",
    "next_observation",
    "next_state",
    "next_visual_ref",
    "state_t1",
    "target_observation_t1",
    "target_state",
)


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def canonical_json(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def stable_hash(value: Any) -> str:
    return "sha256:" + hashlib.sha256(canonical_json(value).encode("utf-8")).hexdigest()


def write_json(path: Path, payload: Any) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    return path


def write_jsonl(path: Path, rows: Iterable[dict[str, Any]]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for row in rows:
            handle.write(canonical_json(row))
            handle.write("\n")
    return path


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    if not path.exists():
        return rows
    with path.open("r", encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, start=1):
            text = line.strip()
            if not text:
                continue
            value = json.loads(text)
            if not isinstance(value, dict):
                raise ValueError(f"{path}:{line_number} must be a JSON object")
            rows.append(value)
    return rows


def transition_id(sample: dict[str, Any]) -> str:
    return str(sample.get("transition_id") or sample.get("id") or "")


def state_from_sample(sample: dict[str, Any]) -> dict[str, Any]:
    value = sample.get("state_t") or sample.get("current_state") or sample.get("state") or {}
    return value if isinstance(value, dict) else {}


def observation_from_sample(sample: dict[str, Any]) -> dict[str, Any]:
    value = sample.get("observation_t") or sample.get("observation") or {}
    return value if isinstance(value, dict) else {}


def state_vector(state: Any, *, max_values: int = 32) -> list[float]:
    values: list[float] = []

    def visit(value: Any) -> None:
        if len(values) >= max_values:
            return
        if isinstance(value, bool):
            values.append(1.0 if value else 0.0)
        elif isinstance(value, (int, float)) and math.isfinite(float(value)):
            values.append(float(value))
        elif isinstance(value, dict):
            for key in sorted(value):
                visit(value[key])
        elif isinstance(value, list):
            for item in value:
                visit(item)

    visit(state)
    return values


def state_values_dict(state: Any) -> dict[str, float]:
    if not isinstance(state, dict):
        return {}
    values = state.get("values")
    if not isinstance(values, dict):
        return {}
    result: dict[str, float] = {}
    for key, value in values.items():
        if isinstance(value, bool):
            result[str(key)] = 1.0 if value else 0.0
        elif isinstance(value, (int, float)) and math.isfinite(float(value)):
            result[str(key)] = float(value)
    return result


def state_values_vector(state: Any, keys: list[str] | None = None) -> list[float]:
    values = state_values_dict(state)
    ordered = keys or sorted(values)
    return [float(values.get(key, 0.0)) for key in ordered]


def text_features(sample: dict[str, Any], *, width: int = 16) -> list[float]:
    obs = observation_from_sample(sample)
    text = str(obs.get("ocr_text_sample") or obs.get("text") or obs.get("raw_text_or_event_payload") or "")
    digest = hashlib.sha256(text.encode("utf-8")).digest()
    base = [len(text) / 512.0, float(bool(obs.get("visual_ref"))), float(bool(obs.get("window_title")))]
    hashed = [(digest[index] / 255.0) - 0.5 for index in range(max(0, width - len(base)))]
    return (base + hashed)[:width]


def add_vectors(left: list[float], right: list[float]) -> list[float]:
    width = max(len(left), len(right))
    return [(left[index] if index < len(left) else 0.0) + (right[index] if index < len(right) else 0.0) for index in range(width)]


def state_like(template: dict[str, Any], values: list[float]) -> dict[str, Any]:
    result = dict(template)
    existing_values = state_values_dict(template)
    if existing_values:
        ordered_keys = sorted(existing_values)
        updated = dict(existing_values)
        for index, key in enumerate(ordered_keys):
            if index < len(values) and math.isfinite(float(values[index])):
                updated[key] = float(values[index])
        result["values"] = updated
        result["state_hash"] = stable_hash(updated)
    result["round2_vector"] = values
    result["round2_vector_hash"] = stable_hash(values)
    return result


def assert_sealed_input(sample: dict[str, Any]) -> None:
    offenders = [key for key in FORBIDDEN_INPUT_KEYS if key in sample]
    offenders.extend(key for key in sample if key.startswith("next_"))
    if offenders:
        raise ValueError(f"candidate input contains forbidden future keys: {sorted(set(offenders))}")


def make_manifest(
    candidate_id: str,
    *,
    candidate_kind: str,
    transition_model_family: str,
    status: str = "available",
    integrated: bool = False,
    external_project: str | None = None,
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    return {
        "schema_version": MANIFEST_SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "candidate_kind": candidate_kind,
        "transition_model_family": transition_model_family,
        "status": status,
        "integrated": bool(integrated),
        "external_project": external_project,
        "created_at": now_iso(),
        "extra": extra or {},
    }


def make_prediction(candidate_id: str, sample: dict[str, Any], predicted_state: dict[str, Any], *, diagnostics: dict[str, Any] | None = None) -> dict[str, Any]:
    assert_sealed_input(sample)
    return {
        "schema_version": OUTPUT_SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "transition_id": transition_id(sample),
        "predicted_state_t1": predicted_state,
        "sealed_input_hash": stable_hash(sample),
        "created_at": now_iso(),
        "diagnostics": diagnostics or {},
    }


def make_failure(candidate_id: str, reason: str, *, status: str, integrated: bool = False, details: dict[str, Any] | None = None) -> dict[str, Any]:
    return {
        "schema_version": "cozmio_round2_eventful_external_failure_v1",
        "candidate_id": candidate_id,
        "status": status,
        "integrated": bool(integrated),
        "reason": reason,
        "created_at": now_iso(),
        "details": details or {},
    }


class BaseCandidate:
    candidate_id = "base"
    candidate_kind = "base"
    transition_model_family = "base"
    integrated = False

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        self.config = config or {}
        self.artifact_dir = Path(str(self.config.get("artifact_dir") or "."))
        self.train_rows_seen = 0

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        self.train_rows_seen = sum(1 for _ in train)
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        raise NotImplementedError

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            integrated=self.integrated,
            extra={"train_rows_seen": self.train_rows_seen},
        )


class PersistenceCandidate(BaseCandidate):
    candidate_id = "persistence"
    candidate_kind = "baseline"
    transition_model_family = "copy_state_t"

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        return make_prediction(self.candidate_id, sample, state_from_sample(sample), diagnostics={"method": "copy_state_t"})


class MeanDeltaCandidate(BaseCandidate):
    candidate_id = "mean_delta"
    candidate_kind = "baseline"
    transition_model_family = "global_mean_delta"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.mean_delta: list[float] = []

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        rows = list(train)
        self.train_rows_seen = len(rows)
        deltas: list[list[float]] = []
        for row in rows:
            target = row.get("target_state") or row.get("state_t1")
            if not isinstance(target, dict):
                continue
            current = state_vector(state_from_sample(row))
            actual = state_vector(target)
            width = min(len(current), len(actual))
            if width:
                deltas.append([actual[index] - current[index] for index in range(width)])
        if deltas:
            width = max(len(row) for row in deltas)
            self.mean_delta = [statistics.fmean(row[index] for row in deltas if index < len(row)) for index in range(width)]
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_vector(state_from_sample(sample))
        predicted = state_like(state_from_sample(sample), add_vectors(current, self.mean_delta))
        return make_prediction(self.candidate_id, sample, predicted, diagnostics={"method": "global_mean_delta"})
