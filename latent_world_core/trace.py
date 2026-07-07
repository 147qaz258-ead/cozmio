from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import torch


@dataclass(frozen=True)
class DisturbanceVector:
    vector: Any
    projected_dim: int = 128
    source_ref: str | None = None
    random_vector_used: bool = False
    hash_only_vector_used: bool = False


@dataclass(frozen=True)
class ControlledProbeVector:
    vector: Any
    allowed_scope: str = "core_probe"
    source_ref: str | None = "controlled_probe"


@dataclass(frozen=True)
class InjectionResult:
    accepted: bool
    affected_cells: int
    energy_delta: float
    state_delta: float
    source_ref: str | None
    controlled_probe: bool
    real_disturbance: bool
    center_cell: int | None = None
    rejected_reason: str | None = None


@dataclass(frozen=True)
class FieldTransitionTrace:
    tick_before: int
    tick_after: int
    active_before: int
    active_after: int
    energy_before: float
    energy_after: float
    reports: dict[str, Any] = field(default_factory=dict)

    @property
    def activation_delta(self) -> int:
        return self.active_after - self.active_before

    @property
    def energy_delta(self) -> float:
        return self.energy_after - self.energy_before


def as_float_tensor(value: Any, *, dim: int, dtype: torch.dtype, device: str) -> torch.Tensor:
    tensor = torch.as_tensor(value, dtype=dtype, device=device).flatten()
    if tensor.numel() != dim:
        raise ValueError(f"disturbance vector must have dim={dim}")
    if not torch.isfinite(tensor).all():
        raise ValueError("disturbance vector must contain finite values")
    return tensor
