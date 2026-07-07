from __future__ import annotations

from dataclasses import dataclass

import torch

from .config import WorldConfig


@dataclass(frozen=True)
class PropagationReport:
    active_before: int
    active_after: int
    energy_before: float
    energy_after: float
    spread_total: float
    energy_spread_radius_before: float
    energy_spread_radius_after: float
    propagation_uses_edges: bool
    semantic_cluster_created: bool = False


@dataclass(frozen=True)
class InhibitionReport:
    active_before: int
    active_after: int
    suppressed_cells: int
    energy_before: float
    energy_after: float
    active_cells_bounded: bool
    low_energy_noise_suppressed: bool
    main_activity_regions_preserved: bool
    semantic_cluster_created: bool = False


@dataclass(frozen=True)
class DecayReport:
    activation_before: float
    activation_after: float
    energy_before: float
    energy_after: float
    single_noise_before: float
    single_noise_after: float
    repeated_before: float
    repeated_after: float
    single_noise_disturbance_disappears: bool
    repeated_disturbance_retained_longer: bool
    fixed_decay_used: bool
    homeostatic_decay_rate: float = 0.0
    sigma_factor_mean: float = 1.0
    semantic_cluster_created: bool = False


def normalize_vector(z: torch.Tensor, config: WorldConfig) -> torch.Tensor:
    z = torch.as_tensor(z, dtype=config.dtype, device=config.device).flatten()
    if z.numel() != config.dim:
        raise ValueError(f"disturbance vector must have dim={config.dim}")
    norm = torch.linalg.vector_norm(z)
    if float(norm.item()) <= 0.0:
        return torch.zeros(config.dim, dtype=config.dtype, device=config.device)
    return z / norm


def disturbance_center(z: torch.Tensor, config: WorldConfig) -> int:
    z = normalize_vector(z, config)
    weighted = torch.arange(1, config.dim + 1, dtype=config.dtype, device=config.device)
    score = torch.sum(torch.abs(z) * weighted)
    return int((float(score.item()) * 9973.0)) % config.cells


def local_indices(center: int, width: int, cells: int, device: str) -> torch.Tensor:
    start = center - width // 2
    return torch.remainder(torch.arange(start, start + width, device=device), cells).long()


def propagate_activation(
    activation: torch.Tensor,
    edge_index: torch.Tensor,
    edge_weight: torch.Tensor,
    rate: float,
) -> torch.Tensor:
    source = activation.unsqueeze(1) * edge_weight * rate
    spread = torch.zeros_like(activation)
    spread.scatter_add_(0, edge_index.reshape(-1), source.reshape(-1))
    return spread


def active_count(activation: torch.Tensor, config: WorldConfig, threshold: float | None = None) -> int:
    threshold = config.noise_floor if threshold is None else threshold
    return int((activation > threshold).sum().item())


def energy_radius(energy: torch.Tensor, center: float | None, config: WorldConfig) -> float:
    active = torch.nonzero(energy > config.noise_floor, as_tuple=False).flatten()
    if active.numel() == 0:
        return 0.0
    if center is None:
        center_value = active.float().mean()
    else:
        center_value = torch.tensor(float(center), dtype=torch.float32, device=energy.device)
    return float(torch.mean(torch.abs(active.float() - center_value)).item())


