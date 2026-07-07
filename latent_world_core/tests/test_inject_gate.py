from __future__ import annotations

import sys
from pathlib import Path

import pytest
import torch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.trace import ControlledProbeVector, DisturbanceVector


def test_world_config_dim_is_fixed_at_128() -> None:
    assert WorldConfig().dim == 128
    with pytest.raises(ValueError):
        WorldConfig(dim=64)


def test_controlled_probe_scope_is_required() -> None:
    world = LatentWorld(WorldConfig())
    result = world.inject(ControlledProbeVector(torch.ones(world.config.dim), allowed_scope="core_probe"))
    assert result.accepted is True
    assert result.controlled_probe is True
    assert result.real_disturbance is False
    assert result.affected_cells == world.config.injection_width

    with pytest.raises(ValueError):
        world.inject(ControlledProbeVector(torch.ones(world.config.dim), allowed_scope="outside_probe"))


def test_real_tensor_direct_inject_rejected() -> None:
    world = LatentWorld(WorldConfig())
    with pytest.raises(TypeError):
        world.inject(torch.ones(world.config.dim))  # type: ignore[arg-type]


def test_real_disturbance_gate_rejects_bad_flags_and_dims() -> None:
    world = LatentWorld(WorldConfig())
    result = world.inject(
        DisturbanceVector(torch.ones(world.config.dim), projected_dim=128, source_ref="fixture:disturbance")
    )
    assert result.accepted is True
    assert result.real_disturbance is True
    assert result.controlled_probe is False

    with pytest.raises(ValueError):
        world.inject(DisturbanceVector(torch.ones(world.config.dim), projected_dim=64))
    with pytest.raises(ValueError):
        world.inject(DisturbanceVector(torch.ones(world.config.dim), random_vector_used=True))
    with pytest.raises(ValueError):
        world.inject(DisturbanceVector(torch.ones(world.config.dim), hash_only_vector_used=True))
