from latent_world_core.anchor import Anchor, AnchorSourceKind, NULL_ANCHOR
from latent_world_core.context_projection import ContextProjection
from latent_world_core.evidence_ext import WakeEvidence
from latent_world_core.ranker import WakeRanker, anchor_support_score, negated_keyword_overlap


def _anchor(anchor_id: str, text: str) -> Anchor:
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=("evt_1",),
        lifecycle_state="active",
        source_kind=AnchorSourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+00:00",
    )


def _event(text: str) -> WakeEvidence:
    return WakeEvidence(
        id="evt_1",
        kind="user_input",
        raw_text=text,
        source="manual",
        captured_at="2026-07-05T00:00:00+00:00",
        location={},
        privacy_level="local_only",
    )


def _context(event: WakeEvidence) -> ContextProjection:
    return ContextProjection(event=event, recent_evidence=(), active_anchors=())


def test_null_anchor_wins_when_no_candidate_overlaps():
    event = _event("alpha")

    ranked = WakeRanker().rank(event, _context(event), [_anchor("A", "beta")])

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_matching_anchor_wins_when_overlap_exists():
    event = _event("alpha")

    ranked = WakeRanker().rank(event, _context(event), [_anchor("A", "alpha beta")])

    assert ranked[0].anchor_id == "A"


def test_null_anchor_wins_when_overlap_is_negated_by_not_about():
    event = _event("java001 coffee note says this is not about runtime debugging")

    ranked = WakeRanker().rank(
        event,
        _context(event),
        [_anchor("A", "java001 runtime debugging anchor")],
    )

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_null_anchor_wins_when_overlap_is_negated_by_no_longer():
    event = _event("not negtopic001 no longer needs the earlier intervention")

    ranked = WakeRanker().rank(
        event,
        _context(event),
        [_anchor("A", "negtopic001 earlier intervention anchor")],
    )

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_not_only_does_not_negate_overlap():
    event = _event("not only alpha but beta")

    ranked = WakeRanker().rank(event, _context(event), [_anchor("A", "alpha beta")])

    assert ranked[0].anchor_id == "A"


def test_negated_keyword_overlap_reduces_support_score():
    event_text = "this is not about runtime debugging"
    anchor_text = "runtime debugging anchor"

    assert negated_keyword_overlap(event_text, anchor_text) == 2
    assert anchor_support_score(event_text, anchor_text) < 1


def test_low_information_note_token_does_not_create_support():
    assert anchor_support_score(
        "java001 coffee note says this is not about runtime debugging",
        "coffeearchive001 personal reading note",
    ) == 0
    assert anchor_support_score(
        "surfacetopic001 evidence arrives with project cue",
        "surfacetopic001 anchored concern",
    ) == 1


def test_ranked_anchor_has_no_score_or_confidence():
    event = _event("alpha")

    ranked = WakeRanker().rank(event, _context(event), [_anchor("A", "alpha")])

    assert not hasattr(ranked[0], "score")
    assert not hasattr(ranked[0], "confidence")


def test_production_mainline_ranker_does_not_emit_keyword_reason():
    event = _event("alpha")

    ranked = WakeRanker(mode="production-mainline").rank(
        event,
        _context(event),
        [_anchor("A", "alpha beta")],
    )

    assert ranked[0].anchor_id == "A"
    assert "关键词重合" not in ranked[0].reason_text
