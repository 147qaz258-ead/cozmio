from latent_world_core.models.reranker import CrossEncoderModel, RerankResult
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import RankedAnchor
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


def anchor(anchor_id: str, text: str, state: str = "active") -> Anchor:
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=(),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def event(text: str) -> Evidence:
    return Evidence(
        id="evt_1",
        kind="ocr_span",
        raw_text=text,
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


def _fallback_model() -> CrossEncoderModel:
    """Create a CrossEncoderModel guaranteed to use the heuristic fallback.

    The real model may or may not be available in the test environment.
    By forcing fallback mode we ensure deterministic test results.
    """
    model = CrossEncoderModel()
    model._fallback = True
    model._model = None
    return model


# -- CrossEncoderModel unit tests --


def test_cross_encoder_model_fallback_rerank_returns_results():
    model = _fallback_model()
    assert model.is_fallback is True

    results = model.rerank("mechanical trigger", ["unrelated text", "mechanical trigger fires"])
    assert len(results) == 2
    assert all(isinstance(r, RerankResult) for r in results)
    # The overlapping document should rank first
    assert results[0].text == "mechanical trigger fires"


def test_cross_encoder_model_fallback_empty_documents():
    model = _fallback_model()
    results = model.rerank("query", [])
    assert results == []


def test_rerank_result_fields():
    r = RerankResult(index=0, score=1.5, text="hello")
    assert r.index == 0
    assert r.score == 1.5
    assert r.text == "hello"


# -- CrossEncoderRanker integration tests --


def test_cross_encoder_ranker_outputs_reranked_list():
    """Given an event and candidate anchors, CrossEncoderRanker returns a
    reranked list of RankedAnchor objects."""
    evt = event("mechanical trigger returns")
    candidates = [
        anchor("A", "semantic competition"),
        anchor("B", "mechanical trigger"),
    ]
    ranker = CrossEncoderRanker(cross_encoder_model=_fallback_model())
    ranked = ranker.rerank(evt, candidates)

    assert isinstance(ranked, list)
    assert len(ranked) >= 2  # at least the two candidates + NULL_ANCHOR
    assert all(isinstance(r, RankedAnchor) for r in ranked)
    # Anchor B should rank first (term overlap with event)
    assert ranked[0].anchor_id == "B"


def test_cross_encoder_ranker_null_anchor_wins_when_no_overlap():
    """When no candidate overlaps with the event, NULL_ANCHOR takes rank 1."""
    evt = event("invoice travel cooking")
    candidates = [
        anchor("A", "semantic competition"),
        anchor("B", "mechanical trigger"),
    ]
    ranker = CrossEncoderRanker(cross_encoder_model=_fallback_model())
    ranked = ranker.rerank(evt, candidates)

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_cross_encoder_ranker_ranked_anchor_fields_valid():
    """Every RankedAnchor in the output has valid (non-empty) fields."""
    evt = event("mechanical trigger")
    candidates = [anchor("A", "mechanical trigger fires")]
    ranker = CrossEncoderRanker(cross_encoder_model=_fallback_model())
    ranked = ranker.rerank(evt, candidates)

    for r in ranked:
        assert isinstance(r.anchor_id, str) and r.anchor_id != ""
        assert isinstance(r.rank, int) and r.rank >= 1
        assert isinstance(r.reason_text, str) and r.reason_text != ""


def test_cross_encoder_ranker_accepts_explicit_model():
    """CrossEncoderRanker can be constructed with an explicit CrossEncoderModel."""
    model = _fallback_model()
    ranker = CrossEncoderRanker(cross_encoder_model=model)
    ranked = ranker.rerank(event("test"), [anchor("X", "test text")])
    assert len(ranked) >= 1


def test_cross_encoder_ranker_null_threshold_default_for_fallback():
    """Heuristic fallback uses null_threshold=0 (overlap counts)."""
    model = _fallback_model()
    ranker = CrossEncoderRanker(cross_encoder_model=model)
    assert ranker._null_threshold == 0.0


def test_cross_encoder_ranker_null_threshold_default_for_real_model():
    """Real cross-encoder model uses a calibrated null_threshold > 0."""
    # We can't guarantee a real model is loaded, so test the constructor
    # with an explicit null_threshold instead
    ranker = CrossEncoderRanker(null_threshold=0.5)
    assert ranker._null_threshold == 0.5


def test_cross_encoder_ranker_null_threshold_prevents_always_surface():
    """With a high null_threshold, NULL_ANCHOR wins even when heuristic finds overlap.

    This tests the bug fix: previously, score > 0 meant any heuristic overlap
    prevented NULL_ANCHOR from winning. Now, a configurable null_threshold
    allows NULL_ANCHOR to win when the top score is below the threshold.
    """
    model = _fallback_model()
    # Set a high null_threshold so that overlap=1 is not enough to surface
    ranker = CrossEncoderRanker(cross_encoder_model=model, null_threshold=2.0)

    evt = event("mechanical")
    candidates = [anchor("A", "mechanical")]  # overlap=1, below threshold=2
    ranked = ranker.rerank(evt, candidates)

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_cross_encoder_ranker_null_wins_when_overlap_is_negated():
    """The shared NULL support gate also applies after cross-encoder sorting."""
    model = _fallback_model()
    ranker = CrossEncoderRanker(cross_encoder_model=model)

    evt = event("java001 coffee note says this is not about runtime debugging")
    candidates = [anchor("A", "java001 runtime debugging anchor")]
    ranked = ranker.rerank(evt, candidates)

    assert ranked[0].anchor_id == NULL_ANCHOR.id


def test_cross_encoder_ranker_null_threshold_allows_surface_when_score_exceeds():
    """When top score exceeds null_threshold, the non-null candidate wins."""
    model = _fallback_model()
    ranker = CrossEncoderRanker(cross_encoder_model=model, null_threshold=1.0)

    evt = event("mechanical trigger")
    candidates = [anchor("A", "mechanical trigger")]  # overlap=2, above threshold=1
    ranked = ranker.rerank(evt, candidates)

    assert ranked[0].anchor_id == "A"
