"""Tests for WakePipeline — end-to-end raw_event -> SurfaceIntent.

Verification:
1. When evidence matches an anchor but no explicit surface decision exists, process_raw_event returns None.
2. When evidence matches no anchor (NULL wins), process_raw_event returns None.
3. create_with_hybrid produces a pipeline that uses HybridRetriever + WakeRanker.
4. Hybrid pipeline produces the same surface/null decisions as baseline for simple cases.
"""
from __future__ import annotations

import sys
from pathlib import Path
from typing import Optional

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
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.wake_core import WakeCore

from latent_world_core.evidence_intake import EvidenceIntake
from latent_world_core.surface_adapter import SurfaceAdapter, SurfaceIntent
from latent_world_core.wake_pipeline import WakePipeline


# ---------------------------------------------------------------------------
# Stubs
# ---------------------------------------------------------------------------

class _NullStore:
    """Minimal store that returns empty results."""

    def query(self, *args: object, **kwargs: object) -> list[object]:
        return []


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


def _make_pipeline_baseline(anchors: list[Anchor]) -> WakePipeline:
    """Create a baseline pipeline using AnchorRetriever + WakeRanker."""
    registry = AnchorRegistry(anchors)
    wake_core = WakeCore(AnchorRetriever(), WakeRanker())
    intake = EvidenceIntake()
    adapter = SurfaceAdapter()
    return WakePipeline(
        wake_core=wake_core,
        evidence_intake=intake,
        surface_adapter=adapter,
        anchor_registry=registry,
        evidence_store=_NullStore(),
        memory_store=_NullStore(),
    )


def _make_pipeline_hybrid(anchors: list[Anchor]) -> WakePipeline:
    """Create a hybrid pipeline using the selected fusion path."""
    registry = AnchorRegistry(anchors)
    return WakePipeline.create_with_hybrid(
        anchor_registry=registry,
        evidence_store=_NullStore(),
        memory_store=_NullStore(),
    )


# ---------------------------------------------------------------------------
# Baseline tests
# ---------------------------------------------------------------------------

def test_pipeline_returns_none_when_anchor_match_is_prepare():
    """A matched anchor produces prepare by default; pipeline does not render."""
    anchors = [_make_anchor("A1", "coding programming")]
    pipeline = _make_pipeline_baseline(anchors)

    raw_event = {
        "id": "evt-001",
        "kind": "ocr_span",
        "text": "coding programming activity detected",
        "window_id": "win-1",
        "bbox": None,
        "captured_at": "2026-07-05T12:00:00+08:00",
    }

    result = pipeline.process_raw_event(raw_event)

    assert result is None


def test_pipeline_returns_none_when_null_wins():
    """When raw event text has no anchor overlap, NULL wins and pipeline returns None."""
    anchors = [_make_anchor("X1", "completely unrelated topic")]
    pipeline = _make_pipeline_baseline(anchors)

    raw_event = {
        "id": "evt-002",
        "kind": "ocr_span",
        "text": "cooking recipe pasta",
        "window_id": "win-2",
        "bbox": None,
        "captured_at": "2026-07-05T12:00:00+08:00",
    }

    result = pipeline.process_raw_event(raw_event)

    assert result is None


def test_pipeline_default_stores_process_ocr_event():
    """Default stores should be safe for direct OCR ingestion."""
    anchors = [_make_anchor("A1", "rule_judge feedback threshold")]
    registry = AnchorRegistry(anchors)
    pipeline = WakePipeline(
        wake_core=WakeCore(AnchorRetriever(), WakeRanker()),
        evidence_intake=EvidenceIntake(),
        surface_adapter=SurfaceAdapter(),
        anchor_registry=registry,
    )

    result = pipeline.process_raw_event({
        "id": "evt-default-store-001",
        "kind": "ocr_span",
        "raw_text": "rule_judge feedback threshold appears in the current plan",
        "source": "screen_memory",
        "captured_at": "2026-07-06T17:30:00+08:00",
        "privacy_level": "local_only",
        "location": {"window_title": "demo"},
    })

    assert result is None


# ---------------------------------------------------------------------------
# Hybrid mode tests
# ---------------------------------------------------------------------------

def test_pipeline_hybrid_returns_none_when_anchor_match_is_prepare():
    """Hybrid pipeline does not render prepare decisions."""
    anchors = [_make_anchor("A1", "coding programming")]
    pipeline = _make_pipeline_hybrid(anchors)

    raw_event = {
        "id": "evt-003",
        "kind": "ocr_span",
        "text": "coding programming activity detected",
        "window_id": "win-1",
        "bbox": None,
        "captured_at": "2026-07-05T12:00:00+08:00",
    }

    result = pipeline.process_raw_event(raw_event)

    assert result is None


def test_pipeline_hybrid_returns_none_when_null_wins():
    """Hybrid fusion pipeline: when evidence has no support, NULL wins."""
    anchors = [_make_anchor("X1", "completely unrelated topic")]
    pipeline = _make_pipeline_hybrid(anchors)

    raw_event = {
        "id": "evt-004",
        "kind": "ocr_span",
        "text": "cooking recipe pasta",
        "window_id": "win-2",
        "bbox": None,
        "captured_at": "2026-07-05T12:00:00+08:00",
    }

    result = pipeline.process_raw_event(raw_event)

    assert result is None


def test_pipeline_create_with_hybrid_uses_hybrid_retriever():
    """create_with_hybrid should configure WakeCore with HybridRetriever."""
    anchors = [_make_anchor("A1", "test anchor")]
    registry = AnchorRegistry(anchors)
    pipeline = WakePipeline.create_with_hybrid(
        anchor_registry=registry,
        evidence_store=_NullStore(),
        memory_store=_NullStore(),
    )

    assert isinstance(pipeline.wake_core.retriever, HybridRetriever)


def test_pipeline_create_with_hybrid_uses_wake_ranker_by_default():
    """create_with_hybrid should default to the selected fusion + WakeRanker path."""
    anchors = [_make_anchor("A1", "test anchor")]
    registry = AnchorRegistry(anchors)
    pipeline = WakePipeline.create_with_hybrid(
        anchor_registry=registry,
        evidence_store=_NullStore(),
        memory_store=_NullStore(),
    )

    assert isinstance(pipeline.wake_core.ranker, WakeRanker)


def test_pipeline_create_with_hybrid_custom_cross_encoder_ranker():
    """create_with_hybrid should still accept an explicit CrossEncoderRanker."""
    anchors = [_make_anchor("A1", "test anchor")]
    registry = AnchorRegistry(anchors)
    ranker = CrossEncoderRanker()
    pipeline = WakePipeline.create_with_hybrid(
        anchor_registry=registry,
        ranker=ranker,
        evidence_store=_NullStore(),
        memory_store=_NullStore(),
    )

    assert isinstance(pipeline.wake_core.ranker, CrossEncoderRanker)


def test_pipeline_create_with_hybrid_custom_ranker():
    """create_with_hybrid should accept a custom ranker."""
    from latent_world_core.ranker_ltr import LTRRanker

    anchors = [_make_anchor("A1", "test anchor")]
    registry = AnchorRegistry(anchors)
    ltr_ranker = LTRRanker()
    pipeline = WakePipeline.create_with_hybrid(
        anchor_registry=registry,
        ranker=ltr_ranker,
        evidence_store=_NullStore(),
        memory_store=_NullStore(),
    )

    assert isinstance(pipeline.wake_core.ranker, LTRRanker)
