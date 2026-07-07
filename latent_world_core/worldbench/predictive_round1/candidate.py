from __future__ import annotations
import argparse
import hashlib
import json
import math
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable, Protocol, runtime_checkable
INPUT_SCHEMA_VERSION = "cozmio_predictive_round1_candidate_input_v2"
OUTPUT_SCHEMA_VERSION = "cozmio_predictive_round1_candidate_prediction_v2"
MANIFEST_SCHEMA_VERSION = "cozmio_predictive_round1_candidate_manifest_v2"
CHANNELS: tuple[str, ...] = (
    "energy",
    "activation",
    "prediction_error",
    "stability",
    "context_persistence",
    "drift",
)
def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()
def canonical_json(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
def stable_hash(value: Any) -> str:
    return "sha256:" + hashlib.sha256(canonical_json(value).encode("utf-8")).hexdigest()
def short_hash(value: Any) -> str:
    return stable_hash(value).split(":", 1)[1][:16]
def write_json(path: Path, data: dict[str, Any]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    return path
def write_jsonl(path: Path, records: Iterable[dict[str, Any]]) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            handle.write(canonical_json(record))
            handle.write("\n")
    return path
def transition_id(sample: dict[str, Any]) -> str:
    return str(sample.get("transition_id") or sample.get("id") or sample.get("row_id") or "")
def _unwrap_state(value: Any) -> Any:
    if isinstance(value, dict):
        for key in ("state", "state_t", "state_pred", "predicted_state_t1", "target_state", "actual_state_t1"):
            nested = value.get(key)
            if isinstance(nested, (dict, list)):
                return nested
    return value
def state_from_sample(sample: dict[str, Any], *keys: str) -> Any:
    for key in keys or ("state_t", "current_state", "state"):
        value = sample.get(key)
        if isinstance(value, (dict, list)):
            return _unwrap_state(value)
    return {}
def target_state_from_sample(sample: dict[str, Any]) -> Any | None:
    for key in ("actual_state_t1", "state_t1", "target_state", "next_state"):
        value = sample.get(key)
        if isinstance(value, (dict, list)):
            return _unwrap_state(value)
    return None
def observation_from_sample(sample: dict[str, Any], key: str = "observation_t") -> dict[str, Any]:
    value = sample.get(key)
    return value if isinstance(value, dict) else {}
def target_observation_from_sample(sample: dict[str, Any]) -> dict[str, Any] | None:
    for key in ("actual_observation_t1", "target_observation_t1", "observation_t1", "next_observation"):
        value = sample.get(key)
        if isinstance(value, dict):
            return value
    return None
def _finite(value: Any) -> float | None:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return None
    return number if math.isfinite(number) else None
def _numeric_items(value: Any, prefix: str = "") -> list[tuple[str, float]]:
    if isinstance(value, dict):
        items: list[tuple[str, float]] = []
        for key in sorted(value):
            items.extend(_numeric_items(value[key], f"{prefix}.{key}" if prefix else str(key)))
        return items
    if isinstance(value, list):
        items = []
        for index, child in enumerate(value):
            items.extend(_numeric_items(child, f"{prefix}[{index}]"))
        return items
    number = _finite(value)
    return [(prefix, number)] if number is not None else []
def state_vector(state: Any, *, max_values: int | None = None) -> list[float]:
    state = _unwrap_state(state)
    if isinstance(state, dict):
        values: list[float] = []
        channel_map = state.get("channel_values") if isinstance(state.get("channel_values"), dict) else state
        for channel in CHANNELS:
            raw = channel_map.get(channel) if isinstance(channel_map, dict) else None
            if isinstance(raw, list):
                for item in raw:
                    number = _finite(item)
                    if number is not None:
                        values.append(number)
                    if max_values is not None and len(values) >= max_values:
                        return values
        if values:
            return values[:max_values] if max_values is not None else values
    items = _numeric_items(state)
    values = [value for _, value in items]
    return values[:max_values] if max_values is not None else values
def _replace_numeric_prefix(value: Any, replacements: list[float], cursor: list[int]) -> Any:
    if cursor[0] >= len(replacements):
        return value
    if isinstance(value, dict):
        result: dict[str, Any] = {}
        for key in value:
            result[key] = _replace_numeric_prefix(value[key], replacements, cursor)
        return result
    if isinstance(value, list):
        return [_replace_numeric_prefix(child, replacements, cursor) for child in value]
    if _finite(value) is None:
        return value
    replacement = round(float(replacements[cursor[0]]), 6)
    cursor[0] += 1
    return replacement
def state_like(template: Any, values: list[float]) -> Any:
    if isinstance(template, (dict, list)):
        return _replace_numeric_prefix(template, values, [0])
    return {"state_vector": [round(float(value), 6) for value in values]}
def add_vectors(a: list[float], b: list[float]) -> list[float]:
    length = min(len(a), len(b))
    return [a[index] + b[index] for index in range(length)]
def sub_vectors(a: list[float], b: list[float]) -> list[float]:
    length = min(len(a), len(b))
    return [a[index] - b[index] for index in range(length)]
def mean_vector(vectors: list[list[float]]) -> list[float]:
    vectors = [vector for vector in vectors if vector]
    if not vectors:
        return []
    length = min(len(vector) for vector in vectors)
    sums = [0.0] * length
    for vector in vectors:
        for index in range(length):
            sums[index] += vector[index]
    return [value / len(vectors) for value in sums]
def observation_features(observation: dict[str, Any]) -> dict[str, float]:
    text = ""
    for key in ("ocr_text_sample", "raw_text_or_event_payload", "text", "text_preview"):
        if observation.get(key) is not None:
            text = str(observation.get(key))
            break
    visual = observation.get("visual_ref") or observation.get("image_ref") or observation.get("frame_ref")
    process = str(observation.get("process_name") or observation.get("current_process_name") or "")
    title_hash = str(observation.get("window_title_hash") or observation.get("current_window_title_hash") or "")
    return {
        "text_len": float(len(text)),
        "line_count": float(observation.get("line_count") or observation.get("ocr_line_count") or 0),
        "visual_ref_present": 1.0 if visual else 0.0,
        "process_hash": int(short_hash(process or "none")[:8], 16) / 0xFFFFFFFF,
        "title_hash": int(short_hash(title_hash or text[:64])[:8], 16) / 0xFFFFFFFF,
    }
def feature_vector(sample: dict[str, Any], *, state_dim: int = 64) -> list[float]:
    state = state_vector(state_from_sample(sample), max_values=state_dim)
    if len(state) < state_dim:
        state = state + [0.0] * (state_dim - len(state))
    obs = observation_features(observation_from_sample(sample))
    timestamps = sample.get("timestamps") if isinstance(sample.get("timestamps"), dict) else {}
    gap = _finite(timestamps.get("timestamp_gap_ms") if isinstance(timestamps, dict) else None) or 0.0
    return state[:state_dim] + [
        obs["text_len"] / 1000.0,
        obs["line_count"] / 100.0,
        obs["visual_ref_present"],
        obs["process_hash"],
        obs["title_hash"],
        min(abs(gap) / 60000.0, 10.0),
    ]
def make_prediction_record(
    candidate_id: str,
    sample: dict[str, Any],
    predicted_state_t1: Any,
    *,
    predicted_observation_features_t1: dict[str, Any] | None = None,
    diagnostics: dict[str, Any] | None = None,
) -> dict[str, Any]:
    observation_prediction = predicted_observation_features_t1 or observation_features(observation_from_sample(sample))
    record = {
        "schema_version": OUTPUT_SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "transition_id": transition_id(sample),
        "predicted_state_t1": predicted_state_t1,
        "state_pred": predicted_state_t1,
        "predicted_observation_features_t1": observation_prediction,
        "prediction_hash": stable_hash({"state": predicted_state_t1, "observation": observation_prediction}),
        "diagnostics": diagnostics or {},
        "created_at": now_iso(),
    }
    return record
def make_failure_record(candidate_id: str, stage: str, error: BaseException | str, metadata: dict[str, Any] | None = None) -> dict[str, Any]:
    message = str(error)
    error_type = type(error).__name__ if isinstance(error, BaseException) else "Unavailable"
    return {
        "candidate_id": candidate_id,
        "status": "failed",
        "stage": stage,
        "error_type": error_type,
        "error_message": message,
        "metadata": metadata or {},
        "created_at": now_iso(),
    }
def parameter_hash(value: Any) -> str:
    return stable_hash(value)
def manifest_payload(
    *,
    candidate_id: str,
    candidate_kind: str,
    transition_model_family: str,
    learned_dynamics: bool,
    online_update_supported: bool,
    parameter_count: int = 0,
    trainable_parameter_hash: str = "sha256:0",
    checkpoint_ref: str = "",
    learning_curve_ref: str = "",
    optimizer_config: dict[str, Any] | None = None,
    train_split_id: str = "",
    validation_split_id: str = "",
    final_test_once: bool = True,
    status: str = "available",
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    payload = {
        "schema_version": MANIFEST_SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "candidate_kind": candidate_kind,
        "transition_model_family": transition_model_family,
        "learned_dynamics": bool(learned_dynamics),
        "online_update_supported": bool(online_update_supported),
        "parameter_count": int(parameter_count),
        "trainable_parameter_hash": trainable_parameter_hash,
        "checkpoint_ref": checkpoint_ref,
        "learning_curve_ref": learning_curve_ref,
        "optimizer_config": optimizer_config or {},
        "optimizer_config_hash": stable_hash(optimizer_config or {}),
        "train_split_id": train_split_id,
        "validation_split_id": validation_split_id,
        "final_test_once": bool(final_test_once),
        "input_schema_version": INPUT_SCHEMA_VERSION,
        "output_schema_version": OUTPUT_SCHEMA_VERSION,
        "status": status,
        "created_at": now_iso(),
    }
    if extra:
        payload.update(extra)
    return payload
@runtime_checkable
class CandidateV2(Protocol):
    candidate_id: str
    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        ...
    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        ...
    def observe_after_prediction(self, transition_id: str, observed_target: dict[str, Any]) -> dict[str, Any]:
        ...
    def update_online(self, observed_transition: dict[str, Any]) -> dict[str, Any]:
        ...
    def export_checkpoint(self) -> dict[str, Any]:
        ...
    def load_checkpoint(self, ref: str) -> dict[str, Any]:
        ...
    def recurrent_state_hash(self) -> str:
        ...
    def learning_curve(self) -> list[dict[str, Any]]:
        ...
    def metadata(self) -> dict[str, Any]:
        ...
class BaseCandidate:
    candidate_id = "base"
    candidate_kind = "baseline"
    transition_model_family = "none"
    learned_dynamics = False
    online_update_supported = False
    def __init__(self, config: dict[str, Any] | None = None) -> None:
        self.config = dict(config or {})
        self.artifact_dir = Path(str(self.config.get("artifact_dir") or self.config.get("out_dir") or "."))
        self._learning_curve: list[dict[str, Any]] = []
        self._manifest: dict[str, Any] | None = None
    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del train, validation, config
        self._manifest = self.metadata()
        return self._manifest
    def fit(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        return self.fit_offline(train, validation, config)
    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        raise NotImplementedError
    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        return self.predict_before_update(sample_input)
    def observe_after_prediction(self, transition_id: str, observed_target: dict[str, Any]) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "transition_id": transition_id, "observed": True, "updated": False}
    def update_online(self, observed_transition: dict[str, Any]) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "transition_id": transition_id(observed_transition), "updated": False}
    def rollout_k(self, initial_state: dict[str, Any], disturbances: Iterable[dict[str, Any]], observations: Iterable[dict[str, Any]], k: int) -> list[dict[str, Any]]:
        state = initial_state
        rows = []
        for index in range(max(0, int(k))):
            sample = {"transition_id": f"rollout:{index}", "state_t": state}
            row = self.predict_before_update(sample)
            rows.append(row)
            state = row["predicted_state_t1"]
        return rows
    def export_checkpoint(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "checkpoint_ref": "", "checkpoint_hash": self.recurrent_state_hash()}
    def load_checkpoint(self, ref: str) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "checkpoint_ref": ref, "loaded": False}
    def recurrent_state_hash(self) -> str:
        return stable_hash({"candidate_id": self.candidate_id, "curve": self._learning_curve})
    def learning_curve(self) -> list[dict[str, Any]]:
        return list(self._learning_curve)
    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=self.learned_dynamics,
            online_update_supported=self.online_update_supported,
        )
