from __future__ import annotations

import argparse
import json
import sys
from typing import Any

import torch

from latent_world_core.config import WorldConfig
from latent_world_core.field import FieldState
from latent_world_core.pcn_mesu_plasticity import apply_pcn_mesu_plasticity


def _base_field() -> tuple[WorldConfig, FieldState]:
    config = WorldConfig(cells=12, edges_per_cell=2, dim=128, injection_width=2)
    field = FieldState.initialize(config)
    field.A.zero_()
    field.P.zero_()
    field.edge_weight.fill_(0.5)
    field.edge_mu = field.edge_weight.clone()
    field.edge_sigma.fill_(0.5)
    field.U = field.edge_sigma.clone()
    field.A[0] = 1.0
    field.A[1] = 1.0
    field.edge_index[0, 0] = 2
    field.edge_index[0, 1] = 4
    field.edge_index[1, 0] = 3
    field.edge_index[1, 1] = 5
    return config, field


def run_sigma_modulation() -> dict[str, Any]:
    config, field = _base_field()
    prediction_error = torch.zeros(config.cells, dtype=config.dtype)
    prediction_error[2] = 1.0
    prediction_error[3] = 0.05

    for _ in range(10):
        apply_pcn_mesu_plasticity(field, config, prediction_error)
    high_error_sigma = float(field.edge_sigma[0, 0].item())
    low_error_sigma = float(field.edge_sigma[1, 0].item())
    ratio = high_error_sigma / max(low_error_sigma, 1.0e-9)

    return {
        "check": "sigma_modulation",
        "high_error_sigma": high_error_sigma,
        "low_error_sigma": low_error_sigma,
        "high_error_sigma_over_low": ratio,
        "threshold": ">= 2.0",
        "passed": ratio >= 2.0,
    }


def run_prediction_improvement() -> dict[str, Any]:
    config, field = _base_field()
    prediction_error = torch.zeros(config.cells, dtype=config.dtype)
    prediction_error[2] = 1.0

    before = float((prediction_error[2] * (1.0 - field.edge_weight[0, 0])).item())
    for _ in range(25):
        apply_pcn_mesu_plasticity(field, config, prediction_error)
    after = float((prediction_error[2] * (1.0 - field.edge_weight[0, 0])).item())
    ratio = after / max(before, 1.0e-9)

    return {
        "check": "prediction_improvement",
        "first_run_error_proxy": before,
        "second_run_error_proxy": after,
        "second_over_first": ratio,
        "threshold": "<= 0.70",
        "passed": ratio <= 0.70,
    }


def run_no_backprop() -> dict[str, Any]:
    config, field = _base_field()
    prediction_error = torch.zeros(config.cells, dtype=config.dtype)
    prediction_error[2] = 1.0
    with torch.enable_grad():
        field.edge_weight.requires_grad_(True)
        apply_pcn_mesu_plasticity(field, config, prediction_error)
        tensors = [field.edge_weight, field.edge_sigma, field.edge_mu]
        grad_tracked = sum(1 for tensor in tensors if getattr(tensor, "grad_fn", None) is not None)

    return {
        "check": "no_backprop",
        "torch_grad_calls": grad_tracked,
        "threshold": "== 0",
        "passed": grad_tracked == 0,
    }


_CHECKS = {
    "sigma_modulation": run_sigma_modulation,
    "prediction_improvement": run_prediction_improvement,
    "no_backprop": run_no_backprop,
}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", choices=list(_CHECKS.keys()))
    parser.add_argument("--scenario", choices=["bayesian_update"])
    args = parser.parse_args()

    if args.scenario == "bayesian_update":
        report = run_prediction_improvement()
    elif args.check:
        report = _CHECKS[args.check]()
    else:
        parser.error("--check is required")
    print(json.dumps(report, indent=2))
    if not report["passed"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
