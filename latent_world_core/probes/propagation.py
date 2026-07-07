from __future__ import annotations

import json

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.dynamics import apply_propagation
from latent_world_core.trace import ControlledProbeVector


def main() -> None:
    world = LatentWorld(WorldConfig())
    world.inject(ControlledProbeVector(torch.ones(world.config.dim), source_ref="probe:propagation"))
    report = apply_propagation(world.field, world.config)
    output = {
        "tick": world.t,
        "active_before": report.active_before,
        "active_after": report.active_after,
        "energy_before": report.energy_before,
        "energy_after": report.energy_after,
        "energy_spread_radius_before": report.energy_spread_radius_before,
        "energy_spread_radius_after": report.energy_spread_radius_after,
        "energy_spread_radius_increased": report.energy_spread_radius_after > report.energy_spread_radius_before,
        "propagation_uses_edges": report.propagation_uses_edges,
        "semantic_cluster_created": report.semantic_cluster_created,
    }
    print(json.dumps(output, sort_keys=True))


if __name__ == "__main__":
    main()