class UnavailableCandidate(BaseCandidate):
    candidate_kind = "unavailable"
    def __init__(self, candidate_id: str, reason: str, metadata: dict[str, Any] | None = None) -> None:
        super().__init__({})
        self.candidate_id = candidate_id
        self.reason = reason
        self.failure_metadata = metadata or {}
    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del train, validation, config
        self._manifest = manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind="unavailable",
            transition_model_family="unavailable",
            learned_dynamics=False,
            online_update_supported=False,
            status="failed",
            extra={"failure": self.reason, "dependency_metadata": self.failure_metadata},
        )
        return self._manifest
    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        raise RuntimeError(self.reason)
    def metadata(self) -> dict[str, Any]:
        return self.fit_offline([])
def _self_test_rows() -> list[dict[str, Any]]:
    return [
        {
            "transition_id": "t0",
            "state_t": {"state_vector": [0.0, 1.0, 2.0]},
            "actual_state_t1": {"state_vector": [1.0, 2.0, 3.0]},
            "observation_t": {"text": "alpha", "line_count": 1, "visual_ref": "a.jpg"},
            "timestamps": {"timestamp_gap_ms": 1000},
        },
        {
            "transition_id": "t1",
            "state_t": {"state_vector": [1.0, 2.0, 3.0]},
            "actual_state_t1": {"state_vector": [2.0, 3.0, 4.0]},
            "observation_t": {"text": "beta", "line_count": 2},
            "timestamps": {"timestamp_gap_ms": 2000},
        },
    ]
