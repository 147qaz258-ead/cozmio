from __future__ import annotations

from dataclasses import dataclass

import torch

from .config import WorldConfig


@dataclass(frozen=True)
class PlasticityReport:
    avg_local_edge_weight_before: float
    avg_local_edge_weight_after: float
    stability_before: float
    stability_after: float
    edge_plasticity_before: float
    edge_plasticity_after: float
    single_noise_plasticity_low: bool
    semantic_cluster_created: bool = False


def apply_hebbian_plasticity(
    activation: torch.Tensor,
    edge_index: torch.Tensor,
    edge_weight: torch.Tensor,
    stability: torch.Tensor,
    config: WorldConfig,
) -> tuple[torch.Tensor, torch.Tensor]:
    source = activation.unsqueeze(1)
    target = activation[edge_index]
    coactivation = source * target
    delta = config.hebbian_rate * coactivation

    edge_weight = (edge_weight + delta).clamp(0.0, 1.0)
    row_sum = edge_weight.sum(dim=1, keepdim=True).clamp_min(1.0e-6)
    edge_weight = edge_weight / row_sum * config.edges_per_cell
    edge_weight = edge_weight.clamp(0.0, 1.0)

    local_gain = coactivation.mean(dim=1)
    stability = (stability + config.stability_rate * local_gain).clamp(0.0, 1.0)
    return edge_weight, stability


def apply_plasticity(field: object, config: WorldConfig) -> PlasticityReport:
    active = field.A > config.noise_floor
    local_edges = active.unsqueeze(1) & active[field.edge_index]
    before_weights = field.edge_weight[local_edges]
    before_weight = float(before_weights.mean().item()) if before_weights.numel() else 0.0
    before_stability = float(field.S[active].mean().item()) if bool(active.any().item()) else 0.0
    before_plasticity = float(field.edge_plasticity[local_edges].mean().item()) if before_weights.numel() else 0.0

    source = field.A.unsqueeze(1)
    target = field.A[field.edge_index]
    coactivation = source * target
    repeated_gate = (field.C.unsqueeze(1) + field.C[field.edge_index]) * 0.5
    delta = config.hebbian_rate * coactivation * (0.35 + repeated_gate.clamp(0.0, 1.0))
    field.edge_weight = (field.edge_weight + delta).clamp(config.edge_min_weight, 1.0)
    row_sum = field.edge_weight.sum(dim=1, keepdim=True).clamp_min(1.0e-6)
    field.edge_weight = (field.edge_weight / row_sum * config.edge_normalization_target).clamp(
        config.edge_min_weight,
        1.0,
    )
    field.edge_plasticity = (0.96 * field.edge_plasticity + delta).clamp(0.0, 1.0)
    field.edge_age = field.edge_age + 1
    field.edge_age[local_edges] = 0

    local_gain = coactivation.mean(dim=1)
    field.S = (field.S + config.stability_rate * local_gain * (0.5 + field.C)).clamp(0.0, 1.0)
    field.C = (0.98 * field.C + 0.02 * active.to(dtype=field.C.dtype)).clamp(0.0, 1.0)

    after_weights = field.edge_weight[local_edges]
    after_weight = float(after_weights.mean().item()) if after_weights.numel() else 0.0
    after_stability = float(field.S[active].mean().item()) if bool(active.any().item()) else 0.0
    after_plasticity = float(field.edge_plasticity[local_edges].mean().item()) if after_weights.numel() else 0.0
    single_noise = (field.A > config.noise_floor) & (field.C < 0.05) & (field.S < 0.05)
    single_noise_plasticity = field.edge_plasticity[single_noise].mean() if bool(single_noise.any().item()) else torch.tensor(0.0)
    return PlasticityReport(
        avg_local_edge_weight_before=before_weight,
        avg_local_edge_weight_after=after_weight,
        stability_before=before_stability,
        stability_after=after_stability,
        edge_plasticity_before=before_plasticity,
        edge_plasticity_after=after_plasticity,
        single_noise_plasticity_low=float(single_noise_plasticity.item()) < 0.02,
    )
