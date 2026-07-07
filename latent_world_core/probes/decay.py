from __future__ import annotations

import json

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.dynamics import apply_adaptive_decay


def main() -> None:
    world = LatentWorld(WorldConfig())
    field = world.field
    field.A[5] = 0.03
    field.E[5] = 0.03
    field.P[5] = 0.9
    field.Dg[5] = 0.9
    field.A[100] = 0.5
    field.E[100] = 0.5
    field.S[100] = 0.9
    field.C[100] = 0.9
    report = apply_adaptive_decay(field, world.config)
    output = {
        "activation_before": report.activation_before,
        "activation_after": report.activation_after,
        "energy_before": report.energy_before,
        "energy_after": report.energy_after,
        "single_noise_before": report.single_noise_before,
        "single_noise_after": report.single_noise_after,
        "repeated_before": report.repeated_before,
        "repeated_after": report.repeated_after,
        "single_noise_disturbance_disappears": report.single_noise_disturbance_disappears,
        "repeated_disturbance_retained_longer": report.repeated_disturbance_retained_longer,
        "fixed_decay_used": report.fixed_decay_used,
        "semantic_cluster_created": report.semantic_cluster_created,
    }
    print(json.dumps(output, sort_keys=True))


if __name__ == "__main__":
    main()
