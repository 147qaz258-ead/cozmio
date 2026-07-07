from __future__ import annotations

import json

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.plasticity import apply_plasticity


def main() -> None:
    world = LatentWorld(WorldConfig())
    field = world.field
    field.A[0:24] = 0.9
    field.E[0:24] = 0.8
    field.C[0:24] = 0.8
    field.A[500] = 0.03
    report = apply_plasticity(field, world.config)
    output = {
        "avg_local_edge_weight_before": report.avg_local_edge_weight_before,
        "avg_local_edge_weight_after": report.avg_local_edge_weight_after,
        "stability_before": report.stability_before,
        "stability_after": report.stability_after,
        "edge_plasticity_before": report.edge_plasticity_before,
        "edge_plasticity_after": report.edge_plasticity_after,
        "single_noise_plasticity_low": report.single_noise_plasticity_low,
        "semantic_cluster_created": report.semantic_cluster_created,
    }
    print(json.dumps(output, sort_keys=True))


if __name__ == "__main__":
    main()
