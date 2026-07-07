from __future__ import annotations

import tempfile
from pathlib import Path

import numpy as np
import pytest

from latent_world_core.models.embedding import EmbeddingModel
from latent_world_core.retrieval_dense import DenseRetriever, RetrievalResult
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


# Use the hash fallback so tests never depend on a downloaded model.
# EmbeddingModel will fall back to deterministic hash encoding when
# SentenceTransformer is not cached locally.
@pytest.fixture()
def embedding_model() -> EmbeddingModel:
    return EmbeddingModel()


@pytest.fixture()
def retriever(embedding_model: EmbeddingModel) -> DenseRetriever:
    return DenseRetriever(embedding_model)


# ---------------------------------------------------------------------------
# Tests
# ---------------------------------------------------------------------------


class TestDenseRetriever:
    def test_retrieve_returns_retrieval_results(self, retriever: DenseRetriever) -> None:
        """Given indexed anchors and an Evidence event, DenseRetriever returns
        top_k RetrievalResult objects with correct fields."""
        anchors = [
            _anchor("A", "send weekly status email to team"),
            _anchor("B", "review pull request on GitHub"),
            _anchor("C", "update project documentation"),
        ]
        retriever.index(anchors)

        evt = _event("compose weekly status report")
        results = retriever.retrieve(evt, top_k=3)

        assert len(results) <= 3
        assert len(results) > 0
        for r in results:
            assert isinstance(r, RetrievalResult)
            assert r.anchor_id in {"A", "B", "C"}
            assert isinstance(r.score, float)
            assert r.source == "dense"

    def test_dense_scores_are_floats_and_source_is_dense(
        self, retriever: DenseRetriever
    ) -> None:
        """Dense scores are floats and source field is always 'dense'."""
        anchors = [
            _anchor("X", "open terminal and run tests"),
            _anchor("Y", "write unit test for new module"),
        ]
        retriever.index(anchors)

        evt = _event("running integration tests in terminal")
        results = retriever.retrieve(evt, top_k=10)

        assert len(results) > 0
        for r in results:
            assert isinstance(r.score, float)
            assert r.source == "dense"

    def test_null_anchor_not_indexed(self, retriever: DenseRetriever) -> None:
        """Anchors with id 'NULL' must be silently skipped."""
        anchors = [
            _anchor("NULL", "null anchor text"),
            _anchor("A", "real anchor text"),
        ]
        retriever.index(anchors)

        evt = _event("real anchor text")
        results = retriever.retrieve(evt, top_k=10)

        assert len(results) == 1
        assert results[0].anchor_id == "A"

    def test_empty_index_returns_empty(self, retriever: DenseRetriever) -> None:
        """Retrieving from an empty index returns an empty list."""
        evt = _event("anything")
        results = retriever.retrieve(evt, top_k=5)
        assert results == []

    def test_top_k_capped_by_index_size(self, retriever: DenseRetriever) -> None:
        """top_k larger than the number of indexed anchors returns at most
        the number of anchors."""
        anchors = [_anchor("A", "alpha"), _anchor("B", "beta")]
        retriever.index(anchors)

        evt = _event("alpha beta gamma")
        results = retriever.retrieve(evt, top_k=100)

        assert len(results) == 2

    def test_save_and_load_index(self, embedding_model: EmbeddingModel) -> None:
        """Index can be persisted to disk and loaded back."""
        anchors = [
            _anchor("A", "deploy to production"),
            _anchor("B", "rollback deployment"),
        ]
        with tempfile.TemporaryDirectory() as tmpdir:
            index_path = Path(tmpdir) / "test_index.faiss"

            r1 = DenseRetriever(embedding_model)
            r1.index(anchors)
            r1.save_index(index_path)

            r2 = DenseRetriever(embedding_model, index_path=index_path)
            evt = _event("deploy new version")
            results = r2.retrieve(evt, top_k=2)

            assert len(results) == 2
            assert all(r.source == "dense" for r in results)


class TestEmbeddingModel:
    def test_force_fallback_skips_external_encoder(self) -> None:
        model = EmbeddingModel(force_fallback=True)

        assert model.is_fallback
        assert model.dim == 128

    def test_encode_returns_correct_shape(self, embedding_model: EmbeddingModel) -> None:
        """encode() returns an (N, dim) float32 array."""
        texts = ["hello world", "foo bar baz"]
        result = embedding_model.encode(texts)
        assert result.shape == (2, embedding_model.dim)
        assert result.dtype == np.float32

    def test_encode_single_returns_1d(self, embedding_model: EmbeddingModel) -> None:
        """encode_single() returns a (dim,) float32 array."""
        result = embedding_model.encode_single("hello")
        assert result.shape == (embedding_model.dim,)
        assert result.dtype == np.float32

    def test_hash_fallback_is_deterministic(self) -> None:
        """When using hash fallback, same input always gives same output."""
        model = EmbeddingModel()
        if not model.is_fallback:
            pytest.skip("SentenceTransformer model is available; hash fallback not exercised")
        v1 = model.encode_single("deterministic test")
        v2 = model.encode_single("deterministic test")
        np.testing.assert_array_equal(v1, v2)
