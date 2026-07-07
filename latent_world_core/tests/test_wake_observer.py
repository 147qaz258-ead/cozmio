from __future__ import annotations

from pathlib import Path
import sys

_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_evidence import Evidence
from latent_world_core.wake_observer import build_wake_observation, wake_observer_metrics


def _evidence() -> Evidence:
    return Evidence(
        id="evt-001",
        kind="ocr_span",
        raw_text="alpha beta gamma",
        source="screen_memory",
        captured_at="2026-07-06T00:00:00+00:00",
        location={},
        privacy_level="local_only",
    )


def _registry() -> AnchorRegistry:
    return AnchorRegistry([
        Anchor(
            id="A1",
            kind="principle",
            text="alpha beta",
            evidence_refs=("evt-001",),
            lifecycle_state=LifecycleState.ACTIVE.value,
            source_kind=SourceKind.CONVERSATION_DERIVED.value,
            created_at="2026-07-06T00:00:00+00:00",
        )
    ])


def test_build_wake_observation_contains_monitor_fields() -> None:
    decision = WakeDecision(
        id="decision_evt-001_A1",
        kind="wake_decision",
        event_id="evt-001",
        winner_anchor_id="A1",
        decision_type="surface",
        ranked_anchor_ids=("A1", "NULL"),
        evidence_refs=("evt-001", "A1"),
        reason_text="事件文本与该锚点文本存在关键词重合。",
        decided_at="2026-07-06T00:00:00+00:00",
    )

    record = build_wake_observation(decision, _evidence(), _registry())

    assert record.event_id == "evt-001"
    assert record.winner_anchor_id == "A1"
    assert record.decision_type == "surface"
    assert record.ranked_anchor_ids == ["A1", "NULL"]
    assert record.null_anchor_position == 2
    assert record.reason_text
    assert record.surface_message


def test_wake_observer_metrics_counts_missing_fields() -> None:
    metrics = wake_observer_metrics([
        {
            "event_id": "evt-001",
            "decision_type": "surface",
            "winner_anchor_id": "A1",
            "ranked_anchor_ids": ["A1", "NULL"],
            "reason_text": "ok",
        },
        {
            "event_id": "evt-002",
            "decision_type": "null",
            "winner_anchor_id": "NULL",
            "ranked_anchor_ids": [],
            "reason_text": "",
            "surface_message": None,
        },
    ])

    assert metrics["records"] == 2
    assert metrics["records_without_ranked_ids"] == 1
    assert metrics["records_without_reason"] == 1
    assert metrics["null_visible_interruptions"] == 0
