from __future__ import annotations

import json
from pathlib import Path

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.encoding import inject_disturbance
from latent_world_core.probes._stage1_scenario import scenario
from latent_world_core.probes.terrain_packet import run_probe as run_terrain_probe
from latent_world_core.rollout import create_rollout_candidates, hypothesis_to_disturbance
from latent_world_core.thinker import MockTerrainThinker


REPORT_PATH = Path("verification/rollout_thinker_report.json")


def main() -> None:
    terrain_report = run_terrain_probe()
    packet = json.loads(Path("verification/activity_terrain_packet.json").read_text(encoding="utf-8"))
    data = scenario()
    candidates = create_rollout_candidates(data["state"])
    hypothesis = MockTerrainThinker().propose(packet, candidates)
    disturbance = hypothesis_to_disturbance(hypothesis)
    world = LatentWorld(WorldConfig())
    injection = inject_disturbance(world, disturbance)
    report = {
        "rollout_candidates_created": len(candidates) > 0,
        "action_comparison_available": len(candidates) > 1 and candidates[0].expected_error <= candidates[-1].expected_error,
        "model_hypothesis_created": True,
        "hypothesis_written_back_as_disturbance": injection.accepted and injection.real_disturbance,
        "llm_direct_task_label_as_truth": hypothesis.llm_direct_task_label_as_truth,
        "terrain_packet_created": terrain_report.get("activity_terrain_packet_created"),
        "hypothesis": hypothesis.to_dict(),
        "injection": {
            "accepted": injection.accepted,
            "affected_cells": injection.affected_cells,
            "energy_delta": injection.energy_delta,
        },
    }
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for key in [
        "rollout_candidates_created",
        "action_comparison_available",
        "model_hypothesis_created",
        "hypothesis_written_back_as_disturbance",
        "llm_direct_task_label_as_truth",
    ]:
        print(f"{key}={str(report[key]).lower()}")
    failed = [key for key in report if key in {
        "rollout_candidates_created",
        "action_comparison_available",
        "model_hypothesis_created",
        "hypothesis_written_back_as_disturbance",
    } and not report[key]]
    if report["llm_direct_task_label_as_truth"] is not False:
        failed.append("llm_direct_task_label_as_truth")
    if failed:
        raise SystemExit(f"rollout_thinker_failed={','.join(failed)}")


if __name__ == "__main__":
    main()