def apply_propagation(field: object, config: WorldConfig) -> PropagationReport:
    before_active = active_count(field.A, config)
    before_energy = float(field.E.sum().item())
    before_radius = energy_radius(field.E, getattr(field, "last_center_cell", None), config)
    
    U = getattr(field, "U", torch.zeros_like(field.edge_weight))
    U_edge = U.unsqueeze(1).expand_as(field.edge_weight) if U.ndim == 1 else U
    trust = 1.0 - U_edge.clamp(0.0, 1.0)
    effective_weight = field.edge_weight * trust
    
    spread = propagate_activation(field.A, field.edge_index, effective_weight, config.propagation_rate)
    cell_evidence_map = getattr(field, "cell_evidence_map", None)
    if cell_evidence_map is not None:
        active_sources = torch.nonzero(field.A > config.noise_floor, as_tuple=False).flatten().tolist()
        for src in active_sources:
            for edge_pos, dst in enumerate(field.edge_index[src].tolist()):
                transfer = float(effective_weight[src, edge_pos].item()) * config.propagation_rate
                if transfer > 0.0:
                    cell_evidence_map.propagate(int(src), int(dst), transfer)
    field.A = (field.A + spread).clamp_min(0.0)
    field.E = (field.E + 0.35 * spread).clamp_min(0.0)
    field.P = torch.abs(spread - field.P * 0.5)
    after_active = active_count(field.A, config)
    after_energy = float(field.E.sum().item())
    return PropagationReport(
        active_before=before_active,
        active_after=after_active,
        energy_before=before_energy,
        energy_after=after_energy,
        spread_total=float(spread.sum().item()),
        energy_spread_radius_before=before_radius,
        energy_spread_radius_after=energy_radius(field.E, getattr(field, "last_center_cell", None), config),
        propagation_uses_edges=bool(field.edge_index.numel() > 0 and float(field.edge_weight.sum().item()) > 0.0),
    )


def apply_inhibition(field: object, config: WorldConfig) -> InhibitionReport:
    before_activation = field.A.clone()
    before_energy = field.E.clone()
    before_active = active_count(before_activation, config)
    energy_before = float(before_energy.sum().item())
    limit = max(1, int(config.cells * config.max_activation_ratio))
    scores = field.A + 0.25 * field.E + 0.1 * field.S
    preserved_k = min(32, limit, scores.numel())
    top_before = set(torch.topk(scores, k=preserved_k).indices.tolist())

    if limit < config.cells and float(scores.max().item()) > config.noise_floor:
        threshold = torch.topk(scores, k=limit).values[-1]
        weak = scores < threshold
        low_noise = (field.A < config.low_energy_noise_floor) & (field.E < config.low_energy_noise_floor)
        suppress = weak | low_noise
        field.A = field.A.clone()
        field.E = field.E.clone()
        field.A[suppress] = 0.0
        field.E[suppress] *= 1.0 - config.inhibition_strength
    else:
        suppress = field.A < config.noise_floor
        field.A = field.A.clone()
        field.E = field.E.clone()
        field.A[suppress] = 0.0

    field.A[field.A < config.noise_floor] = 0.0
    field.E[field.E < config.noise_floor] = 0.0
    after_active = active_count(field.A, config)
    top_after = set(torch.nonzero(field.A > config.noise_floor, as_tuple=False).flatten().tolist())
    low_noise_suppressed = bool(((before_activation < config.low_energy_noise_floor) & (field.A == 0.0)).any().item())
    return InhibitionReport(
        active_before=before_active,
        active_after=after_active,
        suppressed_cells=max(0, before_active - after_active),
        energy_before=energy_before,
        energy_after=float(field.E.sum().item()),
        active_cells_bounded=after_active <= limit,
        low_energy_noise_suppressed=low_noise_suppressed,
        main_activity_regions_preserved=top_before.issubset(
            top_after | set(torch.topk(field.A, k=preserved_k).indices.tolist())
        ),
    )


def apply_competition(
    activation: torch.Tensor,
    energy: torch.Tensor,
    config: WorldConfig,
) -> tuple[torch.Tensor, torch.Tensor]:
    holder = type("FieldView", (), {"A": activation, "E": energy, "S": torch.zeros_like(activation)})()
    apply_inhibition(holder, config)
    return holder.A, holder.E


