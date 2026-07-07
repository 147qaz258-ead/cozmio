from __future__ import annotations

import sys
from pathlib import Path

import torch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.encoding import EncoderProvider, DisturbanceVector, encode_activity_signal, inject_disturbance
from latent_world_core.fusion import FusionStrategy
from latent_world_core.model_assets import load_model_assets
from latent_world_core.probes.encoder_contract import run_probe
from latent_world_core.signals import ActivitySignal


def _signal() -> ActivitySignal:
    return ActivitySignal(
        signal_id="test-signal",
        timestamp="2026-06-11T00:00:00+08:00",
        source_type="test",
        source_ref="test:encoder_contract",
        text="terminal command completed and editor window changed",
        event_type="window_event",
        app_name="Codex",
        window_title="encoder contract",
        time_gap_ms=2500,
    )


def test_encoder_provider_creates_projected_disturbance_vector_contract() -> None:
    provider = EncoderProvider(load_model_assets())
    disturbance = encode_activity_signal(_signal(), provider, FusionStrategy(provider.projection))
    assert isinstance(disturbance, DisturbanceVector)
    assert disturbance.projected_dim == 128
    assert disturbance.random_generated is False
    assert disturbance.hash_only is False
    assert disturbance.source["source_ref"] == "test:encoder_contract"
    assert "provenance" in disturbance.to_report()
    assert set(disturbance.modality_mix).issuperset({"event", "text", "time"})
    assert abs(sum(disturbance.modality_mix.values()) - 1.0) < 1e-6
    assert 0.0 < disturbance.confidence <= 1.0
    assert torch.isclose(torch.linalg.vector_norm(disturbance.z), torch.tensor(1.0), atol=1e-5)


def test_disturbance_injection_helper_changes_world_field() -> None:
    provider = EncoderProvider(load_model_assets())
    disturbance = encode_activity_signal(_signal(), provider)
    world = LatentWorld(WorldConfig())
    energy_before = float(world.field.E.sum().item())
    state_before = world.field.X.clone()
    result = inject_disturbance(world, disturbance)
    assert result.accepted is True
    assert result.real_disturbance is True
    assert result.affected_cells == world.config.injection_width
    assert float(world.field.E.sum().item()) > energy_before
    assert float(torch.linalg.vector_norm(world.field.X - state_before).item()) > 0.0


def test_encoder_contract_probe_report() -> None:
    report = run_probe()
    assert report["activity_signals_created"] is True
    assert report["raw_vectors_created"] is True
    assert report["raw_dims_detected"] is True
    assert report["projection_to_128_ok"] is True
    assert report["real_disturbance_uses_encoder_provider"] is True
    assert report["disturbance_vector_dim"] == 128
    assert report["world_inject_accepted"] is True
    assert report["field_state_changed"] is True
    assert report["random_vector_used"] is False
    assert report["hash_only_vector_used"] is False
