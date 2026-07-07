from __future__ import annotations

import importlib.util
import statistics
from typing import Any, Iterable

from .baselines import BaseCandidate, add_vectors, make_failure, make_manifest, make_prediction, state_from_sample, state_like, state_vector, text_features


class LearnedGRUCandidate(BaseCandidate):
    candidate_id = "learned_gru_candidate"
    candidate_kind = "learned_offline"
    transition_model_family = "small_gru_delta_skeleton"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.torch_available = importlib.util.find_spec("torch") is not None
        self.mean_delta: list[float] = []
        self.status = "available" if self.torch_available else "failed_dependency"

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        rows = list(train)
        self.train_rows_seen = len(rows)
        if not self.torch_available:
            return self.metadata()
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
            width = max(len(delta) for delta in deltas)
            self.mean_delta = [statistics.fmean(delta[index] for delta in deltas if index < len(delta)) for index in range(width)]
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        if not self.torch_available:
            raise RuntimeError("torch is not importable; learned_gru_candidate writes a failure artifact instead")
        current = state_vector(state_from_sample(sample))
        feature_adjust = [value * 0.001 for value in text_features(sample, width=max(1, len(current) or 8))]
        predicted = state_like(state_from_sample(sample), add_vectors(add_vectors(current, self.mean_delta), feature_adjust))
        return make_prediction(self.candidate_id, sample, predicted, diagnostics={"method": "gru_skeleton_mean_delta", "torch_imported": True})

    def failure(self) -> dict[str, Any] | None:
        if self.torch_available:
            return None
        return make_failure(self.candidate_id, "torch is not importable", status="failed_dependency", integrated=False)

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            status=self.status,
            integrated=False,
            extra={"torch_available": self.torch_available, "train_rows_seen": self.train_rows_seen},
        )
