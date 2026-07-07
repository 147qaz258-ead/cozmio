from __future__ import annotations

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core import FieldState, WorldConfig
from latent_world_core.plasticity import apply_plasticity


def test_repeated_coactivation_strengthens_local_edges_and_stability() -> None:
    config = WorldConfig(cells=64, edges_per_cell=4)
    field = FieldState.initialize(config)
    field.A[0:12] = 0.9
    field.E[0:12] = 0.8
    field.C[0:12] = 0.8
    field.A[40] = 0.03

    report = apply_plasticity(field, config)

    assert report.avg_local_edge_weight_after > report.avg_local_edge_weight_before
    assert report.stability_after > report.stability_before
    assert report.edge_plasticity_after > report.edge_plasticity_before
    assert report.single_noise_plasticity_low is True