def adaptive_decay(
    activation: torch.Tensor,
    energy: torch.Tensor,
    stability: torch.Tensor,
    config: WorldConfig,
    prediction_error: torch.Tensor | None = None,
    context: torch.Tensor | None = None,
    drift: torch.Tensor | None = None,
    age: torch.Tensor | None = None,
    uncertainty: torch.Tensor | None = None,
) -> tuple[torch.Tensor, torch.Tensor]:
    prediction_error = torch.zeros_like(activation) if prediction_error is None else prediction_error
    context = torch.zeros_like(activation) if context is None else context
    drift = torch.zeros_like(activation) if drift is None else drift
    age = torch.zeros_like(activation) if age is None else age
    uncertainty = torch.zeros_like(activation) if uncertainty is None else uncertainty

    stability_term = config.stability_decay_bonus * stability.clamp(0.0, 1.0)
    context_term = config.context_decay_bonus * context.clamp(0.0, 1.0)
    uncertainty_bonus = config.uncertainty_decay_bonus * uncertainty.clamp(0.0, 1.0)
    error_penalty = config.drift_decay_penalty * prediction_error.clamp(0.0, 1.0)
    drift_penalty = config.drift_decay_penalty * drift.clamp(0.0, 1.0)
    age_penalty = config.age_decay_penalty * age.clamp(0.0, 1.0)
    activation_keep = config.base_decay + stability_term + context_term + uncertainty_bonus - error_penalty - drift_penalty - age_penalty
    energy_keep = config.energy_decay + 0.08 * stability.clamp(0.0, 1.0) + 0.04 * context.clamp(0.0, 1.0) - drift_penalty
    activation = activation * activation_keep.clamp(min=0.0, max=0.995)
    energy = energy * energy_keep.clamp(min=0.0, max=0.995)
    activation[activation < config.noise_floor] = 0.0
    energy[energy < config.noise_floor] = 0.0
    return activation, energy


def apply_homeostatic_decay(field: object, config: WorldConfig) -> DecayReport:
    activation_before = float(field.A.sum().item())
    energy_before = float(field.E.sum().item())
    if energy_before <= 0.0:
        return DecayReport(
            activation_before=activation_before,
            activation_after=activation_before,
            energy_before=energy_before,
            energy_after=energy_before,
            single_noise_before=0.0,
            single_noise_after=0.0,
            repeated_before=0.0,
            repeated_after=0.0,
            single_noise_disturbance_disappears=True,
            repeated_disturbance_retained_longer=False,
            fixed_decay_used=False,
            homeostatic_decay_rate=config.base_decay,
            sigma_factor_mean=1.0,
        )

    single_mask = (field.A > config.noise_floor) & (field.S < 0.1) & (field.C < 0.1) & (
        (field.P > 0.5) | (field.Dg > 0.5)
    )
    repeated_mask = (field.A > config.noise_floor) & ((field.S > 0.5) | (field.C > 0.5))
    single_before = _masked_mean(field.A, single_mask)
    repeated_before = _masked_mean(field.A, repeated_mask)

    target = max(float(config.target_total_energy), config.noise_floor)
    ratio = energy_before / target
    if ratio <= 1.0:
        homeostatic_decay = 1.0
    else:
        homeostatic_decay = 1.0 / (1.0 + config.homeostatic_gain * (ratio - 1.0))
    homeostatic_decay = max(0.05, min(1.0, homeostatic_decay))

    sigma = getattr(field, "edge_sigma", getattr(field, "U", None))
    sigma_node = sigma.mean(dim=1) if sigma is not None and sigma.ndim == 2 else torch.zeros_like(field.A)
    sigma_factor = (1.0 - config.sigma_decay_coupling * sigma_node.clamp(0.0, 1.0)).clamp(0.4, 1.0)
    stability_term = config.stability_decay_bonus * field.S.clamp(0.0, 1.0)
    context_term = config.context_decay_bonus * field.C.clamp(0.0, 1.0)
    error_penalty = config.drift_decay_penalty * field.P.clamp(0.0, 1.0)
    keep = (homeostatic_decay * sigma_factor + stability_term + context_term - error_penalty).clamp(0.0, 1.0)
    energy_keep = (homeostatic_decay + 0.08 * field.S.clamp(0.0, 1.0)).clamp(0.0, 1.0)

    field.A = field.A * keep
    field.E = field.E * energy_keep
    field.A[field.A < config.noise_floor] = 0.0
    field.E[field.E < config.noise_floor] = 0.0
    field.Dg = (0.92 * field.Dg + 0.08 * field.P.clamp(0.0, 1.0)).clamp(0.0, 1.0)

    cell_evidence_map = getattr(field, "cell_evidence_map", None)
    if cell_evidence_map is not None:
        for idx in cell_evidence_map.cells():
            factor = float(keep[idx].item()) if idx < keep.numel() else homeostatic_decay
            if idx < field.A.numel() and float(field.A[idx].item()) > config.noise_floor:
                factor = max(factor, 0.98)
            cell_evidence_map.decay(idx, factor)

    single_after = _masked_mean(field.A, single_mask)
    repeated_after = _masked_mean(field.A, repeated_mask)
    single_retention = single_after / max(single_before, 1.0e-9)
    repeated_retention = repeated_after / max(repeated_before, 1.0e-9)
    return DecayReport(
        activation_before=activation_before,
        activation_after=float(field.A.sum().item()),
        energy_before=energy_before,
        energy_after=float(field.E.sum().item()),
        single_noise_before=single_before,
        single_noise_after=single_after,
        repeated_before=repeated_before,
        repeated_after=repeated_after,
        single_noise_disturbance_disappears=single_after < config.low_energy_noise_floor,
        repeated_disturbance_retained_longer=repeated_retention > single_retention,
        fixed_decay_used=False,
        homeostatic_decay_rate=homeostatic_decay,
        sigma_factor_mean=float(sigma_factor.mean().item()),
    )


