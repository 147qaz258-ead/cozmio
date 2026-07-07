from __future__ import annotations

from dataclasses import dataclass

import torch


@dataclass(frozen=True)
class WorldConfig:
    cells: int = 10_000
    dim: int = 128
    edges_per_cell: int = 16
    seed: int = 17
    device: str = "cpu"
    dtype: torch.dtype = torch.float32
    injection_width: int = 32
    injection_x_rate: float = 0.35
    propagation_rate: float = 0.42
    base_decay: float = 0.82
    stability_decay_bonus: float = 0.14
    energy_decay: float = 0.88
    pressure_limit_ratio: float = 0.08
    inhibition_strength: float = 0.18
    hebbian_rate: float = 0.035
    stability_rate: float = 0.025
    noise_floor: float = 1.0e-4
    max_activation_ratio: float = 0.08
    low_energy_noise_floor: float = 0.015
    context_decay_bonus: float = 0.08
    uncertainty_decay_bonus: float = 0.05
    drift_decay_penalty: float = 0.18
    age_decay_penalty: float = 0.12
    edge_min_weight: float = 0.001
    edge_normalization_target: float = 1.0

    # Bayesian Plasticity (PCN-MESU)
    mesu_learning_rate: float = 0.05
    mesu_prior_variance: float = 1.0
    mesu_obs_variance: float = 0.5
    plasticity_decay_rate: float = 0.001
    gamma_mu: float = 0.10
    gamma_w: float = 0.01

    # Homeostatic decay
    target_total_energy: float = 8.0
    homeostatic_gain: float = 0.35
    sigma_decay_coupling: float = 0.25

    # Reconsolidation
    reconsolidation_threshold: float = 0.5
    reconsolidation_decay: float = 0.9
    reconsolidation_signal_path: str | None = None

    def __post_init__(self) -> None:
        if self.cells <= 0:
            raise ValueError("cells must be positive")
        if self.dim != 128:
            raise ValueError("WorldConfig.dim is fixed at 128")
        if self.edges_per_cell <= 0:
            raise ValueError("edges_per_cell must be positive")
        if self.injection_width <= 0:
            raise ValueError("injection_width must be positive")
        if self.injection_width > self.cells:
            raise ValueError("injection_width cannot exceed cells")
        if not 0.0 < self.max_activation_ratio <= 1.0:
            raise ValueError("max_activation_ratio must be in (0, 1]")
