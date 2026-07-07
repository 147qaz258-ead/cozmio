from __future__ import annotations

import json

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.dynamics import apply_inhibition


def main() -> None:
    world = LatentWorld(WorldConfig())
    field = world.field
    field.A[:1000] = torch.linspace(0.001, 0.2, 1000)
    field.E[:1000] = torch.linspace(0.001, 0.2, 1000)
    field.A[10:20] = 1.0
    field.E[10:20] = 1.0
    report = apply_inhibition(field, world.config)
    output = {
        "active_before": report.active_before,
        "active_after": report.active_after,
        "suppressed_cells": report.suppressed_cells,
        "energy_before": report.energy_before,
        "energy_after": report.energy_after,
        "active_cells_bounded": report.active_cells_bounded,
        "low_energy_noise_suppressed": report.low_energy_noise_suppressed,
        "main_activity_regions_preserved": report.main_activity_regions_preserved,
        "semantic_cluster_created": report.semantic_cluster_created,
    }
    print(json.dumps(output, sort_keys=True))


if __name__ == "__main__":
    main()
