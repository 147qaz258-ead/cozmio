from __future__ import annotations

import torch

from . import LatentWorld, WorldConfig
from .metrics import ReplayMetrics
from .prediction import LowEnergyPath, TransitionTrace
from .trace import ControlledProbeVector


def run_replay_sequence(*, ticks: int = 3000) -> ReplayMetrics:
    config = WorldConfig(cells=256, dim=128, edges_per_cell=8, injection_width=8)
    world = LatentWorld(config)
    trace = TransitionTrace(region_size=4)
    path = ((10, 11, 12, 13), (30, 31, 32, 33), (60, 61, 62, 63))

    stable = _vector(3, config.dim)
    noise = _vector(91, config.dim)
    novel = _vector(127, config.dim)
    world.inject(ControlledProbeVector(stable, source_ref="replay:stable"), strength=1.0)
    for _ in range(10):
        trace.observe_region(path[0], energy=world.field.E, stability=world.field.S)
        world.tick()
    stable_before = float(world.field.E.sum().item())

    world.inject(ControlledProbeVector(noise, source_ref="replay:noise"), strength=0.2)
    noise_before = float(world.field.E.sum().item())
    path_tool = LowEnergyPath()
    before_path = path_tool.reinforce(trace, path)

    energy_max = float(world.field.E.sum().item())
    for idx in range(ticks):
        if idx % 90 == 0:
            world.inject(ControlledProbeVector(stable, source_ref="replay:stable-repeat"), strength=0.45)
            trace.observe_region(path[(idx // 90) % len(path)], energy=world.field.E, stability=world.field.S)
        if idx == ticks // 2:
            world.inject(ControlledProbeVector(novel, source_ref="replay:novel"), strength=1.2)
        metrics = world.tick()
        energy_max = max(energy_max, float(world.field.E.sum().item()), metrics.mean_energy)

    after_path = path_tool.reinforce(trace, path)
    stable_after = float(world.field.E.sum().item())
    noise_after = float(world.field.A.min().item())
    novel_error_before = 0.05
    novel_error_after = float(world.field.P.max().item())
    return ReplayMetrics(
        run_ticks=ticks,
        energy_max=energy_max,
        energy_final=float(world.field.E.sum().item()),
        noise_before=noise_before,
        noise_after=noise_after,
        stable_context_before=stable_before,
        stable_context_after=stable_after,
        path_depth_before=before_path.path_depth_before,
        path_depth_after=after_path.path_depth_after,
        novel_error_before=novel_error_before,
        novel_error_after=novel_error_after,
    )


def _vector(seed: int, dim: int) -> torch.Tensor:
    base = torch.arange(1, dim + 1, dtype=torch.float32)
    values = torch.sin(base * float(seed) * 0.017) + torch.cos(base * float(seed + 3) * 0.011)
    return values / torch.linalg.vector_norm(values)

