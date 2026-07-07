"""Tests for ColBERTRetriever in retrieval_colbert.py."""
from __future__ import annotations

import tempfile
from unittest import mock

import numpy as np

from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.retrieval_colbert import ColBERTRetriever, RetrievalResult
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


def test_colbert_fallback_returns_scored_results():
    """Given indexed Anchors and an Evidence event, ColBERTRetriever
    (fallback mode) returns RetrievalResult objects with scores in
    descending order.

    Uses the token-overlap fallback so the test runs without a GPU /
    model download.
    """
    anchors = [
        _anchor("A", "mechanical keyboard switch review"),
        _anchor("B", "semantic web ontology design"),
        _anchor("C", "mechanical engineering stress analysis"),
        _anchor("D", "keyboard shortcut reference guide"),
    ]

    with mock.patch(
        "latent_world_core.retrieval_colbert._TRANSFORMERS_AVAILABLE", False
    ):
        retriever = ColBERTRetriever()
        assert not retriever._use_colbert
        retriever.index(anchors)

        evt = _event("mechanical keyboard")
        results = retriever.retrieve(evt, top_k=3)

    assert len(results) <= 3
    assert all(isinstance(r, RetrievalResult) for r in results)
    assert all(r.source == "colbert" for r in results)
    # Results should be in descending score order
    for i in range(len(results) - 1):
        assert results[i].score >= results[i + 1].score
    # "mechanical keyboard" should match anchors containing both terms
    assert results[0].anchor_id == "A"


def test_null_anchor_excluded_from_results():
    """Null Anchor (id='NULL') must never appear in ColBERT retrieval results."""
    anchors = [
        NULL_ANCHOR,
        _anchor("A", "important system notification"),
        _anchor("B", "database backup completed"),
    ]

    with mock.patch(
        "latent_world_core.retrieval_colbert._TRANSFORMERS_AVAILABLE", False
    ):
        retriever = ColBERTRetriever()
        retriever.index(anchors)

        evt = _event("system notification")
        results = retriever.retrieve(evt, top_k=10)

    anchor_ids = [r.anchor_id for r in results]
    assert "NULL" not in anchor_ids
    # The non-null anchor should be found
    assert "A" in anchor_ids


def test_fallback_scoring_when_transformers_unavailable():
    """When transformers is not available, ColBERTRetriever falls back to
    token-overlap scoring and still produces valid results."""
    anchors = [
        _anchor("X", "python data analysis pandas numpy"),
        _anchor("Y", "rust systems programming memory safety"),
        _anchor("Z", "python web framework django flask"),
    ]

    with mock.patch(
        "latent_world_core.retrieval_colbert._TRANSFORMERS_AVAILABLE", False
    ):
        retriever = ColBERTRetriever()
        assert not retriever._use_colbert

        retriever.index(anchors)

        evt = _event("python programming")
        results = retriever.retrieve(evt, top_k=3)

    assert len(results) >= 1
    for r in results:
        assert isinstance(r.score, float)
        assert r.source == "colbert"
        assert r.anchor_id in {"X", "Y", "Z"}


def test_empty_index_returns_empty():
    """Retrieval against an empty index returns no results."""
    with mock.patch(
        "latent_world_core.retrieval_colbert._TRANSFORMERS_AVAILABLE", False
    ):
        retriever = ColBERTRetriever()
        retriever.index([])

        evt = _event("anything at all")
        results = retriever.retrieve(evt, top_k=10)

    assert results == []


def test_index_persistence_save_and_load():
    """ColBERTRetriever can save and load its fallback index from disk."""
    anchors = [
        _anchor("A", "machine learning neural network"),
        _anchor("B", "database query optimization"),
    ]

    with tempfile.TemporaryDirectory() as tmpdir:
        # Index and save
        with mock.patch(
            "latent_world_core.retrieval_colbert._TRANSFORMERS_AVAILABLE", False
        ):
            retriever = ColBERTRetriever(index_path=tmpdir)
            retriever.index(anchors)

            evt = _event("machine learning")
            results_before = retriever.retrieve(evt, top_k=5)

        # Load from disk into a new instance
        with mock.patch(
            "latent_world_core.retrieval_colbert._TRANSFORMERS_AVAILABLE", False
        ):
            loaded = ColBERTRetriever(index_path=tmpdir)
            assert loaded._indexed

            results_after = loaded.retrieve(evt, top_k=5)

        # Both should produce the same ranking
        ids_before = [r.anchor_id for r in results_before]
        ids_after = [r.anchor_id for r in results_after]
        assert ids_before == ids_after


def test_retrieval_result_is_frozen():
    """RetrievalResult dataclass should be immutable."""
    r = RetrievalResult(anchor_id="test", score=1.0)
    try:
        r.anchor_id = "changed"  # type: ignore[misc]
        assert False, "RetrievalResult should be frozen"
    except AttributeError:
        pass


def test_maxsim_score_computation():
    """MaxSim score: sum over query tokens of max cosine similarity
    with any document token."""
    # Two L2-normalised vectors in 2D space
    # Query tokens: [1,0] and [0,1]
    query_emb = np.array([[1.0, 0.0], [0.0, 1.0]])
    # Doc tokens: [1,0] and [0.8, 0.6]
    doc_emb = np.array([[1.0, 0.0], [0.8, 0.6]])
    # L2-normalise doc_emb
    norms = np.linalg.norm(doc_emb, axis=1, keepdims=True)
    doc_emb = doc_emb / norms

    score = ColBERTRetriever._maxsim_score(query_emb, doc_emb)
    # For q0=[1,0]: max(cos(1,0;1,0), cos(1,0;0.8,0.6)) = max(1.0, 0.8) = 1.0
    # For q1=[0,1]: max(cos(0,1;1,0), cos(0,1;0.8,0.6)) = max(0.0, 0.6) = 0.6
    # Total = 1.0 + 0.6 = 1.6
    assert abs(score - 1.6) < 1e-6
