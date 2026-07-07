from __future__ import annotations

import json
import sys
from pathlib import Path

import torch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core.config import WorldConfig
from latent_world_core.model_assets import (
    LocalTextFeatureEncoder,
    build_model_assets_report,
    load_model_assets,
    load_model_asset_config,
)
from latent_world_core.projection import ProjectionHead


def test_model_assets_config_contains_required_sections() -> None:
    config = load_model_asset_config()
    for key in ["text_encoder", "event_encoder", "time_gap_encoder", "forbidden_real_disturbance_sources"]:
        assert key in config
    assert config["text_encoder"]["project_to_dim"] == 128
    assert "hash_only_vector" in config["forbidden_real_disturbance_sources"]


def test_local_text_fallback_is_not_random_hash_zero_or_empty() -> None:
    vector = LocalTextFeatureEncoder().encode(
        "window title changed after command output",
        source_ref="test:model_assets",
    )
    assert vector.raw_dim > 0
    assert torch.linalg.vector_norm(vector.values).item() > 0.0
    assert vector.random_generated is False
    assert vector.hash_only is False


def test_projection_head_detects_raw_dim_and_normalizes_to_128() -> None:
    result = ProjectionHead(target_dim=128).project(torch.arange(1, 97, dtype=torch.float32))
    assert result.raw_dim == 96
    assert result.projected_dim == 128
    assert result.normalized is True
    assert torch.isclose(torch.linalg.vector_norm(result.z), torch.tensor(1.0), atol=1e-5)
    assert WorldConfig().dim == 128


def test_model_assets_report_contract(tmp_path) -> None:
    registry = load_model_assets()
    path = tmp_path / "model_assets_report.json"
    report = build_model_assets_report(registry, report_path=path)
    loaded = json.loads(path.read_text(encoding="utf-8"))
    assert loaded == report
    assert report["model_assets_loaded"] is True
    assert report["text_raw_dim_detected"] is True
    assert report["text_projection_to_128_ok"] is True
    assert report["event_projection_to_128_ok"] is True
    assert report["random_vector_used_for_real_disturbance"] is False
    assert report["hash_only_vector_used_for_real_disturbance"] is False
