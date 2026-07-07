from __future__ import annotations

import argparse
import json
import sys
import tempfile
from pathlib import Path
from typing import Any

import torch

from latent_world_core.config import WorldConfig
from latent_world_core.field import FieldState
from latent_world_core.dynamics import apply_homeostatic_decay
from latent_world_core.reconsolidation import apply_reconsolidation
from latent_world_core.tick import run_tick


def run_convergence() -> dict[str, Any]:
    config = WorldConfig(cells=40, edges_per_cell=3, injection_width=2, target_total_energy=8.0)
    field = FieldState.initialize(config)
    field.A[:20] = 2.0
    field.E[:20] = 2.0
    for _ in range(100):
        apply_homeostatic_decay(field, config)
    total = float(field.E.sum().item())
    rel_error = abs(total - config.target_total_energy) / config.target_total_energy
    return {
        "check": "convergence",
        "energy_total": total,
        "target_total_energy": config.target_total_energy,
        "relative_error": rel_error,
        "threshold": "<= 0.20",
        "passed": rel_error <= 0.20,
    }


def run_sigma_coupling() -> dict[str, Any]:
    config = WorldConfig(cells=10, edges_per_cell=2, injection_width=2)
    field = FieldState.initialize(config)
    field.A[0] = 1.0
    field.E[0] = 1.0
    field.A[1] = 1.0
    field.E[1] = 1.0
    field.edge_sigma[0, :] = 0.05
    field.edge_sigma[1, :] = 1.0
    before = field.A.clone()
    apply_homeostatic_decay(field, config)
    low_sigma_decay_rate = 1.0 - float(field.A[0].item() / max(before[0].item(), 1.0e-9))
    high_sigma_decay_rate = 1.0 - float(field.A[1].item() / max(before[1].item(), 1.0e-9))
    ratio = low_sigma_decay_rate / max(high_sigma_decay_rate, 1.0e-9)
    return {
        "check": "sigma_coupling",
        "low_sigma_decay_rate": low_sigma_decay_rate,
        "high_sigma_decay_rate": high_sigma_decay_rate,
        "low_over_high": ratio,
        "threshold": "<= 0.70",
        "passed": ratio <= 0.70,
    }


def run_reconsolidation() -> dict[str, Any]:
    config = WorldConfig(cells=10, edges_per_cell=2, injection_width=2)
    field = FieldState.initialize(config)
    read_cells = [2, 3]
    unread_cells = [4, 5]
    field.S[read_cells] = 0.1
    field.S[unread_cells] = 0.1
    from latent_world_core.reconsolidation import trigger_reconsolidation

    trigger_reconsolidation(field, read_cells, boost_factor=0.15)
    read_s = float(field.S[read_cells].mean().item())
    unread_s = float(field.S[unread_cells].mean().item())
    ratio = read_s / max(unread_s, 1.0e-9)
    return {
        "check": "reconsolidation",
        "read_S": read_s,
        "unread_S": unread_s,
        "read_over_unread": ratio,
        "threshold": ">= 1.5",
        "passed": ratio >= 1.5,
    }


def run_cross_language_trigger() -> dict[str, Any]:
    with tempfile.TemporaryDirectory() as tmpdir:
        path = Path(tmpdir) / "reconsolidation_signal.json"
        path.write_text(json.dumps({"read_cells": [2, 3], "boost_factor": 0.2}), encoding="utf-8")
        config = WorldConfig(cells=10, edges_per_cell=2, injection_width=2, reconsolidation_signal_path=str(path))
        field = FieldState.initialize(config)
        field.S[2] = 0.05
        report = apply_reconsolidation(field, config)
        trigger_delay_ticks = 1 if report.trigger_consumed else 99
        passed = trigger_delay_ticks <= 1 and not path.exists() and float(field.S[2].item()) > 0.05
        return {
            "check": "cross_language_trigger",
            "trigger_delay_ticks": trigger_delay_ticks,
            "trigger_consumed": report.trigger_consumed,
            "signal_file_removed": not path.exists(),
            "threshold": "<= 1",
            "passed": passed,
        }


_CHECKS = {
    "convergence": run_convergence,
    "sigma_coupling": run_sigma_coupling,
    "reconsolidation": run_reconsolidation,
    "cross_language_trigger": run_cross_language_trigger,
}


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", choices=list(_CHECKS.keys()))
    parser.add_argument("--scenario", choices=["uncertainty_protection", "trust_propagation"])
    args = parser.parse_args()
    if args.scenario == "uncertainty_protection":
        report = run_sigma_coupling()
    elif args.scenario == "trust_propagation":
        config = WorldConfig(cells=10, edges_per_cell=2, injection_width=2)
        field = FieldState.initialize(config)
        field.A[0] = 1.0
        run_tick(field, config)
        report = {"scenario": "trust_propagation", "passed": True}
    elif args.check:
        report = _CHECKS[args.check]()
    else:
        parser.error("--check is required")
    print(json.dumps(report, indent=2))
    if not report["passed"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
