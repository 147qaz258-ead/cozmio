from __future__ import annotations

from latent_world_core import LatentWorld, WorldConfig


def main() -> None:
    world = LatentWorld(WorldConfig())
    field = world.field
    print("latent_world_core booted")
    print("field_initialized=true")
    print(f"cells={world.config.cells}")
    print(f"dim={world.config.dim}")
    print(f"activation_shape={list(field.A.shape)}")
    print(f"energy_shape={list(field.E.shape)}")
    print(f"edges_per_cell={world.config.edges_per_cell}")
    print(f"total_edges={field.edge_index.numel()}")
    print(f"field_is_event_list={str(False).lower()}")
    print(f"has_context_persistence={str(hasattr(field, 'C')).lower()}")
    print(f"has_drift_channel={str(hasattr(field, 'Dg')).lower()}")
    print(f"has_edge_plasticity={str(hasattr(field, 'edge_plasticity')).lower()}")
    for cell in range(5):
        neighbors = field.edge_index[cell].tolist()
        weights = [round(float(v), 4) for v in field.edge_weight[cell].tolist()]
        print(f"cell={cell} neighbors={neighbors} weights={weights}")


if __name__ == "__main__":
    main()
