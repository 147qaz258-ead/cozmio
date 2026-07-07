from __future__ import annotations

import math
from collections import defaultdict
from typing import Any, Iterable

from .candidate import (
    BaseCandidate,
    add_vectors,
    feature_vector,
    make_prediction_record,
    manifest_payload,
    mean_vector,
    observation_features,
    observation_from_sample,
    parameter_hash,
    state_from_sample,
    state_like,
    state_vector,
    sub_vectors,
    target_observation_from_sample,
    target_state_from_sample,
    transition_id,
)


def _key(sample: dict[str, Any], *, coarse: bool = False) -> tuple[Any, ...]:
    obs = observation_from_sample(sample)
    timestamps = sample.get("timestamps") if isinstance(sample.get("timestamps"), dict) else {}
    text = str(obs.get("text") or obs.get("ocr_text_sample") or obs.get("raw_text_or_event_payload") or "")
    gap = float(timestamps.get("timestamp_gap_ms") or 0.0) if isinstance(timestamps, dict) else 0.0
    process = str(obs.get("process_name") or obs.get("current_process_name") or "")
    visual = bool(obs.get("visual_ref") or obs.get("image_ref") or obs.get("frame_ref"))
    length_bucket = 0 if not text else 1 if len(text) <= 8 else 2 if len(text) <= 64 else 3
    gap_bucket = 0 if abs(gap) <= 1000 else 1 if abs(gap) <= 10000 else 2 if abs(gap) <= 60000 else 3
    if coarse:
        return (process, visual, length_bucket, gap_bucket)
    sketch = tuple(round(value, 3) for value in feature_vector(sample, state_dim=8))
    return (process, visual, length_bucket, gap_bucket, sketch)


class PersistenceCandidate(BaseCandidate):
    candidate_id = "persistence"
    candidate_kind = "baseline"
    transition_model_family = "copy_state_t"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.train_records_seen = 0

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del validation, config
        self.train_records_seen = sum(1 for _ in train)
        self._manifest = self.metadata()
        return self._manifest

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        return make_prediction_record(
            self.candidate_id,
            sample,
            state_from_sample(sample),
            diagnostics={"method": "copy_state_t", "copy_state_t": True},
        )

    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=False,
            online_update_supported=False,
            extra={"train_records_seen": self.train_records_seen, "display_name": "Persistence"},
        )


class MeanDeltaCandidate(BaseCandidate):
    candidate_id = "mean_delta"
    candidate_kind = "baseline"
    transition_model_family = "global_mean_delta"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.delta: list[float] = []
        self.obs_delta: dict[str, float] = {}
        self.train_records_seen = 0
        self.fitted_targets = 0

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del validation, config
        deltas: list[list[float]] = []
        obs_deltas: dict[str, list[float]] = defaultdict(list)
        self.train_records_seen = 0
        for sample in train:
            self.train_records_seen += 1
            target = target_state_from_sample(sample)
            if target is None:
                continue
            current_vec = state_vector(state_from_sample(sample))
            target_vec = state_vector(target)
            delta = sub_vectors(target_vec, current_vec)
            if delta:
                deltas.append(delta)
                self.fitted_targets += 1
            target_obs = target_observation_from_sample(sample)
            if target_obs is not None:
                current_features = observation_features(observation_from_sample(sample))
                target_features = observation_features(target_obs)
                for key, value in target_features.items():
                    obs_deltas[key].append(value - current_features.get(key, 0.0))
        self.delta = mean_vector(deltas)
        self.obs_delta = {key: sum(values) / len(values) for key, values in obs_deltas.items() if values}
        self._manifest = self.metadata()
        return self._manifest

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_from_sample(sample)
        current_vec = state_vector(current)
        pred_vec = add_vectors(current_vec, self.delta) if self.delta else current_vec
        current_obs = observation_features(observation_from_sample(sample))
        pred_obs = {key: current_obs.get(key, 0.0) + self.obs_delta.get(key, 0.0) for key in current_obs}
        return make_prediction_record(
            self.candidate_id,
            sample,
            state_like(current, pred_vec),
            predicted_observation_features_t1=pred_obs,
            diagnostics={"method": "global_mean_delta", "fitted_targets": self.fitted_targets},
        )

    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=False,
            online_update_supported=False,
            trainable_parameter_hash=parameter_hash({"delta": self.delta, "obs_delta": self.obs_delta}),
            extra={
                "display_name": "Mean delta",
                "train_records_seen": self.train_records_seen,
                "fitted_targets": self.fitted_targets,
                "not_rssm": True,
            },
        )


