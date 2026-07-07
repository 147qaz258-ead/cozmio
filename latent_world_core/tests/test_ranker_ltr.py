"""Tests for LTRRanker and feature vector construction."""
from __future__ import annotations

from datetime import datetime, timezone
from unittest.mock import MagicMock

import numpy as np
import pytest

from latent_world_core.models.ltr import LTRModel
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import RankedAnchor
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import (
    FEATURE_NAMES,
    KIND_CATEGORIES,
    LIFECYCLE_CATEGORIES,
    SOURCE_KIND_CATEGORIES,
    LTRRanker,
    build_feature_vector,
    _one_hot,
    _parse_iso_delta,
)
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.wake_evidence import Evidence


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


def anchor(
    anchor_id: str,
    text: str,
    kind: str = "principle",
    state: str = "active",
    source_kind: str = "conversation_derived",
    created_at: str = "2026-07-05T00:00:00+08:00",
) -> Anchor:
    return Anchor(
        id=anchor_id,
        kind=kind,
        text=text,
        evidence_refs=(),
        lifecycle_state=state,
        source_kind=source_kind,
        created_at=created_at,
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


def _fallback_cross_encoder() -> CrossEncoderRanker:
    """Create a CrossEncoderRanker with the heuristic fallback model."""
    from latent_world_core.models.reranker import CrossEncoderModel

    model = CrossEncoderModel()
    model._fallback = True
    model._model = None
    return CrossEncoderRanker(cross_encoder_model=model)


# ---------------------------------------------------------------------------
# Feature vector construction tests
# ---------------------------------------------------------------------------


class TestFeatureVector:
    def test_feature_vector_length_matches_feature_names(self):
        a = anchor("A", "test text")
        vec = build_feature_vector(a)
        assert vec.shape == (len(FEATURE_NAMES),)

    def test_feature_vector_default_scores_are_zero(self):
        a = anchor("A", "test text")
        vec = build_feature_vector(a, retrieval_scores=None, cross_encoder_score=0.0)
        assert vec[0] == 0.0  # bm25_score
        assert vec[1] == 0.0  # embedding_score
        assert vec[2] == 0.0  # cross_encoder_score
        assert vec[3] == 0.0  # sparse_score
        assert vec[4] == 0.0  # colbert_score
        assert vec[5] == 0.0  # pairwise_score

    def test_feature_vector_populates_retrieval_scores(self):
        a = anchor("A", "test text")
        retrieval = {"bm25": {"A": 3.5}, "dense": {"A": 0.92}, "sparse": {"A": 2.1}, "colbert": {"A": 1.8}}
        vec = build_feature_vector(a, retrieval_scores=retrieval, cross_encoder_score=1.7)
        assert vec[0] == 3.5   # bm25_score
        assert vec[1] == 0.92  # embedding_score
        assert vec[2] == 1.7   # cross_encoder_score
        assert vec[3] == 2.1   # sparse_score
        assert vec[4] == 1.8   # colbert_score

    def test_feature_vector_missing_anchor_id_gets_zero(self):
        a = anchor("A", "test text")
        retrieval = {"bm25": {"B": 3.5}, "dense": {"B": 0.92}, "sparse": {"B": 2.1}, "colbert": {"B": 1.8}}
        vec = build_feature_vector(a, retrieval_scores=retrieval)
        assert vec[0] == 0.0  # bm25_score (A not in bm25 dict)
        assert vec[1] == 0.0  # embedding_score (A not in dense dict)
        assert vec[3] == 0.0  # sparse_score (A not in sparse dict)
        assert vec[4] == 0.0  # colbert_score (A not in colbert dict)

    def test_feature_vector_sparse_colbert_pairwise_scores(self):
        """sparse_score, colbert_score, and pairwise_score are populated correctly."""
        a = anchor("A", "test text")
        retrieval = {"sparse": {"A": 2.5}, "colbert": {"A": 1.3}}
        vec = build_feature_vector(a, retrieval_scores=retrieval)
        assert vec[3] == 2.5  # sparse_score
        assert vec[4] == 1.3  # colbert_score
        assert vec[5] == 0.0  # pairwise_score (always 0.0 default)

    def test_feature_vector_has_12_features(self):
        """Feature vector has exactly 12 features after adding sparse, colbert, pairwise."""
        a = anchor("A", "test text")
        vec = build_feature_vector(a)
        # 6 score features + 5 kind + 4 lifecycle + 4 source + 1 delta + 1 null = 21
        # But the actual count should match FEATURE_NAMES
        assert len(FEATURE_NAMES) == len(vec)
        # Verify explicit count: 6 scores + 5 kind + 4 lifecycle + 4 source + 2 tail = 21
        expected = (
            6  # bm25, embedding, cross_encoder, sparse, colbert, pairwise
            + len(KIND_CATEGORIES)
            + len(LIFECYCLE_CATEGORIES)
            + len(SOURCE_KIND_CATEGORIES)
            + 2  # created_at_delta, is_null_anchor
        )
        assert len(FEATURE_NAMES) == expected

    def test_feature_vector_kind_one_hot(self):
        a = anchor("A", "test text", kind="principle")
        vec = build_feature_vector(a)
        kind_start = 6  # after bm25, embedding, cross_encoder, sparse, colbert, pairwise
        kind_end = kind_start + len(KIND_CATEGORIES)
        kind_vec = vec[kind_start:kind_end]
        assert kind_vec[KIND_CATEGORIES.index("principle")] == 1.0
        assert sum(kind_vec) == 1.0

    def test_feature_vector_lifecycle_one_hot(self):
        a = anchor("A", "test text", state="active")
        vec = build_feature_vector(a)
        offset = 6 + len(KIND_CATEGORIES)
        lifecycle_vec = vec[offset:offset + len(LIFECYCLE_CATEGORIES)]
        assert lifecycle_vec[LIFECYCLE_CATEGORIES.index("active")] == 1.0
        assert sum(lifecycle_vec) == 1.0

    def test_feature_vector_source_kind_one_hot(self):
        a = anchor("A", "test text", source_kind="conversation_derived")
        vec = build_feature_vector(a)
        offset = 6 + len(KIND_CATEGORIES) + len(LIFECYCLE_CATEGORIES)
        source_vec = vec[offset:offset + len(SOURCE_KIND_CATEGORIES)]
        assert source_vec[SOURCE_KIND_CATEGORIES.index("conversation_derived")] == 1.0
        assert sum(source_vec) == 1.0

    def test_feature_vector_null_anchor_flag(self):
        vec_null = build_feature_vector(NULL_ANCHOR)
        vec_normal = build_feature_vector(anchor("A", "test"))
        # Last feature is is_null_anchor
        assert vec_null[-1] == 1.0
        assert vec_normal[-1] == 0.0

    def test_feature_vector_created_at_delta(self):
        a = anchor("A", "test text", created_at="2026-01-01T00:00:00+00:00")
        now = datetime(2026, 7, 5, 0, 0, 0, tzinfo=timezone.utc)
        vec = build_feature_vector(a, now=now)
        # created_at_delta is second-to-last feature
        delta = vec[-2]
        # 2026-01-01 to 2026-07-05 = ~156 days = ~13.5M seconds
        assert delta > 10_000_000

    def test_one_hot_correctness(self):
        assert _one_hot("active", LIFECYCLE_CATEGORIES) == [0.0, 1.0, 0.0, 0.0]
        assert _one_hot("unknown_val", LIFECYCLE_CATEGORIES) == [0.0, 0.0, 0.0, 0.0]

    def test_parse_iso_delta_returns_non_negative(self):
        # Future timestamp should clamp to 0
        delta = _parse_iso_delta("2099-01-01T00:00:00+00:00")
        assert delta >= 0.0


# ---------------------------------------------------------------------------
# LTRModel tests
# ---------------------------------------------------------------------------


class TestLTRModel:
    def test_untrained_model_returns_uniform_scores(self):
        model = LTRModel()
        assert model.is_trained is False
        features = np.random.rand(5, len(FEATURE_NAMES))
        scores = model.predict(features)
        assert scores.shape == (5,)
        np.testing.assert_array_equal(scores, np.ones(5))

    def test_untrained_model_save_raises(self):
        model = LTRModel()
        with pytest.raises(RuntimeError, match="No trained model"):
            model.save("/tmp/nonexistent_model.bin")


# ---------------------------------------------------------------------------
# LTRRanker tests
# ---------------------------------------------------------------------------


class TestLTRRanker:
    def test_ltr_ranker_outputs_ranked_list(self):
        """LTRRanker with no trained model falls back to keyword overlap
        and returns a valid RankedAnchor list."""
        evt = event("mechanical trigger returns")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]
        ranker = LTRRanker()
        ranked = ranker.rank(evt, candidates)

        assert isinstance(ranked, list)
        assert len(ranked) >= 2
        assert all(isinstance(r, RankedAnchor) for r in ranked)
        # Anchor B should rank first (keyword overlap)
        assert ranked[0].anchor_id == "B"

    def test_ltr_ranker_fallback_to_cross_encoder(self):
        """When no trained LTR model but cross-encoder is provided,
        LTRRanker uses cross-encoder for ranking."""
        evt = event("mechanical trigger returns")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]
        ce_ranker = _fallback_cross_encoder()
        ranker = LTRRanker(cross_encoder_ranker=ce_ranker)
        ranked = ranker.rank(evt, candidates)

        assert isinstance(ranked, list)
        assert len(ranked) >= 2
        assert all(isinstance(r, RankedAnchor) for r in ranked)
        # Cross-encoder fallback should rank B first (term overlap)
        assert ranked[0].anchor_id == "B"

    def test_ltr_ranker_null_anchor_wins_when_no_overlap(self):
        """When no candidate overlaps with the event, NULL_ANCHOR takes rank 1."""
        evt = event("invoice travel cooking")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]
        ranker = LTRRanker()
        ranked = ranker.rank(evt, candidates)
        assert ranked[0].anchor_id == NULL_ANCHOR.id

    def test_ltr_keyword_fallback_null_wins_when_overlap_is_negated(self):
        """The keyword fallback uses the same negative-cue support gate."""
        evt = event("java001 coffee note says this is not about runtime debugging")
        candidates = [anchor("A", "java001 runtime debugging anchor")]

        ranker = LTRRanker()
        ranked = ranker.rank(evt, candidates)

        assert ranked[0].anchor_id == NULL_ANCHOR.id

    def test_ltr_ranker_with_trained_model(self):
        """LTRRanker with a mock trained LTR model uses LTR scores."""
        evt = event("mechanical trigger")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]

        # Create a mock LTR model that is trained and returns predictable scores
        mock_model = MagicMock(spec=LTRModel)
        mock_model.is_trained = True
        # B should score higher than A
        def mock_predict(features):
            # Return higher score for rows where is_null_anchor=0 and
            # the anchor has keyword overlap (detected via feature vector)
            scores = np.array([0.3, 0.9, 0.1])  # A, B, NULL
            return scores[:features.shape[0]]
        mock_model.predict = mock_predict

        ranker = LTRRanker(ltr_model=mock_model)
        ranked = ranker.rank(evt, candidates)

        assert isinstance(ranked, list)
        assert len(ranked) >= 2
        # B should rank first (higher LTR score)
        assert ranked[0].anchor_id == "B"

    def test_ltr_ranker_with_retrieval_scores(self):
        """LTRRanker accepts retrieval_scores and incorporates them into features."""
        evt = event("mechanical trigger")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]
        retrieval_scores = {
            "bm25": {"A": 1.0, "B": 5.0},
            "dense": {"A": 0.3, "B": 0.9},
        }

        mock_model = MagicMock(spec=LTRModel)
        mock_model.is_trained = True
        # Verify feature vectors are built correctly by checking predict input
        captured_features = []
        def mock_predict(features):
            captured_features.append(features.copy())
            return np.array([0.3, 0.9, 0.1])[:features.shape[0]]
        mock_model.predict = mock_predict

        ranker = LTRRanker(ltr_model=mock_model)
        ranked = ranker.rank(evt, candidates, retrieval_scores=retrieval_scores)

        # Verify features were passed to the model
        assert len(captured_features) == 1
        features = captured_features[0]
        # Anchor B should have bm25_score=5.0 (first feature)
        # Features are in candidate order: A, B, NULL_ANCHOR
        assert features[0, 0] == 1.0   # A bm25_score
        assert features[1, 0] == 5.0   # B bm25_score

    def test_ltr_ranker_ranked_anchor_fields_valid(self):
        """Every RankedAnchor in the output has valid (non-empty) fields."""
        evt = event("mechanical trigger")
        candidates = [anchor("A", "mechanical trigger fires")]
        ranker = LTRRanker()
        ranked = ranker.rank(evt, candidates)

        for r in ranked:
            assert isinstance(r.anchor_id, str) and r.anchor_id != ""
            assert isinstance(r.rank, int) and r.rank >= 1
            assert isinstance(r.reason_text, str) and r.reason_text != ""
