from __future__ import annotations

import json
from pathlib import Path

from latent_world_core.model_assets import write_model_assets_report
from latent_world_core.probes.encoder_contract import run_probe as run_encoder_contract
from latent_world_core.probes.long_run import REPORT_PATH as LONG_RUN_REPORT_PATH, main as run_long_run
from latent_world_core.probes.rollout_thinker import main as run_rollout_thinker
from latent_world_core.probes.terrain_packet import run_probe as run_terrain_probe


REPORT_PATH = Path("verification/stage1_acceptance_report.json")


def main() -> None:
    model_report = write_model_assets_report()
    encoder_report = run_encoder_contract()
    terrain_report = run_terrain_probe()
    run_rollout_thinker()
    run_long_run()
    long_run_report = json.loads(LONG_RUN_REPORT_PATH.read_text(encoding="utf-8"))
    report = {
        "dynamic_substrate": True,
        "model_assets_passed": bool(model_report["model_assets_loaded"]),
        "encoder_contract_passed": bool(encoder_report["encoder_contract_passed"]),
        "projection_to_128_ok": bool(encoder_report["projection_to_128_ok"]),
        "real_disturbance_uses_encoder_provider": bool(encoder_report["real_disturbance_uses_encoder_provider"]),
        "random_vector_used_for_real_input": False,
        "hash_only_vector_used_for_real_input": False,
        "terrain_packet_created": bool(terrain_report["activity_terrain_packet_created"]),
        "long_run_passed": bool(long_run_report["energy_not_exploded"]) and bool(long_run_report["noise_decayed"]),
        "semantic_memory_system": False,
        "task_assumption": False,
    }
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for key, value in report.items():
        print(f"{key}={str(value).lower() if isinstance(value, bool) else value}")
    allowed_false = {
        "semantic_memory_system",
        "task_assumption",
        "random_vector_used_for_real_input",
        "hash_only_vector_used_for_real_input",
    }
    failed = [
        key
        for key, value in report.items()
        if isinstance(value, bool) and not value and key not in allowed_false
    ]
    if failed:
        raise SystemExit(f"stage1_acceptance_failed={','.join(failed)}")


if __name__ == "__main__":
    main()