class MarkovWindowCandidate(BaseCandidate):
    candidate_id = "markov_window"
    candidate_kind = "baseline"
    transition_model_family = "mechanical_keyed_mean_delta"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.exact: dict[tuple[Any, ...], list[float]] = {}
        self.coarse: dict[tuple[Any, ...], list[float]] = {}
        self.fallback = MeanDeltaCandidate(config)

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        train_rows = list(train)
        exact_groups: dict[tuple[Any, ...], list[list[float]]] = defaultdict(list)
        coarse_groups: dict[tuple[Any, ...], list[list[float]]] = defaultdict(list)
        for sample in train_rows:
            target = target_state_from_sample(sample)
            if target is None:
                continue
            delta = sub_vectors(state_vector(target), state_vector(state_from_sample(sample)))
            if delta:
                exact_groups[_key(sample, coarse=False)].append(delta)
                coarse_groups[_key(sample, coarse=True)].append(delta)
        self.exact = {key: mean_vector(values) for key, values in exact_groups.items()}
        self.coarse = {key: mean_vector(values) for key, values in coarse_groups.items()}
        self.fallback.fit_offline(train_rows, validation, config)
        self._manifest = self.metadata()
        return self._manifest

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_from_sample(sample)
        delta = self.exact.get(_key(sample, coarse=False))
        level = "exact"
        if delta is None:
            delta = self.coarse.get(_key(sample, coarse=True))
            level = "coarse"
        if delta is None:
            record = self.fallback.predict_before_update(sample)
            record["candidate_id"] = self.candidate_id
            record["diagnostics"]["key_level"] = "global_fallback"
            return record
        pred = state_like(current, add_vectors(state_vector(current), delta))
        return make_prediction_record(self.candidate_id, sample, pred, diagnostics={"key_level": level})

    def metadata(self) -> dict[str, Any]:
        hashed_keys = {
            "exact": {repr(key): value for key, value in self.exact.items()},
            "coarse": {repr(key): value for key, value in self.coarse.items()},
        }
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=False,
            online_update_supported=False,
            trainable_parameter_hash=parameter_hash(hashed_keys),
            extra={"display_name": "Markov/window", "exact_key_count": len(self.exact), "coarse_key_count": len(self.coarse)},
        )


class NearestNeighborCandidate(BaseCandidate):
    candidate_id = "nearest_neighbor"
    candidate_kind = "baseline"
    transition_model_family = "feature_nearest_neighbor"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.items: list[tuple[list[float], Any, dict[str, float], str]] = []

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del validation, config
        self.items = []
        for sample in train:
            target = target_state_from_sample(sample)
            if target is None:
                continue
            target_obs = target_observation_from_sample(sample)
            self.items.append((
                feature_vector(sample),
                target,
                observation_features(target_obs or observation_from_sample(sample)),
                transition_id(sample),
            ))
        self._manifest = self.metadata()
        return self._manifest

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        if not self.items:
            return make_prediction_record(self.candidate_id, sample, state_from_sample(sample), diagnostics={"fallback": "persistence"})
        query = feature_vector(sample)
        best = min(self.items, key=lambda item: _distance(query, item[0]))
        return make_prediction_record(
            self.candidate_id,
            sample,
            best[1],
            predicted_observation_features_t1=best[2],
            diagnostics={"neighbor_transition_id": best[3], "distance": round(_distance(query, best[0]), 6)},
        )

    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=False,
            online_update_supported=False,
            trainable_parameter_hash=parameter_hash([item[3] for item in self.items]),
            extra={"display_name": "Nearest neighbor", "stored_neighbors": len(self.items)},
        )


def _distance(a: list[float], b: list[float]) -> float:
    length = min(len(a), len(b))
    if length <= 0:
        return float("inf")
    return math.sqrt(sum((a[index] - b[index]) ** 2 for index in range(length)))


BASELINE_CLASSES = {
    "persistence": PersistenceCandidate,
    "markov_window": MarkovWindowCandidate,
    "nearest_neighbor": NearestNeighborCandidate,
    "mean_delta": MeanDeltaCandidate,
}
