from __future__ import annotations

import importlib.util
import math
from typing import Any, Iterable

from .candidate import (
    BaseCandidate,
    add_vectors,
    feature_vector,
    make_prediction_record,
    manifest_payload,
    parameter_hash,
    state_from_sample,
    state_like,
    state_vector,
)


LATENT_WORLD_AVAILABLE = importlib.util.find_spec("latent_world_core") is not None


class CurrentFieldDynamicsCandidate(BaseCandidate):
    candidate_id = "current_field_dynamics"
    candidate_kind = "fixed_dynamics"
    transition_model_family = "cozmio_field_prototype_fixed_dynamics"
    learned_dynamics = False
    online_update_supported = False

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.train_records_seen = 0
        self.backend = "mechanical_field_adapter"

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del validation, config
        self.train_records_seen = sum(1 for _ in train)
        self._manifest = self.metadata()
        return self._manifest

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_from_sample(sample)
        current_vec = state_vector(current)
        if not current_vec:
            current_vec = [0.0] * 8
        features = feature_vector(sample, state_dim=min(64, max(1, len(current_vec))))
        delta = []
        for index, value in enumerate(current_vec):
            driver = features[index % len(features)] if features else 0.0
            drift = math.tanh(driver) * 0.01
            damping = -0.001 * value
            delta.append(drift + damping)
        predicted = state_like(current, add_vectors(current_vec, delta))
        return make_prediction_record(
            self.candidate_id,
            sample,
            predicted,
            diagnostics={
                "display_name": "Candidate A: Cozmio Field Prototype",
                "method": "fixed_current_field_dynamics_adapter",
                "learned_dynamics": False,
                "special_input": False,
            },
        )

    def metadata(self) -> dict[str, Any]:
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=False,
            online_update_supported=False,
            trainable_parameter_hash=parameter_hash({"fixed_adapter": self.transition_model_family}),
            extra={
                "display_name": "Candidate A: Cozmio Field Prototype",
                "adapter": "current_field_dynamics",
                "latent_world_core_available": LATENT_WORLD_AVAILABLE,
                "train_records_seen": self.train_records_seen,
                "role": "contestant_not_judge",
            },
        )


def create_candidate(config: dict[str, Any] | None = None) -> CurrentFieldDynamicsCandidate:
    return CurrentFieldDynamicsCandidate(config=config)
