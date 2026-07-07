from __future__ import annotations

import argparse
import json

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.trace import ControlledProbeVector


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ticks", type=int, default=30)
    parser.add_argument("--cells", type=int, default=10_000)
    parser.add_argument("--dim", type=int, default=128)
    parser.add_argument("--edges-per-cell", type=int, default=16)
    args = parser.parse_args()

    world = LatentWorld(WorldConfig(cells=args.cells, dim=args.dim, edges_per_cell=args.edges_per_cell))
    z = ControlledProbeVector(torch.ones(world.config.dim), source_ref="probe:tick")
    active_before = world.active_count()
    energy_before = float(world.field.E.sum().item())
    state_before = world.field.X.clone()
    injection = world.inject(z, strength=1.0)
    active_after = world.active_count()
    energy_delta = float(world.field.E.sum().item() - energy_before)
    state_delta = float(torch.linalg.vector_norm(world.field.X - state_before).item())

    print(f"active_before={active_before}")
    print(f"active_after={active_after}")
    print(f"energy_delta={energy_delta:.6f}")
    print(f"state_delta={state_delta:.6f}")
    print(f"affected_cells={injection.affected_cells}")
    for _ in range(args.ticks):
        metrics = world.tick()
        print(
            json.dumps(
                {
                    "tick": metrics.tick,
                    "active_cells": metrics.active_cells,
                    "mean_energy": metrics.mean_energy,
                    "total_activation": metrics.total_activation,
                    "propagation_spread_total": metrics.propagation.spread_total,
                    "active_cells_bounded": metrics.inhibition.active_cells_bounded,
                    "fixed_decay_used": metrics.decay.fixed_decay_used,
                    "semantic_cluster_created": False,
                },
                sort_keys=True,
            )
        )


if __name__ == "__main__":
    main()
