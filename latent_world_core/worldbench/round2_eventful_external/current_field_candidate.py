from __future__ import annotations

import math
from typing import Any, Iterable

from .baselines import BaseCandidate, add_vectors, make_manifest, make_prediction, state_from_sample, state_like, state_vector, text_features


class CurrentFieldCandidate(BaseCandidate):
    candidate_id = "current_field_candidate"
    candidate_kind = "fixed_dynamics"
    transition_model_family = "cozmio_current_field_round2_adapter"

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        self.train_rows_seen = sum(1 for _ in train)
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_vector(state_from_sample(sample))
        if not current:
            current = [0.0] * 8
        features = text_features(sample, width=max(8, min(32, len(current))))
        delta = [math.tanh(features[index % len(features)]) * 0.01 - value * 0.001 for index, value in enumerate(current)]
        return make_prediction(
            self.candidate_id,
            sample,
            state_like(state_from_sample(sample), add_vectors(current, delta)),
            diagnostics={"method": "fixed_current_field_round2", "learned_dynamics": False},
        )

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            integrated=False,
            extra={"train_rows_seen": self.train_rows_seen, "role": "contestant_not_judge"},
        )
