from __future__ import annotations

import json
from pathlib import Path

import pytest

from latent_world_core.anchor_registry_io import load_anchor_registry
from latent_world_core.shadow_profiles import (
    RAW_OCR_MAINLINE,
    WAKE_ARENA_REPLAY,
    resolve_shadow_source,
)
from latent_world_core.wake_anchor import LifecycleState, SourceKind


def test_raw_ocr_mainline_rejects_samples(tmp_path: Path) -> None:
    evidence = _write_evidence(tmp_path)

    with pytest.raises(ValueError, match="must not load Wake Arena samples"):
        resolve_shadow_source(
            profile="mainline",
            data_mode=RAW_OCR_MAINLINE,
            evidence_path=evidence,
            output_dir=tmp_path,
            samples_path=tmp_path / "wake_arena_samples.jsonl",
            anchor_registry_path=None,
        )


def test_raw_ocr_mainline_uses_no_sample_default(tmp_path: Path) -> None:
    evidence = _write_evidence(tmp_path)

    config = resolve_shadow_source(
        profile="mainline",
        data_mode=RAW_OCR_MAINLINE,
        evidence_path=evidence,
        output_dir=tmp_path,
        samples_path=None,
        anchor_registry_path=None,
    )

    assert config.source_kind == "raw_ocr_export"
    assert config.samples_path is None
    assert config.replay_samples_allowed is False


def test_raw_ocr_mainline_rejects_empty_evidence(tmp_path: Path) -> None:
    evidence = tmp_path / "raw_ocr_export.jsonl"
    evidence.write_text("", encoding="utf-8")

    with pytest.raises(ValueError, match="raw OCR evidence is empty"):
        resolve_shadow_source(
            profile="mainline",
            data_mode=RAW_OCR_MAINLINE,
            evidence_path=evidence,
            output_dir=tmp_path,
            samples_path=None,
            anchor_registry_path=None,
        )


def test_wake_arena_replay_requires_samples(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="requires --samples"):
        resolve_shadow_source(
            profile="mainline",
            data_mode=WAKE_ARENA_REPLAY,
            evidence_path=tmp_path / "missing.jsonl",
            output_dir=tmp_path,
            samples_path=None,
            anchor_registry_path=None,
        )


def test_samples_require_explicit_wake_arena_replay_even_outside_mainline(tmp_path: Path) -> None:
    with pytest.raises(ValueError, match="require --data-mode wake-arena-replay"):
        resolve_shadow_source(
            profile=None,
            data_mode=RAW_OCR_MAINLINE,
            evidence_path=tmp_path / "evidence.jsonl",
            output_dir=tmp_path,
            samples_path=tmp_path / "wake_arena_samples.jsonl",
            anchor_registry_path=None,
        )


def test_non_mainline_wake_arena_replay_allows_samples(tmp_path: Path) -> None:
    samples = tmp_path / "wake_arena_samples.jsonl"

    config = resolve_shadow_source(
        profile=None,
        data_mode=WAKE_ARENA_REPLAY,
        evidence_path=tmp_path / "evidence.jsonl",
        output_dir=tmp_path,
        samples_path=samples,
        anchor_registry_path=None,
    )

    assert config.source_kind == "wake_arena_replay"
    assert config.samples_path == samples
    assert config.replay_samples_allowed is True


def test_raw_ocr_registry_rejects_wake_arena_anchor_ids(tmp_path: Path) -> None:
    registry_path = tmp_path / "anchors.jsonl"
    registry_path.write_text(
        json.dumps(
            {
                "id": "wa_capability_001:A",
                "kind": "principle",
                "text": "sample anchor",
                "evidence_refs": ["wa_capability_001:event"],
                "lifecycle_state": LifecycleState.ACTIVE.value,
                "source_kind": SourceKind.CONVERSATION_DERIVED.value,
                "created_at": "2026-07-05T00:00:00+00:00",
            },
            ensure_ascii=False,
        )
        + "\n",
        encoding="utf-8",
    )

    with pytest.raises(ValueError, match="Wake Arena anchor id"):
        load_anchor_registry(registry_path, source_kind="raw_ocr_export")


def _write_evidence(tmp_path: Path) -> Path:
    evidence = tmp_path / "raw_ocr_export.jsonl"
    evidence.write_text('{"id":"evt-1","raw_text":"screen text"}\n', encoding="utf-8")
    return evidence
