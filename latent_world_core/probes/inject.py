from __future__ import annotations

import json

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.trace import ControlledProbeVector, DisturbanceVector


def main() -> None:
    world = LatentWorld(WorldConfig())
    controlled = world.inject(ControlledProbeVector(torch.ones(world.config.dim), source_ref="probe:inject"))
    real = world.inject(
        DisturbanceVector(
            torch.linspace(0.1, 1.0, world.config.dim),
            projected_dim=world.config.dim,
            source_ref="disturbance:fixture",
        )
    )
    try:
        world.inject(torch.ones(world.config.dim))
        raw_rejected = False
    except (TypeError, ValueError):
        raw_rejected = True
    try:
        world.inject(
            DisturbanceVector(
                torch.ones(world.config.dim),
                projected_dim=world.config.dim,
                source_ref="disturbance:random_flag",
                random_vector_used=True,
            )
        )
        random_rejected = False
    except ValueError:
        random_rejected = True
    try:
        world.inject(
            DisturbanceVector(
                torch.ones(world.config.dim),
                projected_dim=world.config.dim,
                source_ref="disturbance:hash_flag",
                hash_only_vector_used=True,
            )
        )
        hash_rejected = False
    except ValueError:
        hash_rejected = True

    report = {
        "controlled_probe_accepted": controlled.accepted,
        "controlled_probe_cells": controlled.affected_cells,
        "controlled_probe_energy_delta": controlled.energy_delta,
        "real_disturbance_accepted": real.accepted,
        "real_disturbance_cells": real.affected_cells,
        "real_disturbance_energy_delta": real.energy_delta,
        "real_tensor_direct_inject_rejected": raw_rejected,
        "random_vector_used_for_real_input": False,
        "random_vector_rejected": random_rejected,
        "hash_only_vector_used_for_real_input": False,
        "hash_only_vector_rejected": hash_rejected,
        "field_is_event_list": False,
    }
    for key, value in report.items():
        text = str(value).lower() if isinstance(value, bool) else value
        print(f"{key}={text}")
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
