"""Reconsolidation — Memory awakening mechanism."""
from __future__ import annotations

import torch
import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from latent_world_core.config import WorldConfig


@dataclass
class ReconsolidationReport:
    reconsolidated_cells: int = 0
    mean_reactivation_energy: float = 0.0
    boosted_cell_count: int = 0
    avg_stability_before: float = 0.0
    avg_stability_after: float = 0.0
    trigger_consumed: bool = False


def trigger_reconsolidation(field: Any, read_cells: list[int], boost_factor: float = 0.15) -> ReconsolidationReport:
    if not read_cells:
        return ReconsolidationReport()
    valid = [idx for idx in read_cells if 0 <= idx < int(field.A.numel())]
    if not valid:
        return ReconsolidationReport()
    idx = torch.tensor(valid, dtype=torch.long, device=field.A.device)
    stability_before = float(field.S[idx].mean().item())
    field.S[idx] = (field.S[idx] + boost_factor).clamp(0.0, 1.0)
    field.C[idx] = (field.C[idx] + boost_factor * 0.5).clamp(0.0, 1.0)
    field.A[idx] = (field.A[idx] + boost_factor * 0.25).clamp_min(0.0)
    field.E[idx] = (field.E[idx] + boost_factor * 0.25).clamp_min(0.0)
    if hasattr(field, "edge_sigma") and field.edge_sigma is not None:
        field.edge_sigma[idx] = (field.edge_sigma[idx] * 0.75).clamp_min(0.01)
        field.U = field.edge_sigma.clone()
    stability_after = float(field.S[idx].mean().item())
    return ReconsolidationReport(
        reconsolidated_cells=len(valid),
        mean_reactivation_energy=float(field.E[idx].mean().item()),
        boosted_cell_count=len(valid),
        avg_stability_before=stability_before,
        avg_stability_after=stability_after,
    )


def apply_reconsolidation(field: Any, config: WorldConfig) -> ReconsolidationReport:
    """Awaken inactive cells that receive strong signals from active ones."""
    signal_report = _apply_reconsolidation_signal(field, config)
    if signal_report.trigger_consumed:
        return signal_report

    inactive = field.A <= config.noise_floor
    
    if not inactive.any():
        return ReconsolidationReport(0, 0.0)
        
    # Spread signals from active cells through their edges
    # source_activation: [N, edges_per_cell]
    source_activation = field.A.unsqueeze(1) * field.edge_weight
    
    # We scatter add these signals to the target nodes specified by edge_index
    spread = torch.zeros_like(field.A)
    spread.scatter_add_(0, field.edge_index.reshape(-1), source_activation.reshape(-1))
    
    # Check if spread exceeds threshold on inactive cells
    recon_threshold = getattr(config, "reconsolidation_threshold", 0.5)
    to_awaken = inactive & (spread > recon_threshold)
    awaken_count = int(to_awaken.sum().item())
    
    if awaken_count > 0:
        field.A[to_awaken] = config.noise_floor * 2.0 + spread[to_awaken] * 0.1
        field.E[to_awaken] = field.E[to_awaken] + config.noise_floor * 5.0
        
        # Lower uncertainty for recalled memories
        if hasattr(field, "U") and field.U is not None:
            # For a 2D U matrix, reduce uncertainty for connections involving these nodes
            recon_decay = getattr(config, "reconsolidation_decay", 0.9)
            # This is a simplification; we scale down the entire U matrix for these nodes
            field.U[to_awaken] = field.U[to_awaken] * recon_decay
            
    mean_react_energy = float(field.E[to_awaken].mean().item()) if awaken_count > 0 else 0.0
    
    return ReconsolidationReport(
        reconsolidated_cells=awaken_count,
        mean_reactivation_energy=mean_react_energy
    )


def _apply_reconsolidation_signal(field: Any, config: WorldConfig) -> ReconsolidationReport:
    path_value = getattr(config, "reconsolidation_signal_path", None)
    if not path_value:
        return ReconsolidationReport()
    path = Path(path_value)
    if not path.exists():
        return ReconsolidationReport()
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
        cells = [int(value) for value in payload.get("read_cells", [])]
        boost = float(payload.get("boost_factor", 0.15))
        report = trigger_reconsolidation(field, cells, boost)
        path.unlink(missing_ok=True)
        report.trigger_consumed = True
        return report
    except (OSError, ValueError, TypeError, json.JSONDecodeError):
        return ReconsolidationReport()
