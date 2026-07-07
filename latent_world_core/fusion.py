from __future__ import annotations

from dataclasses import dataclass
from typing import Iterable

import torch

from .model_assets import RawEncoderVector
from .projection import ProjectionHead


@dataclass(frozen=True)
class FusionResult:
    z: torch.Tensor
    modality_mix: dict[str, float]
    confidence: float
    raw_dims: dict[str, int]
    encoder_names: dict[str, str]


class FusionStrategy:
    def __init__(self, projection: ProjectionHead | None = None) -> None:
        self.projection = projection or ProjectionHead(target_dim=128)

    def fuse(self, raw_vectors: Iterable[RawEncoderVector]) -> FusionResult:
        vectors = list(raw_vectors)
        if not vectors:
            raise ValueError("at least one raw encoder vector is required")
        if any(vector.random_generated for vector in vectors):
            raise ValueError("random-generated vectors cannot be fused")
        if any(vector.hash_only for vector in vectors):
            raise ValueError("hash-only vectors cannot be fused")

        weighted: list[tuple[RawEncoderVector, torch.Tensor, float]] = []
        total_weight = 0.0
        for vector in vectors:
            projected = self.projection.project(vector.values).z
            weight = _base_weight(vector.modality) * max(min(vector.confidence, 1.0), 0.0)
            if weight <= 0.0:
                continue
            weighted.append((vector, projected, weight))
            total_weight += weight
        if total_weight <= 0.0:
            raise ValueError("fusion weights cannot be zero")

        z = torch.zeros(self.projection.target_dim, dtype=torch.float32)
        modality_mix: dict[str, float] = {}
        raw_dims: dict[str, int] = {}
        encoder_names: dict[str, str] = {}
        confidence = 0.0
        for vector, projected, weight in weighted:
            normalized_weight = weight / total_weight
            z = z + projected.to(dtype=torch.float32) * normalized_weight
            modality_mix[vector.modality] = modality_mix.get(vector.modality, 0.0) + normalized_weight
            raw_dims[vector.modality] = vector.raw_dim
            encoder_names[vector.modality] = vector.encoder_name
            confidence += normalized_weight * max(min(vector.confidence, 1.0), 0.0)

        norm = torch.linalg.vector_norm(z)
        if float(norm.item()) <= 0.0:
            raise ValueError("fused vector cannot be zero")
        return FusionResult(
            z=z / norm,
            modality_mix={key: float(value) for key, value in sorted(modality_mix.items())},
            confidence=float(confidence),
            raw_dims=raw_dims,
            encoder_names=encoder_names,
        )


def _base_weight(modality: str) -> float:
    return {
        "text": 1.0,
        "event": 0.72,
        "time": 0.45,
        "image": 0.9,
    }.get(modality, 0.5)
