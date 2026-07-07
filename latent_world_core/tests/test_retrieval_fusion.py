"""Tests for ReciprocalRankFusion, WeightedFusion, and HybridRetriever."""
from __future__ import annotations

from typing import List
from unittest.mock import MagicMock

import pytest

from latent_world_core.retrieval_fusion import (
    ReciprocalRankFusion,
    RetrievalResult,
    WeightedFusion,
)
from latent_world_core.retrieval import HybridRetriever
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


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


# ---------------------------------------------------------------------------
# ReciprocalRankFusion tests
# ---------------------------------------------------------------------------


class TestReciprocalRankFusion:
    def test_fuse_two_retrievers_correct_rrf_scores(self) -> None:
        """Two retrieval result lists are fused correctly via RRF.

        With k=60:
          - Doc A: rank 1 in bm25 => 1/(60+1) = 0.01639, rank 2 in dense => 1/(60+2) = 0.01613
            total = 0.03252
          - Doc B: rank 2 in bm25 => 1/(60+2) = 0.01613, rank 1 in dense => 1/(60+1) = 0.01639
            total = 0.03252
          - Doc C: rank 3 in bm25 => 1/(60+3) = 0.01587, not in dense
            total = 0.01587
          - Doc D: not in bm25, rank 3 in dense => 1/(60+3) = 0.01587
            total = 0.01587

        A and B should tie at the top, C and D should tie below them.
        """
        bm25_results = [
            RetrievalResult(anchor_id="A", score=10.0, source="bm25"),
            RetrievalResult(anchor_id="B", score=8.0, source="bm25"),
            RetrievalResult(anchor_id="C", score=5.0, source="bm25"),
        ]
        dense_results = [
            RetrievalResult(anchor_id="B", score=0.95, source="dense"),
            RetrievalResult(anchor_id="A", score=0.90, source="dense"),
            RetrievalResult(anchor_id="D", score=0.80, source="dense"),
        ]

        fuser = ReciprocalRankFusion()
        fused = fuser.fuse({"bm25": bm25_results, "dense": dense_results}, k=60)

        # All four documents should appear
        fused_ids = [r.anchor_id for r in fused]
        assert set(fused_ids) == {"A", "B", "C", "D"}

        # A and B should be at the top (both appear in both retrievers)
        top_ids = set(fused_ids[:2])
        assert top_ids == {"A", "B"}

        # C and D should be below (appear in only one retriever)
        bottom_ids = set(fused_ids[2:])
        assert bottom_ids == {"C", "D"}

        # All results should have source="rrf"
        for r in fused:
            assert r.source == "rrf"

        # Scores should be descending
        for i in range(len(fused) - 1):
            assert fused[i].score >= fused[i + 1].score

    def test_fuse_top_k_includes_top_from_both_paths(self) -> None:
        """Top results from both retrieval paths appear in the fused output.

        Even if a document is only in one retriever's top results, it should
        still appear in the fused list (breadth over narrowness).
        """
        bm25_results = [
            RetrievalResult(anchor_id="X1", score=10.0, source="bm25"),
            RetrievalResult(anchor_id="X2", score=9.0, source="bm25"),
            RetrievalResult(anchor_id="X3", score=8.0, source="bm25"),
        ]
        dense_results = [
            RetrievalResult(anchor_id="Y1", score=0.99, source="dense"),
            RetrievalResult(anchor_id="Y2", score=0.95, source="dense"),
            RetrievalResult(anchor_id="Y3", score=0.90, source="dense"),
        ]

        fuser = ReciprocalRankFusion()
        fused = fuser.fuse({"bm25": bm25_results, "dense": dense_results})

        fused_ids = set(r.anchor_id for r in fused)
        # All documents from both paths should be present
        assert "X1" in fused_ids
        assert "X2" in fused_ids
        assert "X3" in fused_ids
        assert "Y1" in fused_ids
        assert "Y2" in fused_ids
        assert "Y3" in fused_ids

    def test_fuse_empty_inputs(self) -> None:
        """Fusing empty result lists returns an empty list."""
        fuser = ReciprocalRankFusion()
        fused = fuser.fuse({"bm25": [], "dense": []})
        assert fused == []

    def test_fuse_single_retriever(self) -> None:
        """Fusion with a single retriever preserves rank order."""
        results = [
            RetrievalResult(anchor_id="A", score=10.0, source="bm25"),
            RetrievalResult(anchor_id="B", score=5.0, source="bm25"),
            RetrievalResult(anchor_id="C", score=1.0, source="bm25"),
        ]
        fuser = ReciprocalRankFusion()
        fused = fuser.fuse({"bm25": results}, k=60)

        assert [r.anchor_id for r in fused] == ["A", "B", "C"]
        # Verify RRF scores: 1/(60+1), 1/(60+2), 1/(60+3)
        assert abs(fused[0].score - 1.0 / 61) < 1e-9
        assert abs(fused[1].score - 1.0 / 62) < 1e-9
        assert abs(fused[2].score - 1.0 / 63) < 1e-9

    def test_fuse_custom_k(self) -> None:
        """Custom k parameter changes the RRF score values."""
        results = [
            RetrievalResult(anchor_id="A", score=10.0, source="bm25"),
        ]
        fuser = ReciprocalRankFusion()
        fused_k1 = fuser.fuse({"bm25": results}, k=1)
        fused_k100 = fuser.fuse({"bm25": results}, k=100)

        # With k=1: score = 1/(1+1) = 0.5
        assert abs(fused_k1[0].score - 0.5) < 1e-9
        # With k=100: score = 1/(100+1) = ~0.0099
        assert abs(fused_k100[0].score - 1.0 / 101) < 1e-9

    def test_fuse_four_retrievers_includes_all_sources(self) -> None:
        """Four retrieval result lists (bm25, dense, sparse, colbert) are fused correctly."""
        bm25_results = [
            RetrievalResult(anchor_id="A", score=10.0, source="bm25"),
            RetrievalResult(anchor_id="B", score=8.0, source="bm25"),
        ]
        dense_results = [
            RetrievalResult(anchor_id="B", score=0.95, source="dense"),
            RetrievalResult(anchor_id="C", score=0.90, source="dense"),
        ]
        sparse_results = [
            RetrievalResult(anchor_id="A", score=5.0, source="sparse"),
            RetrievalResult(anchor_id="D", score=3.0, source="sparse"),
        ]
        colbert_results = [
            RetrievalResult(anchor_id="C", score=2.5, source="colbert"),
            RetrievalResult(anchor_id="D", score=2.0, source="colbert"),
        ]

        fuser = ReciprocalRankFusion()
        fused = fuser.fuse({
            "bm25": bm25_results,
            "dense": dense_results,
            "sparse": sparse_results,
            "colbert": colbert_results,
        })

        # All four documents should appear
        fused_ids = [r.anchor_id for r in fused]
        assert set(fused_ids) == {"A", "B", "C", "D"}

        # A appears in bm25 + sparse (2 paths) => should rank highest
        assert fused[0].anchor_id == "A"

        # All results should have source="rrf"
        for r in fused:
            assert r.source == "rrf"

        # Scores should be descending
        for i in range(len(fused) - 1):
            assert fused[i].score >= fused[i + 1].score


