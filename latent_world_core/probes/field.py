from __future__ import annotations

import json

from latent_world_core import LatentWorld, WorldConfig


def main() -> None:
    world = LatentWorld(WorldConfig())
    field = world.field
    report = {
        "field_initialized": True,
        "cells": world.config.cells,
        "dim": world.config.dim,
        "field_is_event_list": False,
        "x_shape": list(field.X.shape),
        "activation_cells": int(field.A.numel()),
        "energy_cells": int(field.E.numel()),
        "pressure_cells": int(field.P.numel()),
        "stability_cells": int(field.S.numel()),
        "context_cells": int(field.C.numel()),
        "drift_cells": int(field.Dg.numel()),
        "edge_index_shape": list(field.edge_index.shape),
        "edge_weight_shape": list(field.edge_weight.shape),
        "edge_plasticity_shape": list(field.edge_plasticity.shape),
        "edge_age_shape": list(field.edge_age.shape),
    }
    print(json.dumps(report, sort_keys=True))


if __name__ == "__main__":
    main()
