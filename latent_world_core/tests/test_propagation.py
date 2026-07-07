from __future__ import annotations

import sys
from pathlib import Path

import torch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core import FieldState, WorldConfig
from latent_world_core.dynamics import apply_propagation


def test_propagation_uses_edge_index_targets() -> None:
    config = WorldConfig(cells=16, edges_per_cell=1, injection_width=4)
    field = FieldState.initialize(config)
    field.A.zero_()
    field.E.zero_()
    field.U.zero_()
    field.edge_weight.fill_(1.0)
    field.A[0] = 1.0
    field.edge_index[0, 0] = 3

    report = apply_propagation(field, config)

    assert report.propagation_uses_edges is True
    assert field.A[3] > 0.0
    assert field.A[2] == 0.0


def test_changed_edge_index_changes_propagation_target() -> None:
    config = WorldConfig(cells=16, edges_per_cell=1, injection_width=4)
    first = FieldState.initialize(config)
    second = FieldState.initialize(config)
    for field in (first, second):
        field.A.zero_()
        field.E.zero_()
        field.U.zero_()
        field.edge_weight.fill_(1.0)
        field.A[0] = 1.0
    first.edge_index[0, 0] = 4
    second.edge_index[0, 0] = 7

    apply_propagation(first, config)
    apply_propagation(second, config)

    assert first.A[4] > 0.0
    assert first.A[7] == 0.0
    assert second.A[7] > 0.0
    assert second.A[4] == 0.0
