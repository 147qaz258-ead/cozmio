from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core import FieldState, WorldConfig
from latent_world_core.dynamics import apply_adaptive_decay


def test_adaptive_decay_keeps_repeated_disturbance_longer_than_single_noise() -> None:
    config = WorldConfig(cells=64, edges_per_cell=2)
    field = FieldState.initialize(config)
    field.A[5] = 0.028
    field.E[5] = 0.028
    field.P[5] = 1.0
    field.Dg[5] = 1.0
    field.A[20] = 0.5
    field.E[20] = 0.5
    field.S[20] = 0.9
    field.C[20] = 0.9

    report = apply_adaptive_decay(field, config)

    assert report.fixed_decay_used is False
    assert report.single_noise_disturbance_disappears is True
    assert report.repeated_disturbance_retained_longer is True
    assert report.repeated_after / report.repeated_before > report.single_noise_after / report.single_noise_before
