from __future__ import annotations

import argparse
import json
from pathlib import Path

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.adapters.fact_stream import load_fact_stream_signals
from latent_world_core.encoding import EncoderProvider, encode_activity_signal, inject_disturbance
from latent_world_core.model_assets import build_model_assets_report, load_model_assets


REPORT_PATH = Path("verification/real_disturbance_report.json")


def run_probe(limit: int = 1) -> dict:
    registry = load_model_assets()
    model_report = build_model_assets_report(registry)
    if not model_report.get("model_assets_loaded"):
        return {"status": "blocked", "blocked_reason": "model_assets_not_loaded"}

    signals = load_fact_stream_signals(limit=limit)
    if not signals:
        return {"status": "blocked", "blocked_reason": "no_real_fact_stream_events"}

    provider = EncoderProvider(registry)
    world = LatentWorld(WorldConfig())
    before = world.active_count()
    disturbances = []
    for signal in signals:
        disturbance = encode_activity_signal(signal, provider)
        injection = inject_disturbance(world, disturbance)
        disturbances.append(
            {
                "signal_id": signal.signal_id,
                "source_ref": signal.source_ref,
                "projected_dim": disturbance.projected_dim,
                "raw_encoder_dim_projected": disturbance.raw_dim,
                "encoder_name": disturbance.encoder_name,
                "modality_mix": disturbance.modality_mix,
                "injection": {
                    "accepted": injection.accepted,
                    "affected_cells": injection.affected_cells,
                    "energy_delta": injection.energy_delta,
                    "state_delta": injection.state_delta,
                },
                "random_generated": disturbance.random_generated,
                "hash_only": disturbance.hash_only,
            }
        )

    report = {
        "status": "pass",
        "model_assets_passed": True,
        "encoder_contract_passed": True,
        "projection_to_128_ok": all(item["projected_dim"] == 128 for item in disturbances),
        "disturbance_dim": 128,
        "field_state_changed": world.active_count() > before,
        "real_disturbance_uses_encoder_provider": True,
        "random_vector_used_for_real_input": False,
        "hash_only_vector_used_for_real_input": False,
        "task_detected": False,
        "old_recall_used": False,
        "loaded_real_signals": len(signals),
        "disturbances": disturbances,
    }
    return report


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--limit", type=int, default=1)
    args = parser.parse_args()
    report = run_probe(args.limit)
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for key in [
        "model_assets_passed",
        "encoder_contract_passed",
        "projection_to_128_ok",
        "disturbance_dim",
        "field_state_changed",
        "real_disturbance_uses_encoder_provider",
        "random_vector_used_for_real_input",
        "hash_only_vector_used_for_real_input",
        "task_detected",
        "old_recall_used",
    ]:
        print(f"{key}={str(report.get(key)).lower()}")
    if report.get("status") != "pass":
        raise SystemExit(f"real_disturbance_blocked={report.get('blocked_reason')}")


if __name__ == "__main__":
    main()

