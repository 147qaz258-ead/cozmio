"""Test for reconsolidation mechanics."""
from __future__ import annotations

import argparse
import json
import sys
import torch
from latent_world_core.config import WorldConfig
from latent_world_core.field import FieldState
from latent_world_core.reconsolidation import apply_reconsolidation


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--scenario", required=True, choices=["trigger_reconsolidation", "cross_language"])
    args = parser.parse_args()

    # Use larger cells and smaller injection_width to avoid WorldConfig initialization error
    config = WorldConfig(cells=10, edges_per_cell=2, injection_width=2)
    
    # Ensure config has the parameters
    object.__setattr__(config, "reconsolidation_threshold", 0.5)
    object.__setattr__(config, "reconsolidation_decay", 0.9)
    
    field = FieldState.initialize(config)
    
    if args.scenario == "trigger_reconsolidation":
        field.A = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        field.A[0] = 1.0  # A is active
        field.A[1] = 1.0  # B is active
        field.A[2] = 0.0  # C is inactive
        field.A[3] = 0.0  # D is inactive
        
        field.edge_index = torch.zeros((config.cells, config.edges_per_cell), dtype=torch.long, device=config.device)
        # Node 0 targets node 2 with edge 0
        field.edge_index[0, 0] = 2
        field.edge_weight = torch.zeros((config.cells, config.edges_per_cell), dtype=config.dtype, device=config.device)
        field.edge_weight[0, 0] = 1.0 # Strong connection
        
        report_data = apply_reconsolidation(field, config)
        
        c_active = field.A[2].item() > config.noise_floor
        
        passed = report_data.reconsolidated_cells == 1 and c_active
        
        report = {
            "scenario": "trigger_reconsolidation",
            "reconsolidated_cells": report_data.reconsolidated_cells,
            "C_active": c_active,
            "passed": passed
        }
        
        print(json.dumps(report, indent=2))
        if not passed:
            sys.exit(1)
            
    elif args.scenario == "cross_language":
        field.A = torch.zeros(config.cells, dtype=config.dtype, device=config.device)
        field.A[0] = 1.0  # "苹果"
        field.A[1] = 1.0  # "红色"
        field.A[2] = 0.0  # "Apple"
        
        field.edge_index = torch.zeros((config.cells, config.edges_per_cell), dtype=torch.long, device=config.device)
        field.edge_index[1, 0] = 2
        field.edge_weight = torch.zeros((config.cells, config.edges_per_cell), dtype=config.dtype, device=config.device)
        field.edge_weight[1, 0] = 0.8
        
        report_data = apply_reconsolidation(field, config)
        
        cross_trigger_successful = field.A[2].item() > config.noise_floor
        
        passed = cross_trigger_successful
        
        report = {
            "scenario": "cross_language",
            "cross_trigger_successful": cross_trigger_successful,
            "passed": passed
        }
        
        print(json.dumps(report, indent=2))
        if not passed:
            sys.exit(1)

if __name__ == "__main__":
    main()
