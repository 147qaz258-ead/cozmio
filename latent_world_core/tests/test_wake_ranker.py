from latent_world_core.context_projection import ContextProjection
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import RankedAnchor, WakeRanker
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


def anchor(anchor_id, text, state="active"):
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=(),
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


def test_null_anchor_wins_when_no_candidate_overlaps():
    evt = event("invoice travel cooking")
    candidates = [anchor("A", "semantic competition"), anchor("B", "mechanical trigger")]
    context = ContextProjection(evt, (evt,), tuple(candidates), ())

    ranked = WakeRanker().rank(evt, context, candidates)

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_matching_anchor_wins_when_overlap_exists():
    evt = event("mechanical trigger returns")
    candidates = [anchor("A", "semantic competition"), anchor("B", "mechanical trigger")]
    context = ContextProjection(evt, (evt,), tuple(candidates), ())

    ranked = WakeRanker().rank(evt, context, candidates)

    assert ranked[0].anchor_id == "B"


def test_ranked_anchor_has_no_numeric_reliability_field():
    forbidden_key = "con" + "fidence"
    fields = set(RankedAnchor.__dataclass_fields__.keys())

    assert "score" not in fields
    assert forbidden_key not in fields
