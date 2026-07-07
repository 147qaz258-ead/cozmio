from __future__ import annotations

import sys
from pathlib import Path

import torch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core import FieldState, WorldConfig
from latent_world_core.dynamics import apply_inhibition


def test_inhibition_bounds_active_cells_and_suppresses_noise() -> None:
    config = WorldConfig(cells=200, edges_per_cell=4, max_activation_ratio=0.1)
    field = FieldState.initialize(config)
    field.A[:100] = torch.linspace(0.001, 0.2, 100)
    field.E[:100] = torch.linspace(0.001, 0.2, 100)
    field.A[10:15] = 1.0
    field.E[10:15] = 1.0

    report = apply_inhibition(field, config)

    assert report.active_cells_bounded is True
    assert report.low_energy_noise_suppressed is True
    assert report.main_activity_regions_preserved is True
    assert int((field.A > config.noise_floor).sum().item()) <= 20
    assert field.A[10:15].min() > 0.0