def run_self_test() -> dict[str, Any]:
    rows = _self_test_rows()
    base = BaseCandidate()
    manifest = base.metadata()
    required = {
        "candidate_id",
        "candidate_kind",
        "transition_model_family",
        "learned_dynamics",
        "online_update_supported",
        "parameter_count",
        "trainable_parameter_hash",
        "checkpoint_ref",
        "learning_curve_ref",
        "optimizer_config",
        "train_split_id",
        "validation_split_id",
        "final_test_once",
        "input_schema_version",
        "output_schema_version",
    }
    missing = sorted(required - set(manifest))
    prediction = make_prediction_record("self_test", rows[0], rows[0]["state_t"])
    ok = not missing and prediction["schema_version"] == OUTPUT_SCHEMA_VERSION and len(feature_vector(rows[0])) > 8
    return {"ok": ok, "missing_manifest_fields": missing, "prediction_hash": prediction["prediction_hash"]}
def main() -> None:
    parser = argparse.ArgumentParser(description="Predictive Round 1 candidate protocol v2")
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if not args.self_test:
        raise SystemExit("provide --self-test")
    result = run_self_test()
    print(json.dumps(result, indent=2, sort_keys=True))
    if not result["ok"]:
        raise SystemExit(1)
if __name__ == "__main__":
    main()