# ---------------------------------------------------------------------------
# WeightedFusion tests
# ---------------------------------------------------------------------------


class TestWeightedFusion:
    def test_weighted_fusion_basic(self) -> None:
        """Weighted fusion combines normalized scores with weights."""
        bm25_results = [
            RetrievalResult(anchor_id="A", score=10.0, source="bm25"),
            RetrievalResult(anchor_id="B", score=5.0, source="bm25"),
        ]
        dense_results = [
            RetrievalResult(anchor_id="A", score=0.9, source="dense"),
            RetrievalResult(anchor_id="B", score=0.8, source="dense"),
        ]

        fuser = WeightedFusion()
        fused = fuser.fuse(
            {"bm25": bm25_results, "dense": dense_results},
            weights={"bm25": 0.7, "dense": 0.3},
        )

        fused_ids = [r.anchor_id for r in fused]
        assert "A" in fused_ids
        assert "B" in fused_ids
        # A should rank higher (higher scores in both retrievers)
        assert fused_ids[0] == "A"
        for r in fused:
            assert r.source == "weighted"

    def test_weighted_fusion_empty(self) -> None:
        """Weighted fusion with empty inputs returns empty list."""
        fuser = WeightedFusion()
        fused = fuser.fuse({"bm25": [], "dense": []}, weights={"bm25": 0.5, "dense": 0.5})
        assert fused == []


# ---------------------------------------------------------------------------
# HybridRetriever tests
# ---------------------------------------------------------------------------


