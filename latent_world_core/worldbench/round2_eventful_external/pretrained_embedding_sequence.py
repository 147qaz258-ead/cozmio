from __future__ import annotations

import importlib.util
from typing import Any, Iterable

from .baselines import BaseCandidate, make_failure, make_manifest, make_prediction, stable_hash, state_from_sample, state_like, state_vector, text_features


class PretrainedEmbeddingSequenceCandidate(BaseCandidate):
    candidate_id = "pretrained_embedding_sequence"
    candidate_kind = "external_embedding_sequence"
    transition_model_family = "pretrained_text_embedding_sequence_probe"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.sentence_transformers_available = importlib.util.find_spec("sentence_transformers") is not None
        self.transformers_available = importlib.util.find_spec("transformers") is not None
        self.model_load_enabled = bool(self.config.get("enable_model_load"))
        self.status = "available" if self.model_load_enabled and (self.sentence_transformers_available or self.transformers_available) else "skipped_by_config"

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        self.train_rows_seen = sum(1 for _ in train)
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        if self.status != "available":
            raise RuntimeError("pretrained model loading is disabled; fallback metadata is not external success")
        current = state_vector(state_from_sample(sample))
        features = text_features(sample, width=max(1, len(current) or 8))
        predicted = [(current[index] if index < len(current) else 0.0) + features[index % len(features)] * 0.002 for index in range(max(len(current), len(features)))]
        return make_prediction(
            self.candidate_id,
            sample,
            state_like(state_from_sample(sample), predicted),
            diagnostics={"method": "pretrained_embedding_sequence_skeleton", "embedding_hash": stable_hash(features), "model_load_enabled": True},
        )

    def failure(self) -> dict[str, Any] | None:
        if self.status == "available":
            return None
        return make_failure(
            self.candidate_id,
            "pretrained embedding candidate did not load an external model; deterministic fallback is reported only as metadata",
            status=self.status,
            integrated=False,
            details={
                "sentence_transformers_available": self.sentence_transformers_available,
                "transformers_available": self.transformers_available,
                "model_load_enabled": self.model_load_enabled,
            },
        )

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            status=self.status,
            integrated=False,
            external_project="sentence_transformers_or_transformers",
            extra={
                "sentence_transformers_available": self.sentence_transformers_available,
                "transformers_available": self.transformers_available,
                "model_load_enabled": self.model_load_enabled,
                "fallback_is_external_success": False,
                "train_rows_seen": self.train_rows_seen,
            },
        )
