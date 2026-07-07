from latent_world_core.ranker import RankedAnchor
from latent_world_core.wake_decision import WakeDecision, build_wake_decision, validate_schema_dict
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


def anchor(anchor_id, text, state="active"):
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=("evt_1",),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def event(text):
    return Evidence(
        id="evt_1",
        kind="ocr_span",
        raw_text=text,
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


def test_build_wake_decision_for_non_null_winner():
    evt = event("mechanical trigger returns")
    winner = RankedAnchor(anchor_id="A", rank=1, reason_text="reason")
    ranked = [winner, RankedAnchor(anchor_id="NULL", rank=2, reason_text="none")]

    decision = build_wake_decision(evt, winner, ranked, winner_anchor=anchor("A", "mechanical"))

    assert decision.winner_anchor_id == "A"
    assert decision.decision_type == "prepare"
    assert decision.ranked_anchor_ids == ("A", "NULL")


def test_build_wake_decision_for_explicit_surface():
    evt = event("mechanical trigger returns")
    winner = RankedAnchor(anchor_id="A", rank=1, reason_text="reason")
    ranked = [winner, RankedAnchor(anchor_id="NULL", rank=2, reason_text="none")]

    decision = build_wake_decision(
        evt,
        winner,
        ranked,
        winner_anchor=anchor("A", "mechanical"),
        decision_type="surface",
    )

    assert decision.winner_anchor_id == "A"
    assert decision.decision_type == "surface"


def test_build_wake_decision_for_null_winner():
    evt = event("unrelated")
    winner = RankedAnchor(anchor_id="NULL", rank=1, reason_text="no match")

    decision = build_wake_decision(evt, winner, [winner])

    assert decision.winner_anchor_id == "NULL"
    assert decision.decision_type == "null"


def test_wake_decision_schema_rejects_forbidden_field():
    forbidden_key = "con" + "fidence"
    data = WakeDecision(
        id="D",
        kind="wake_decision",
        event_id="evt",
        winner_anchor_id="A",
        decision_type="surface",
        ranked_anchor_ids=("A",),
        evidence_refs=("evt",),
        reason_text="reason",
        decided_at="2026-07-05T00:00:00+08:00",
    ).to_dict()
    data[forbidden_key] = 1

    validation = validate_schema_dict(data)

    assert validation.forbidden_fields == 1