def apply_adaptive_decay(field: object, config: WorldConfig) -> DecayReport:
    activation_before = float(field.A.sum().item())
    energy_before = float(field.E.sum().item())
    single_mask = (field.A > config.noise_floor) & (field.S < 0.1) & (field.C < 0.1) & (
        (field.P > 0.5) | (field.Dg > 0.5)
    )
    repeated_mask = (field.A > config.noise_floor) & ((field.S > 0.5) | (field.C > 0.5))
    single_before = _masked_mean(field.A, single_mask)
    repeated_before = _masked_mean(field.A, repeated_mask)
    age = getattr(field, "age", torch.zeros_like(field.A))
    U = getattr(field, "U", torch.zeros_like(field.A))
    U_node = U.mean(dim=1) if U.ndim == 2 else U
    field.A, field.E = adaptive_decay(field.A, field.E, field.S, config, field.P, field.C, field.Dg, age, U_node)
    field.Dg = (0.92 * field.Dg + 0.08 * field.P.clamp(0.0, 1.0)).clamp(0.0, 1.0)
    single_after = _masked_mean(field.A, single_mask)
    repeated_after = _masked_mean(field.A, repeated_mask)
    single_retention = single_after / max(single_before, 1.0e-9)
    repeated_retention = repeated_after / max(repeated_before, 1.0e-9)
    return DecayReport(
        activation_before=activation_before,
        activation_after=float(field.A.sum().item()),
        energy_before=energy_before,
        energy_after=float(field.E.sum().item()),
        single_noise_before=single_before,
        single_noise_after=single_after,
        repeated_before=repeated_before,
        repeated_after=repeated_after,
        single_noise_disturbance_disappears=single_after < config.low_energy_noise_floor,
        repeated_disturbance_retained_longer=repeated_retention > single_retention,
        fixed_decay_used=False,
    )


def _masked_mean(values: torch.Tensor, mask: torch.Tensor) -> float:
    selected = values[mask]
    if selected.numel() == 0:
        return 0.0
    return float(selected.mean().item())
