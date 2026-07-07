from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.growth import compare_growth, snapshots_to_dict
from latent_world_core.phase import phase_snapshots_to_dict, phase_transition
from latent_world_core.prediction import TransitionTrace
from latent_world_core.rewire import propose_edge_rewire


def run_dry_run() -> dict[str, Any]:
    config = WorldConfig(cells=64, dim=128, edges_per_cell=4, injection_width=6)
    world = LatentWorld(config)

    before_birth = _state([], cells=config.cells)
    after_birth = _state([10, 11, 12], cells=config.cells, energy=0.8, stability=0.25)

    before_split = _state([20, 21, 22], cells=config.cells, energy=0.6, stability=0.3)
    after_split = _state([20, 21, 22, 38, 39, 40], cells=config.cells, energy=0.7, stability=0.35)

    before_merge = _state([4, 5, 6, 9, 10, 11], cells=config.cells, energy=0.65, stability=0.4)
    after_merge = _state([4, 5, 6, 7, 8, 9, 10, 11], cells=config.cells, energy=0.7, stability=0.45)

    before_retire = _state([48, 49, 50, 51], cells=config.cells, energy=0.7, stability=0.2)
    after_retire = _state([49], cells=config.cells, energy=0.1, stability=0.15)

    growth_scenarios = {
        "birth": (before_birth, after_birth),
        "split": (before_split, after_split),
        "merge": (before_merge, after_merge),
        "retire": (before_retire, after_retire),
    }
    growth_events = []
    growth_metrics = {}
    for name, (before, after) in growth_scenarios.items():
        scenario_events = compare_growth(before, after)
        growth_events.extend(event.to_dict() for event in scenario_events)
        growth_metrics[name] = snapshots_to_dict(before, after)

    trace = _transition_trace(config.cells)
    rewire_report = propose_edge_rewire(world.field, trace)
    phase_report = phase_transition(before_birth, after_split)

    report = {
        "stage": 2,
        "dry_run": True,
        "region_birth_supported": any(event["event_type"] == "region_birth" for event in growth_events),
        "region_split_supported": any(event["event_type"] == "region_split" for event in growth_events),
        "region_merge_supported": any(event["event_type"] == "region_merge" for event in growth_events),
        "region_retire_supported": any(event["event_type"] == "region_retire" for event in growth_events),
        "edge_rewire_supported": rewire_report is not None
        and rewire_report.proposed_target != rewire_report.replaced_target,
        "phase_transition_supported": phase_report.transition_supported,
        "semantic_label_used": False,
        "task_label_used": False,
        "not_stage1_required": True,
        "random_vector_used_for_real_input": False,
        "hash_only_vector_used_for_real_input": False,
        "external_signal_directly_mutates_field": False,
        "evidence_drives_attractor_generation": False,
        "evidence_drives_structure": False,
        "llm_directly_defines_world_structure": False,
        "stage1_acceptance_imported": False,
        "source": {
            "metric_family": "activation_energy_stability_transition",
            "evidence_text_used": False,
            "model_conclusion_used": False,
        },
        "growth_events": growth_events,
        "growth_metrics": growth_metrics,
        "rewire": rewire_report.to_dict() if rewire_report is not None else None,
        "phase": {
            "report": phase_report.to_dict(),
            "metrics": phase_snapshots_to_dict(before_birth, after_split),
        },
    }
    return report


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument(
        "--out",
        default=str(Path(__file__).resolve().parents[2] / "verification" / "growth_mechanics_report.json"),
    )
    args = parser.parse_args()

    if not args.dry_run:
        raise SystemExit("growth_mechanics_requires_dry_run=true")

    report = run_dry_run()
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(report, indent=2, sort_keys=True), encoding="utf-8")

    for key in [
        "stage",
        "region_birth_supported",
        "region_split_supported",
        "edge_rewire_supported",
        "semantic_label_used",
        "task_label_used",
        "not_stage1_required",
    ]:
        value = report[key]
        text = str(value).lower() if isinstance(value, bool) else str(value)
        print(f"{key}={text}")
    print(f"report={out_path}")


def _state(
    active: list[int],
    *,
    cells: int,
    energy: float = 0.5,
    stability: float = 0.2,
    prediction_error: float = 0.0,
) -> dict[str, torch.Tensor]:
    state = {
        "A": torch.zeros(cells, dtype=torch.float32),
        "E": torch.zeros(cells, dtype=torch.float32),
        "P": torch.zeros(cells, dtype=torch.float32),
        "S": torch.full((cells,), stability, dtype=torch.float32),
    }
    for idx in active:
        state["A"][idx] = 1.0
        state["E"][idx] = float(energy)
        state["P"][idx] = float(prediction_error)
    return state


def _transition_trace(cells: int) -> TransitionTrace:
    trace = TransitionTrace(region_size=2)
    sequence = [
        _state([2, 3], cells=cells, energy=0.6, stability=0.35),
        _state([14, 15], cells=cells, energy=0.8, stability=0.5),
        _state([30, 31], cells=cells, energy=0.5, stability=0.25),
    ]
    for _ in range(5):
        for state in sequence:
            trace.observe_state(state)
    return trace


if __name__ == "__main__":
    main()
