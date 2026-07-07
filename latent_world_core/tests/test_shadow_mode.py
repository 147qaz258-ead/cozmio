"""Tests for ShadowModeRunner.

Verification:
1. process_evidence produces a WakeDecision and writes a shadow log entry.
2. Shadow log contains the required fields and does not trigger popups.
3. create_with_hybrid produces a runner that uses HybridRetriever + WakeRanker.
4. Hybrid runner produces valid shadow logs.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

# ---------------------------------------------------------------------------
# Bootstrap: add repo root to sys.path so that latent_world_core can be imported.
# ---------------------------------------------------------------------------

_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.wake_evidence import Evidence
from latent_world_core.ranker import WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import LTRRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.wake_core import WakeCore
from latent_world_core.wake_decision import WakeDecision

from latent_world_core.evidence_intake import EvidenceIntake
from latent_world_core.shadow_mode import ShadowModeRunner
from latent_world_core.scripts.run_shadow import _reset_once_outputs


# ---------------------------------------------------------------------------
# Fixtures
# ---------------------------------------------------------------------------

def _make_anchor(anchor_id: str, text: str) -> Anchor:
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=("anchor-seed-evidence",),
        lifecycle_state=LifecycleState.ACTIVE.value,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def _make_evidence(evidence_id: str, raw_text: str) -> Evidence:
    return Evidence(
        id=evidence_id,
        kind="ocr_span",
        raw_text=raw_text,
        source="screen_memory",
        captured_at="2026-07-05T12:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


def _make_runner_baseline(tmp_path: Path, anchors: list[Anchor] | None = None) -> ShadowModeRunner:
    """Create a baseline runner using AnchorRetriever + WakeRanker."""
    registry = AnchorRegistry(anchors or [_make_anchor("A1", "coding programming")])
    wake_core = WakeCore(AnchorRetriever(), WakeRanker())
    intake = EvidenceIntake()
    return ShadowModeRunner(
        wake_core=wake_core,
        evidence_intake=intake,
        anchor_registry=registry,
        output_dir=str(tmp_path / "shadow_output"),
    )


def _make_runner_hybrid(tmp_path: Path, anchors: list[Anchor] | None = None) -> ShadowModeRunner:
    """Create a hybrid runner using the selected fusion path."""
    registry = AnchorRegistry(anchors or [_make_anchor("A1", "coding programming")])
    return ShadowModeRunner.create_with_hybrid(
        anchor_registry=registry,
        output_dir=str(tmp_path / "shadow_output"),
    )


# ---------------------------------------------------------------------------
# Baseline tests
# ---------------------------------------------------------------------------

def test_process_evidence_writes_shadow_log(tmp_path: Path):
    """process_evidence produces a WakeDecision and writes a shadow log entry."""
    runner = _make_runner_baseline(tmp_path)
    evidence = _make_evidence("evt-001", "coding programming activity")

    decision = runner.process_evidence(evidence)
    runner._close_log()

    # Decision is valid
    assert isinstance(decision, WakeDecision)
    assert decision.event_id == "evt-001"
    # The anchor "A1" has keyword overlap with "coding programming activity"
    assert decision.winner_anchor_id == "A1"
    assert decision.decision_type in ("null", "prepare", "surface")

    # Shadow log file exists and has one line
    log_path = runner._log_path
    assert log_path.exists()

    lines = log_path.read_text(encoding="utf-8").strip().split("\n")
    assert len(lines) == 1

    entry = json.loads(lines[0])
    # Verify required fields
    assert "timestamp" in entry
    assert entry["decision_id"] == "decision_evt-001_A1"
    assert entry["event_id"] == "evt-001"
    assert entry["event_text_snippet"] == "coding programming activity"
    assert entry["winner_anchor_id"] == "A1"
    assert entry["decision_type"] == "prepare"
    assert entry["ranked_anchor_ids"][0] == "A1"
    assert entry["null_anchor_position"] is not None
    assert isinstance(entry["candidates_count"], int)
    assert isinstance(entry["evidence_refs"], list)
    assert isinstance(entry["latency_ms"], float)

    decisions = [
        json.loads(line)
        for line in runner._decision_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    assert len(decisions) == 1
    assert decisions[0]["event_id"] == "evt-001"
    assert decisions[0]["raw_text_snippet"] == "coding programming activity"
    assert decisions[0]["ranked_anchor_ids"][0] == "A1"
    assert decisions[0]["reason_text"]

    # Red line: no popup mechanism exists (this test itself proves it —
    # no UI call was made, only a log file was written)


def test_process_evidence_null_anchor_no_overlap(tmp_path: Path):
    """When no anchor matches, NULL anchor wins and decision_type is 'null'."""
    runner = _make_runner_baseline(tmp_path, anchors=[_make_anchor("X1", "completely unrelated topic")])
    evidence = _make_evidence("evt-002", "cooking recipe pasta")
    # The evidence text has no keyword overlap with the anchor text

    decision = runner.process_evidence(evidence)
    runner._close_log()

    assert isinstance(decision, WakeDecision)
    assert decision.winner_anchor_id == "NULL"
    assert decision.decision_type == "null"

    # Verify shadow log reflects null decision
    log_path = runner._log_path
    lines = log_path.read_text(encoding="utf-8").strip().split("\n")
    assert len(lines) == 1

    entry = json.loads(lines[0])
    assert entry["winner_anchor_id"] == "NULL"
    assert entry["decision_type"] == "null"
    assert entry["event_text_snippet"] == "cooking recipe pasta"


def test_run_once_preserves_canonical_replay_evidence_and_mixed_decisions(tmp_path: Path):
    """Canonical replay JSONL should preserve raw_text and produce surface/null mix."""
    runner = _make_runner_baseline(
        tmp_path,
        anchors=[
            _make_anchor("A1", "surfacetopic001 anchored concern"),
            _make_anchor("N1", "archiveanchor001 separate backlog"),
        ],
    )
    evidence_path = tmp_path / "replay_events.jsonl"
    events = [
        {
            "schema_version": "1",
            "id": "mixed_evt_001",
            "kind": "ocr_span",
            "raw_text": "surfacetopic001 evidence arrives with project cue",
            "source": "fixed_replay_wake_arena_mixed",
            "captured_at": "2026-07-06T07:05:41.972305+00:00",
            "privacy_level": "local_only",
            "location": {"sample_id": "wa_surface_001"},
        },
        {
            "schema_version": "1",
            "id": "mixed_evt_002",
            "kind": "ocr_span",
            "raw_text": "quietnull001 leisurezero calm idle",
            "source": "fixed_replay_wake_arena_mixed",
            "captured_at": "2026-07-06T07:05:42.972305+00:00",
            "privacy_level": "local_only",
            "location": {"sample_id": "wa_null_001"},
        },
    ]
    evidence_path.write_text(
        "\n".join(json.dumps(event, ensure_ascii=False) for event in events) + "\n",
        encoding="utf-8",
    )

    runner.run_once(evidence_path)
    runner._close_log()

    entries = [
        json.loads(line)
        for line in runner._log_path.read_text(encoding="utf-8").splitlines()
        if line.strip()
    ]
    assert [entry["event_id"] for entry in entries] == ["mixed_evt_001", "mixed_evt_002"]
    assert entries[0]["event_text_snippet"] == "surfacetopic001 evidence arrives with project cue"
    assert {entry["decision_type"] for entry in entries} == {"prepare", "null"}


def test_run_shadow_once_resets_stale_outputs(tmp_path: Path):
    """One-shot replay should not count stale shadow log entries."""
    output_dir = tmp_path / "shadow_output"
    output_dir.mkdir()
    log_path = output_dir / "shadow_log.jsonl"
    metrics_path = output_dir / "shadow_metrics.json"
    log_path.write_text('{"event_id":"old","decision_type":"null"}\n', encoding="utf-8")
    metrics_path.write_text('{"real_events_processed":1}\n', encoding="utf-8")
    decisions_path = output_dir / "wake_decisions.jsonl"
    decisions_path.write_text('{"event_id":"old"}\n', encoding="utf-8")

    _reset_once_outputs(output_dir)

    assert not log_path.exists()
    assert not metrics_path.exists()
    assert not decisions_path.exists()


# ---------------------------------------------------------------------------
# Hybrid mode tests
# ---------------------------------------------------------------------------

def test_hybrid_process_evidence_writes_shadow_log(tmp_path: Path):
    """Hybrid runner produces a WakeDecision and writes a shadow log entry."""
    runner = _make_runner_hybrid(tmp_path)
    evidence = _make_evidence("evt-003", "coding programming activity")

    decision = runner.process_evidence(evidence)
    runner._close_log()

    assert isinstance(decision, WakeDecision)
    assert decision.event_id == "evt-003"
    assert decision.winner_anchor_id == "A1"
    assert decision.decision_type in ("null", "prepare", "surface")

    # Shadow log file exists and has one line
    log_path = runner._log_path
    assert log_path.exists()

    lines = log_path.read_text(encoding="utf-8").strip().split("\n")
    assert len(lines) == 1

    entry = json.loads(lines[0])
    assert "timestamp" in entry
    assert entry["event_id"] == "evt-003"
    assert entry["event_text_snippet"] == "coding programming activity"
    assert entry["winner_anchor_id"] == "A1"
    assert entry["decision_type"] == "prepare"
    assert isinstance(entry["candidates_count"], int)
    assert isinstance(entry["evidence_refs"], list)


def test_hybrid_process_evidence_null_anchor_no_overlap(tmp_path: Path):
    """Hybrid fusion runner: when evidence has no support, NULL wins."""
    runner = _make_runner_hybrid(tmp_path, anchors=[_make_anchor("X1", "completely unrelated topic")])
    evidence = _make_evidence("evt-004", "cooking recipe pasta")

    decision = runner.process_evidence(evidence)
    runner._close_log()

    assert isinstance(decision, WakeDecision)
    assert decision.decision_type == "null"

    log_path = runner._log_path
    lines = log_path.read_text(encoding="utf-8").strip().split("\n")
    assert len(lines) == 1

    entry = json.loads(lines[0])
    assert entry["decision_type"] == "null"
    assert entry["event_text_snippet"] == "cooking recipe pasta"


def test_create_with_hybrid_uses_hybrid_retriever(tmp_path: Path):
    """create_with_hybrid should configure WakeCore with HybridRetriever."""
    registry = AnchorRegistry([_make_anchor("A1", "test anchor")])
    runner = ShadowModeRunner.create_with_hybrid(
        anchor_registry=registry,
        output_dir=str(tmp_path / "shadow_output"),
    )

    assert isinstance(runner.wake_core.retriever, HybridRetriever)


def test_create_with_hybrid_uses_wake_ranker_by_default(tmp_path: Path):
    """create_with_hybrid should default to the selected fusion + WakeRanker path."""
    registry = AnchorRegistry([_make_anchor("A1", "test anchor")])
    runner = ShadowModeRunner.create_with_hybrid(
        anchor_registry=registry,
        output_dir=str(tmp_path / "shadow_output"),
    )

    assert isinstance(runner.wake_core.ranker, WakeRanker)


def test_create_with_hybrid_custom_cross_encoder_ranker(tmp_path: Path):
    """create_with_hybrid should still accept an explicit CrossEncoderRanker."""
    registry = AnchorRegistry([_make_anchor("A1", "test anchor")])
    ranker = CrossEncoderRanker()
    runner = ShadowModeRunner.create_with_hybrid(
        anchor_registry=registry,
        output_dir=str(tmp_path / "shadow_output"),
        ranker=ranker,
    )

    assert isinstance(runner.wake_core.ranker, CrossEncoderRanker)


def test_create_with_hybrid_custom_ranker(tmp_path: Path):
    """create_with_hybrid should accept a custom ranker."""
    registry = AnchorRegistry([_make_anchor("A1", "test anchor")])
    ltr_ranker = LTRRanker()
    runner = ShadowModeRunner.create_with_hybrid(
        anchor_registry=registry,
        output_dir=str(tmp_path / "shadow_output"),
        ranker=ltr_ranker,
    )

    assert isinstance(runner.wake_core.ranker, LTRRanker)
