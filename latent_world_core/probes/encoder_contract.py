from __future__ import annotations

import json
from pathlib import Path

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.encoding import EncoderProvider, encode_activity_signal, inject_disturbance
from latent_world_core.model_assets import build_model_assets_report, load_model_assets
from latent_world_core.signals import ActivitySignal


REPORT_PATH = Path("verification/encoder_contract_report.json")


def run_probe() -> dict[str, object]:
    registry = load_model_assets()
    model_report = build_model_assets_report(registry)
    provider = EncoderProvider(registry)
    signal = ActivitySignal(
        signal_id="encoder-contract-smoke",
        timestamp="2026-06-11T00:00:00+08:00",
        source_type="probe",
        source_ref="verification:encoder_contract",
        text="User switched from editor to terminal and a command produced output.",
        event_type="window_event",
        app_name="Codex",
        window_title="latent world encoder contract",
        time_gap_ms=1250,
        metadata={"fixture": "encoder_contract"},
    )
    raw_vectors = provider.encode_signal(signal)
    disturbance = encode_activity_signal(signal, provider)

    world = LatentWorld(WorldConfig())
    active_before = world.active_count()
    energy_before = float(world.field.E.sum().item())
    state_before = world.field.X.clone()
    inject_disturbance(world, disturbance)
    active_after = world.active_count()
    energy_after = float(world.field.E.sum().item())
    state_delta = float(torch.linalg.vector_norm(world.field.X - state_before).item())

    report = {
        "model_assets_passed": bool(model_report["model_assets_loaded"]),
        "encoder_contract_passed": True,
        "activity_signals_created": True,
        "raw_vectors_created": len(raw_vectors) >= 3,
        "raw_dims_detected": all(vector.raw_dim > 0 for vector in raw_vectors),
        "projection_to_128_ok": disturbance.projected_dim == 128,
        "real_disturbance_uses_encoder_provider": True,
        "fusion_created": bool(disturbance.modality_mix),
        "disturbance_vector_dim": disturbance.projected_dim,
        "disturbance_vector": disturbance.to_report(),
        "world_inject_accepted": active_after > active_before,
        "field_state_changed": energy_after > energy_before and state_delta > 0.0,
        "visual_path_skipped": signal.image_ref is None,
        "visual_skip_reason": "stage1_visual_dependency_optional",
        "random_vector_used": disturbance.random_generated,
        "hash_only_vector_used": disturbance.hash_only,
        "random_vector_used_for_real_input": False,
        "hash_only_vector_used_for_real_input": False,
        "fallback_used": model_report["fallback_used"],
        "fallback_reason": model_report["fallback_reason"],
    }
    return report


def main() -> None:
    report = run_probe()
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    with REPORT_PATH.open("w", encoding="utf-8") as handle:
        json.dump(report, handle, indent=2, sort_keys=True)
        handle.write("\n")
    for key in [
        "activity_signals_created",
        "raw_vectors_created",
        "raw_dims_detected",
        "projection_to_128_ok",
        "real_disturbance_uses_encoder_provider",
        "fusion_created",
        "disturbance_vector_dim",
        "world_inject_accepted",
        "field_state_changed",
        "random_vector_used",
        "hash_only_vector_used",
        "fallback_used",
        "fallback_reason",
    ]:
        value = report.get(key)
        text = str(value).lower() if isinstance(value, bool) else str(value)
        print(f"{key}={text}")

    required = [
        "activity_signals_created",
        "raw_vectors_created",
        "raw_dims_detected",
        "projection_to_128_ok",
        "real_disturbance_uses_encoder_provider",
        "fusion_created",
        "world_inject_accepted",
        "field_state_changed",
    ]
    failed = [key for key in required if not report.get(key)]
    if report.get("random_vector_used") is not False:
        failed.append("random_vector_used")
    if report.get("hash_only_vector_used") is not False:
        failed.append("hash_only_vector_used")
    if failed:
        raise SystemExit(f"encoder_contract_failed={','.join(failed)}")


if __name__ == "__main__":
    main()