class TestHybridRetriever:
    def test_hybrid_retriever_end_to_end(self) -> None:
        """HybridRetriever indexes anchors and retrieves via BM25+Dense+RRF.

        Uses mock retrievers to avoid external dependencies (bm25s, faiss).
        """
        anchors = [
            _anchor("A", "mechanical keyboard switch review"),
            _anchor("B", "semantic web ontology design"),
            _anchor("C", "mechanical engineering stress analysis"),
            _anchor("D", "keyboard shortcut reference guide"),
        ]

        # Mock BM25 retriever
        mock_bm25 = MagicMock()
        mock_bm25.retrieve.return_value = [
            MagicMock(anchor_id="A", score=10.0, source="bm25"),
            MagicMock(anchor_id="D", score=8.0, source="bm25"),
            MagicMock(anchor_id="C", score=5.0, source="bm25"),
        ]

        # Mock Dense retriever
        mock_dense = MagicMock()
        mock_dense.retrieve.return_value = [
            MagicMock(anchor_id="B", score=0.95, source="dense"),
            MagicMock(anchor_id="A", score=0.90, source="dense"),
            MagicMock(anchor_id="C", score=0.80, source="dense"),
        ]

        fuser = ReciprocalRankFusion()
        hybrid = HybridRetriever(
            bm25_retriever=mock_bm25,
            dense_retriever=mock_dense,
            fuser=fuser,
            top_k_per_retriever=20,
        )
        hybrid.index(anchors)

        # Verify index was called on both retrievers
        mock_bm25.index.assert_called_once_with(anchors)
        mock_dense.index.assert_called_once_with(anchors)

        evt = _event("mechanical keyboard")
        results = hybrid.retrieve(evt, top_k=4)

        # Should return Anchor objects
        assert all(isinstance(r, Anchor) for r in results)
        # A appears in both retrievers so should rank highest
        assert len(results) > 0
        assert results[0].id == "A"
        # All four anchors should be present (breadth over narrowness)
        result_ids = set(r.id for r in results)
        assert result_ids == {"A", "B", "C", "D"}

    def test_hybrid_retriever_top_k_limit(self) -> None:
        """HybridRetriever respects the top_k parameter."""
        anchors = [
            _anchor("A", "alpha alpha alpha"),
            _anchor("B", "beta beta beta"),
            _anchor("C", "gamma gamma gamma"),
            _anchor("D", "delta delta delta"),
            _anchor("E", "epsilon epsilon epsilon"),
        ]

        mock_bm25 = MagicMock()
        mock_bm25.retrieve.return_value = [
            MagicMock(anchor_id=a.id, score=float(5 - i), source="bm25")
            for i, a in enumerate(anchors)
        ]

        mock_dense = MagicMock()
        mock_dense.retrieve.return_value = [
            MagicMock(anchor_id=a.id, score=0.9 - i * 0.1, source="dense")
            for i, a in enumerate(anchors)
        ]

        hybrid = HybridRetriever(
            bm25_retriever=mock_bm25,
            dense_retriever=mock_dense,
            fuser=ReciprocalRankFusion(),
        )
        hybrid.index(anchors)

        results = hybrid.retrieve(_event("alpha"), top_k=3)
        assert len(results) <= 3

    def test_hybrid_retriever_empty_index(self) -> None:
        """HybridRetriever with no indexed anchors returns empty results."""
        mock_bm25 = MagicMock()
        mock_bm25.retrieve.return_value = []
        mock_dense = MagicMock()
        mock_dense.retrieve.return_value = []

        hybrid = HybridRetriever(
            bm25_retriever=mock_bm25,
            dense_retriever=mock_dense,
            fuser=ReciprocalRankFusion(),
        )
        hybrid.index([])

        results = hybrid.retrieve(_event("anything"), top_k=10)
        assert results == []

    def test_hybrid_retriever_with_sparse_and_colbert(self) -> None:
        """HybridRetriever with all four retrievers fuses results correctly."""
        anchors = [
            _anchor("A", "mechanical keyboard switch review"),
            _anchor("B", "semantic web ontology design"),
            _anchor("C", "mechanical engineering stress analysis"),
            _anchor("D", "keyboard shortcut reference guide"),
            _anchor("E", "sparse retrieval learning model"),
        ]

        mock_bm25 = MagicMock()
        mock_bm25.retrieve.return_value = [
            MagicMock(anchor_id="A", score=10.0, source="bm25"),
            MagicMock(anchor_id="D", score=8.0, source="bm25"),
            MagicMock(anchor_id="C", score=5.0, source="bm25"),
        ]

        mock_dense = MagicMock()
        mock_dense.retrieve.return_value = [
            MagicMock(anchor_id="B", score=0.95, source="dense"),
            MagicMock(anchor_id="A", score=0.90, source="dense"),
            MagicMock(anchor_id="C", score=0.80, source="dense"),
        ]

        mock_sparse = MagicMock()
        mock_sparse.retrieve.return_value = [
            MagicMock(anchor_id="E", score=4.2, source="sparse"),
            MagicMock(anchor_id="A", score=3.5, source="sparse"),
            MagicMock(anchor_id="C", score=2.1, source="sparse"),
        ]

        mock_colbert = MagicMock()
        mock_colbert.retrieve.return_value = [
            MagicMock(anchor_id="B", score=2.8, source="colbert"),
            MagicMock(anchor_id="D", score=2.3, source="colbert"),
            MagicMock(anchor_id="E", score=1.5, source="colbert"),
        ]

        fuser = ReciprocalRankFusion()
        hybrid = HybridRetriever(
            bm25_retriever=mock_bm25,
            dense_retriever=mock_dense,
            sparse_retriever=mock_sparse,
            colbert_retriever=mock_colbert,
            fuser=fuser,
            top_k_per_retriever=20,
        )
        hybrid.index(anchors)

        # Verify index was called on all four retrievers
        mock_bm25.index.assert_called_once_with(anchors)
        mock_dense.index.assert_called_once_with(anchors)
        mock_sparse.index.assert_called_once_with(anchors)
        mock_colbert.index.assert_called_once_with(anchors)

        evt = _event("mechanical keyboard")
        results = hybrid.retrieve(evt, top_k=5)

        # Should return Anchor objects
        assert all(isinstance(r, Anchor) for r in results)
        # A appears in bm25 + dense + sparse (3 paths) => should rank highest
        assert len(results) > 0
        assert results[0].id == "A"
        # All five anchors should be present (breadth over narrowness)
        result_ids = set(r.id for r in results)
        assert result_ids == {"A", "B", "C", "D", "E"}
