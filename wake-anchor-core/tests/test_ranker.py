from wake_core.context_projection import ContextProjection
from wake_core.null_anchor import NULL_ANCHOR
from wake_core.ranker import RankedAnchor, WakeRanker
from tests.test_retrieval import anchor, event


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
