from __future__ import annotations

from dataclasses import dataclass

import torch
import torch.nn.functional as F


@dataclass(frozen=True)
class ProjectionResult:
    z: torch.Tensor
    raw_dim: int
    projected_dim: int
    normalized: bool


class ProjectionHead:
    def __init__(
        self,
        *,
        target_dim: int = 128,
        device: str = "cpu",
        dtype: torch.dtype = torch.float32,
        eps: float = 1.0e-12,
    ) -> None:
        if target_dim <= 0:
            raise ValueError("target_dim must be positive")
        self.target_dim = int(target_dim)
        self.device = device
        self.dtype = dtype
        self.eps = eps

    def project(self, raw: torch.Tensor | list[float] | tuple[float, ...]) -> ProjectionResult:
        vector = torch.as_tensor(raw, dtype=self.dtype, device=self.device).flatten()
        raw_dim = int(vector.numel())
        if raw_dim <= 0:
            raise ValueError("raw vector cannot be empty")
        if not torch.isfinite(vector).all():
            raise ValueError("raw vector contains non-finite values")

        if raw_dim == self.target_dim:
            projected = vector.clone()
        else:
            projected = F.interpolate(
                vector.reshape(1, 1, raw_dim),
                size=self.target_dim,
                mode="linear",
                align_corners=False,
            ).reshape(self.target_dim)

        norm = torch.linalg.vector_norm(projected)
        if float(norm.item()) <= self.eps:
            raise ValueError("projected vector cannot be zero")
        projected = projected / norm
        return ProjectionResult(
            z=projected,
            raw_dim=raw_dim,
            projected_dim=self.target_dim,
            normalized=True,
        )
