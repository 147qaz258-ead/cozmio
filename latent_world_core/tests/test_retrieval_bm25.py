"""Tests for BM25Retriever in retrieval_bm25.py."""
from __future__ import annotations

from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.retrieval_bm25 import BM25Retriever, RetrievalResult
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


def _anchor(anchor_id: str, text: str, state: str = "active") -> Anchor:
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=(),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def _event(text: str) -> Evidence:
    return Evidence(
        id="evt_test",
        kind="ocr_span",
        raw_text=text,
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


def test_bm25_retrieval_returns_top_k_results():
    """Given indexed Anchors and an Evidence event, BM25Retriever returns
    top_k RetrievalResult objects sorted by descending score."""
    anchors = [
        _anchor("A", "mechanical keyboard switch review"),
        _anchor("B", "semantic web ontology design"),
        _anchor("C", "mechanical engineering stress analysis"),
        _anchor("D", "keyboard shortcut reference guide"),
    ]
    retriever = BM25Retriever()
    retriever.index(anchors)

    evt = _event("mechanical keyboard")
    results = retriever.retrieve(evt, top_k=3)

    assert len(results) <= 3
    assert all(isinstance(r, RetrievalResult) for r in results)
    # "mechanical keyboard" should match A (both terms) better than others
    assert results[0].anchor_id == "A"
    # Results should be in descending score order
    for i in range(len(results) - 1):
        assert results[i].score >= results[i + 1].score


def test_bm25_scores_are_floats_and_source_is_bm25():
    """BM25 scores must be floats and source must be 'bm25'."""
    anchors = [_anchor("X", "python data analysis")]
    retriever = BM25Retriever()
    retriever.index(anchors)

    evt = _event("python programming")
    results = retriever.retrieve(evt, top_k=5)

    assert len(results) >= 1
    for r in results:
        assert isinstance(r.score, float)
        assert r.source == "bm25"


def test_null_anchor_not_in_results():
    """Null Anchor (id='NULL') must never appear in retrieval results."""
    anchors = [
        NULL_ANCHOR,
        _anchor("A", "important system notification"),
    ]
    retriever = BM25Retriever()
    retriever.index(anchors)

    evt = _event("system notification")
    results = retriever.retrieve(evt, top_k=10)

    anchor_ids = [r.anchor_id for r in results]
    assert "NULL" not in anchor_ids
    # The non-null anchor should be found
    assert "A" in anchor_ids


def test_empty_index_returns_empty():
    """Retrieval against an empty index returns no results."""
    retriever = BM25Retriever()
    retriever.index([])

    evt = _event("anything at all")
    results = retriever.retrieve(evt, top_k=10)

    assert results == []


def test_retrieval_result_is_frozen():
    """RetrievalResult dataclass should be immutable."""
    r = RetrievalResult(anchor_id="test", score=1.0)
    try:
        r.anchor_id = "changed"  # type: ignore[misc]
        assert False, "RetrievalResult should be frozen"
    except AttributeError:
        pass
