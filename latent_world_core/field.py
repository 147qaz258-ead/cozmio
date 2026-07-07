from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any

import torch

from .config import WorldConfig
from .dynamics import disturbance_center, local_indices, normalize_vector
from .tick import TickMetrics, run_tick
from .trace import ControlledProbeVector, DisturbanceVector, InjectionResult, as_float_tensor


@dataclass
class FieldState:
    config: WorldConfig
    X: torch.Tensor
    A: torch.Tensor
    E: torch.Tensor
    P: torch.Tensor
    S: torch.Tensor
    edge_index: torch.Tensor
    edge_weight: torch.Tensor
    t: int = 0
    last_center_cell: int | None = None
    C: torch.Tensor | None = None
    Dg: torch.Tensor | None = None
    edge_plasticity: torch.Tensor | None = None
    edge_age: torch.Tensor | None = None
    U: torch.Tensor | None = None
    edge_sigma: torch.Tensor | None = None
    edge_mu: torch.Tensor | None = None
    history: list[TickMetrics] = field(default_factory=list)
    cell_evidence_map: Any = None

    def __post_init__(self) -> None:
        if self.C is None:
            object.__setattr__(self, "C", torch.zeros_like(self.A))
        if self.Dg is None:
            object.__setattr__(self, "Dg", torch.zeros_like(self.A))
        if self.edge_plasticity is None:
            object.__setattr__(self, "edge_plasticity", torch.zeros_like(self.edge_weight))
        if self.edge_age is None:
            object.__setattr__(self, "edge_age", torch.zeros_like(self.edge_weight, dtype=torch.long))
        if self.U is None:
            object.__setattr__(self, "U", torch.ones_like(self.edge_weight) * self.config.mesu_prior_variance)
        if self.edge_sigma is None:
            object.__setattr__(self, "edge_sigma", torch.ones_like(self.edge_weight) * self.config.mesu_prior_variance)
        if self.edge_mu is None:
            object.__setattr__(self, "edge_mu", self.edge_weight.clone())
        if self.cell_evidence_map is None:
            from .evidence import CellEvidenceMap
            object.__setattr__(self, "cell_evidence_map", CellEvidenceMap())

    @classmethod
    def initialize(cls, config: WorldConfig | None = None) -> "FieldState":
        config = config or WorldConfig()
        generator = torch.Generator(device=config.device)
        generator.manual_seed(config.seed)

        X = torch.zeros((config.cells, config.dim), dtype=config.dtype, device=config.device)
        A = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        E = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        P = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        S = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        C = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        Dg = torch.zeros(config.cells, dtype=config.dtype, device=config.device)

        offsets = torch.arange(1, config.edges_per_cell + 1, device=config.device)
        cells = torch.arange(config.cells, device=config.device).unsqueeze(1)
        edge_index = torch.remainder(cells + offsets.unsqueeze(0), config.cells).long()
        edge_weight = 0.25 + 0.75 * torch.rand(
            (config.cells, config.edges_per_cell),
            generator=generator,
            dtype=config.dtype,
            device=config.device,
        )
        row_sum = edge_weight.sum(dim=1, keepdim=True).clamp_min(1.0e-6)
        edge_weight = edge_weight / row_sum * config.edge_normalization_target
        edge_plasticity = torch.zeros_like(edge_weight)
        edge_age = torch.zeros_like(edge_index)
        U = torch.ones_like(edge_weight) * config.mesu_prior_variance
        edge_sigma = torch.ones_like(edge_weight) * config.mesu_prior_variance
        edge_mu = edge_weight.clone()
        return cls(
            config=config,
            X=X,
            A=A,
            E=E,
            P=P,
            S=S,
            edge_index=edge_index,
            edge_weight=edge_weight,
            C=C,
            Dg=Dg,
            edge_plasticity=edge_plasticity,
            edge_age=edge_age,
            U=U,
            edge_sigma=edge_sigma,
            edge_mu=edge_mu,
        )


class LatentWorld:
    def __init__(self, config: WorldConfig | None = None) -> None:
        self.config = config or WorldConfig()
        self.field = FieldState.initialize(self.config)
        self.last_injected_indices = torch.empty(0, dtype=torch.long, device=self.config.device)

    @property
    def t(self) -> int:
        return self.field.t

    def tick(self) -> TickMetrics:
        return run_tick(self.field, self.config)

    def inject(self, disturbance: DisturbanceVector | ControlledProbeVector, strength: float = 1.0) -> InjectionResult:
        if strength < 0.0:
            raise ValueError("strength must be non-negative")
        controlled_probe = isinstance(disturbance, ControlledProbeVector)
        real_disturbance = isinstance(disturbance, DisturbanceVector)
        if not controlled_probe and not real_disturbance:
            raise TypeError("world.inject accepts DisturbanceVector or ControlledProbeVector")
        if controlled_probe and disturbance.allowed_scope != "core_probe":
            raise ValueError("ControlledProbeVector allowed_scope must be core_probe")
        if real_disturbance:
            if disturbance.projected_dim != self.config.dim:
                raise ValueError("DisturbanceVector projected_dim must be 128")
            if disturbance.random_vector_used:
                raise ValueError("DisturbanceVector cannot use random vectors on real paths")
            if disturbance.hash_only_vector_used:
                raise ValueError("DisturbanceVector cannot use hash-only vectors on real paths")

        z = as_float_tensor(disturbance.vector, dim=self.config.dim, dtype=self.config.dtype, device=self.config.device)
        z = normalize_vector(z, self.config)
        center = disturbance_center(z, self.config)
        idx = local_indices(center, self.config.injection_width, self.config.cells, self.config.device)
        profile = torch.linspace(1.0, 0.35, idx.numel(), dtype=self.config.dtype, device=self.config.device)
        profile = torch.roll(profile, shifts=idx.numel() // 2)
        force = profile * float(strength)
        energy_before = float(self.field.E.sum().item())
        state_before = self.field.X.clone()

        self.field.A[idx] = (self.field.A[idx] + force).clamp_min(0.0)
        self.field.E[idx] = (self.field.E[idx] + force * 0.75).clamp_min(0.0)
        self.field.P[idx] = (self.field.P[idx] + force * 0.25).clamp_min(0.0)
        self.field.C[idx] = (self.field.C[idx] + force * 0.08).clamp(0.0, 1.0)
        self.field.X[idx] = (1.0 - self.config.injection_x_rate) * self.field.X[idx] + (
            self.config.injection_x_rate * force.unsqueeze(1) * z.unsqueeze(0)
        )
        self.last_injected_indices = idx
        self.field.last_center_cell = center
        return InjectionResult(
            accepted=True,
            affected_cells=int(idx.numel()),
            energy_delta=float(self.field.E.sum().item() - energy_before),
            state_delta=float(torch.linalg.vector_norm(self.field.X - state_before).item()),
            source_ref=disturbance.source_ref,
            controlled_probe=controlled_probe,
            real_disturbance=real_disturbance,
            center_cell=center,
        )

    def active_count(self, threshold: float | None = None) -> int:
        threshold = self.config.noise_floor if threshold is None else threshold
        return int((self.field.A > threshold).sum().item())

    def energy_radius(self) -> float:
        active = torch.nonzero(self.field.E > self.config.noise_floor, as_tuple=False).flatten()
        if active.numel() == 0:
            return 0.0
        if self.last_injected_indices.numel() == 0:
            center = active.float().mean()
        else:
            center = self.last_injected_indices.float().mean()
        return float(torch.mean(torch.abs(active.float() - center)).item())
