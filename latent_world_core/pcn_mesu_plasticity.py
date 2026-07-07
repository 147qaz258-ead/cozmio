import torch
from typing import Any

from dataclasses import dataclass

from .config import WorldConfig

@dataclass
class MesuPlasticityReport:
    avg_local_edge_weight_before: float
    avg_local_edge_weight_after: float
    avg_sigma_before: float
    avg_sigma_after: float
    max_plasticity: float
    high_error_edge_count: int = 0
    low_error_edge_count: int = 0


def apply_pcn_mesu_plasticity(
    field: Any,
    config: WorldConfig,
    prediction_error: torch.Tensor | None = None,
) -> MesuPlasticityReport:
    """Apply Prediction-Coding Network Model Error Surrogate Update."""
    with torch.no_grad():
        active_mask = field.A > config.noise_floor
        if not active_mask.any():
            return MesuPlasticityReport(0.0, 0.0, 0.0, 0.0, 0.0)

        if prediction_error is None:
            prediction_error = field.P
        prediction_error = prediction_error.to(dtype=field.A.dtype, device=field.A.device).clamp(0.0, 1.0)
        edge_error = prediction_error[field.edge_index]
        source = field.A.unsqueeze(1).clamp_min(0.0)

        if getattr(field, "edge_sigma", None) is None:
            field.edge_sigma = torch.ones_like(field.edge_weight) * config.mesu_prior_variance
        if getattr(field, "edge_mu", None) is None:
            field.edge_mu = field.edge_weight.clone()

        avg_weight_before = float(field.edge_weight[active_mask].mean().item())
        avg_sigma_before = float(field.edge_sigma[active_mask].mean().item())

        gain = field.edge_sigma / (field.edge_sigma + config.mesu_obs_variance)
        delta_mu = gain * edge_error * source * config.mesu_learning_rate
        sigma_delta = config.gamma_mu * edge_error - config.gamma_w * (1.0 - edge_error)

        field.edge_mu = (field.edge_mu + delta_mu).clamp(config.edge_min_weight, 1.0)
        field.edge_sigma = (field.edge_sigma + sigma_delta).clamp(0.01, config.mesu_prior_variance * 4.0)
        field.edge_weight = field.edge_mu.clone()
        row_sum = field.edge_weight.sum(dim=1, keepdim=True).clamp_min(1.0e-6)
        field.edge_weight = (field.edge_weight / row_sum * config.edge_normalization_target).clamp(
            config.edge_min_weight, 1.0
        )
        field.edge_plasticity = (field.edge_plasticity * 0.9 + delta_mu.abs() * 0.1).clamp(0.0, 1.0)
        field.U = field.edge_sigma.clone()

        avg_weight_after = float(field.edge_weight[active_mask].mean().item())
        avg_sigma_after = float(field.edge_sigma[active_mask].mean().item())
        high_error_edge_count = int((edge_error >= 0.5).sum().item())
        low_error_edge_count = int((edge_error < 0.5).sum().item())

        return MesuPlasticityReport(
            avg_local_edge_weight_before=avg_weight_before,
            avg_local_edge_weight_after=avg_weight_after,
            avg_sigma_before=avg_sigma_before,
            avg_sigma_after=avg_sigma_after,
            max_plasticity=float(field.edge_plasticity.max().item()),
            high_error_edge_count=high_error_edge_count,
            low_error_edge_count=low_error_edge_count,
        )
