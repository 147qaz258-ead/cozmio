from __future__ import annotations

import json

from latent_world_core import LatentWorld, WorldConfig


def main() -> None:
    world = LatentWorld(WorldConfig())
    edge_index = world.field.edge_index
    edge_weight = world.field.edge_weight
    report = {
        "cells": world.config.cells,
        "edges_per_cell": world.config.edges_per_cell,
        "total_edges": int(edge_index.numel()),
        "edge_index_min": int(edge_index.min().item()),
        "edge_index_max": int(edge_index.max().item()),
        "edge_weight_min": float(edge_weight.min().item()),
        "edge_weight_max": float(edge_weight.max().item()),
        "edge_row_sum_mean": float(edge_weight.sum(dim=1).mean().item()),
        "field_is_event_list": False,
    }
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
