from __future__ import annotations

from dataclasses import dataclass
from typing import Any

import torch

from .fusion import FusionStrategy
from .model_assets import ModelAssetRegistry, RawEncoderVector, load_model_assets
from .projection import ProjectionHead
from .signals import ActivitySignal
from .trace import DisturbanceVector as WorldDisturbanceVector


@dataclass(frozen=True)
class DisturbanceVector:
    z: torch.Tensor
    strength: float
    source_ref: str
    encoder_name: str
    raw_dim: int
    projected_dim: int
    source: dict[str, Any]
    provenance: dict[str, Any]
    modality_mix: dict[str, float]
    confidence: float
    random_generated: bool = False
    hash_only: bool = False

    def __post_init__(self) -> None:
        z = torch.as_tensor(self.z, dtype=torch.float32).flatten()
        object.__setattr__(self, "z", z)
        object.__setattr__(self, "projected_dim", int(z.numel()))
        if self.projected_dim != 128:
            raise ValueError("DisturbanceVector projected_dim must be 128")
        if float(torch.linalg.vector_norm(z).item()) <= 0.0:
            raise ValueError("DisturbanceVector z cannot be zero")
        if self.random_generated:
            raise ValueError("DisturbanceVector cannot be random-generated")
        if self.hash_only:
            raise ValueError("DisturbanceVector cannot be hash-only")

    def to_report(self) -> dict[str, Any]:
        return {
            "source_ref": self.source_ref,
            "encoder_name": self.encoder_name,
            "raw_dim": self.raw_dim,
            "projected_dim": self.projected_dim,
            "modality_mix": self.modality_mix,
            "confidence": self.confidence,
            "random_generated": self.random_generated,
            "hash_only": self.hash_only,
            "source": self.source,
            "provenance": self.provenance,
        }


class EncoderProvider:
    def __init__(
        self,
        registry: ModelAssetRegistry | None = None,
        *,
        projection: ProjectionHead | None = None,
    ) -> None:
        self.registry = registry or load_model_assets()
        self.projection = projection or ProjectionHead(target_dim=128)

    def encode_text(self, signal: ActivitySignal) -> RawEncoderVector:
        return self.registry.encode_text(signal.text_surface(), source_ref=signal.source_ref)

    def encode_image(self, signal: ActivitySignal) -> RawEncoderVector | None:
        if not signal.image_ref:
            return None
        return None

    def encode_event(self, signal: ActivitySignal) -> RawEncoderVector:
        return self.registry.encode_event(
            signal.event_type,
            signal.app_name,
            signal.window_title,
            source_ref=signal.source_ref,
        )

    def encode_time(self, signal: ActivitySignal) -> RawEncoderVector:
        return self.registry.encode_time(signal.time_gap_ms, source_ref=signal.source_ref)

    def encode_signal(self, signal: ActivitySignal) -> list[RawEncoderVector]:
        vectors = [self.encode_text(signal), self.encode_event(signal), self.encode_time(signal)]
        image_vector = self.encode_image(signal)
        if image_vector is not None:
            vectors.append(image_vector)
        return vectors


def encode_activity_signal(
    signal: ActivitySignal,
    provider: EncoderProvider | None = None,
    fusion: FusionStrategy | None = None,
) -> DisturbanceVector:
    provider = provider or EncoderProvider()
    fusion = fusion or FusionStrategy(provider.projection)
    raw_vectors = provider.encode_signal(signal)
    fused = fusion.fuse(raw_vectors)
    raw_dim = max(fused.raw_dims.values())
    encoder_name = "+".join(fused.encoder_names[key] for key in sorted(fused.encoder_names))
    provenance = signal.provenance()
    provenance["encoders"] = fused.encoder_names
    provenance["raw_dims"] = fused.raw_dims
    provenance["visual_encoder_used"] = "image" in fused.modality_mix
    return DisturbanceVector(
        z=fused.z,
        strength=1.0,
        source_ref=signal.source_ref,
        encoder_name=encoder_name,
        raw_dim=raw_dim,
        projected_dim=128,
        source=signal.source(),
        provenance=provenance,
        modality_mix=fused.modality_mix,
        confidence=fused.confidence,
        random_generated=False,
        hash_only=False,
    )


def inject_disturbance(world: Any, disturbance: DisturbanceVector) -> Any:
    if not isinstance(disturbance, DisturbanceVector):
        raise TypeError("world injection requires DisturbanceVector")
    if disturbance.projected_dim != 128:
        raise ValueError("DisturbanceVector must be projected to 128 before injection")
    if disturbance.random_generated or disturbance.hash_only:
        raise ValueError("invalid disturbance provenance flags")
    world_disturbance = WorldDisturbanceVector(
        vector=disturbance.z,
        projected_dim=disturbance.projected_dim,
        source_ref=disturbance.source_ref,
        random_vector_used=disturbance.random_generated,
        hash_only_vector_used=disturbance.hash_only,
    )
    return world.inject(world_disturbance, strength=disturbance.strength)
