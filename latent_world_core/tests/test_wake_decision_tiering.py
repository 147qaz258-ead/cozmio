from __future__ import annotations

import pytest

from latent_world_core.ranker import RankedAnchor
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.wake_decision import DecisionType, build_wake_decision
from latent_world_core.wake_evidence import Evidence


def test_null_winner_produces_null_decision() -> None:
    event = _event()
    winner = RankedAnchor(anchor_id="NULL", rank=1, reason_text="Null Anchor wins.")

    decision = build_wake_decision(event, winner, [winner])

    assert decision.decision_type == "null"


def test_missing_non_null_anchor_produces_prepare() -> None:
    event = _event()
    winner = RankedAnchor(anchor_id="A1", rank=1, reason_text="candidate only")

    decision = build_wake_decision(event, winner, [winner], winner_anchor=None)

    assert decision.decision_type == "prepare"


def test_proposed_anchor_produces_prepare() -> None:
    event = _event()
    winner = RankedAnchor(anchor_id="A1", rank=1, reason_text="candidate only")

    decision = build_wake_decision(event, winner, [winner], winner_anchor=_anchor("proposed"))

    assert decision.decision_type == "prepare"


def test_active_anchor_without_explicit_surface_stays_prepare() -> None:
    event = _event()
    winner = RankedAnchor(anchor_id="A1", rank=1, reason_text="active anchor wins")

    decision = build_wake_decision(event, winner, [winner], winner_anchor=_anchor("active"))

    assert decision.decision_type == "prepare"


def test_active_anchor_can_surface_only_when_explicit() -> None:
    event = _event()
    winner = RankedAnchor(anchor_id="A1", rank=1, reason_text="active anchor wins")

    decision = build_wake_decision(
        event,
        winner,
        [winner],
        winner_anchor=_anchor("active"),
        decision_type=DecisionType.SURFACE,
    )

    assert decision.decision_type == "surface"


def test_null_winner_cannot_be_forced_to_surface() -> None:
    event = _event()
    winner = RankedAnchor(anchor_id="NULL", rank=1, reason_text="Null Anchor wins.")

    with pytest.raises(ValueError, match="Null Anchor winner"):
        build_wake_decision(
            event,
            winner,
            [winner],
            decision_type=DecisionType.SURFACE,
        )


def _event() -> Evidence:
    return Evidence(
        id="evt-1",
        kind="ocr_span",
        raw_text="screen text",
        source="screen_memory",
        captured_at="2026-07-07T00:00:00+00:00",
        location={},
        privacy_level="local_only",
    )


def _anchor(state: str) -> Anchor:
    return Anchor(
        id="A1",
        kind="principle",
        text="screen text",
        evidence_refs=("evt-1",),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+00:00",
    )
