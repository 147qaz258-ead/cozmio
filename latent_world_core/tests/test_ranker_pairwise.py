"""Tests for PairwiseRanker and PairwiseRankerModel."""
from __future__ import annotations

import tempfile
from pathlib import Path
from unittest.mock import MagicMock

import numpy as np
import pytest

from latent_world_core.models.pairwise_ranker import PairwiseRankerModel
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import RankedAnchor
from latent_world_core.ranker_ltr import FEATURE_NAMES
from latent_world_core.ranker_pairwise import PairwiseRanker
from latent_world_core.wake_anchor import Anchor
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


# ---------------------------------------------------------------------------
# PairwiseRankerModel tests
# ---------------------------------------------------------------------------


class TestPairwiseRankerModel:
    def test_untrained_model_returns_half(self):
        """Untrained model returns 0.5 (no preference) for any pair."""
        model = PairwiseRankerModel(input_dim=8)
        assert model.is_trained is False
        a = np.random.rand(8)
        b = np.random.rand(8)
        assert model.predict_pair(a, b) == 0.5

    def test_save_untrained_raises(self):
        """Saving an untrained model raises RuntimeError."""
        model = PairwiseRankerModel(input_dim=8)
        with pytest.raises(RuntimeError, match="No trained model"):
            model.save("/tmp/should_not_exist_pairwise")

    def test_save_and_load_round_trip(self):
        """Trained model can be saved and loaded, preserving predictions."""
        model = PairwiseRankerModel(input_dim=8, hidden_dim=16)
        # Simulate training by marking as trained
        model._trained = True
        a = np.random.rand(8)
        b = np.random.rand(8)
        pred_before = model.predict_pair(a, b)

        with tempfile.TemporaryDirectory() as tmpdir:
            model.save(tmpdir)
            loaded = PairwiseRankerModel(input_dim=8, hidden_dim=16)
            loaded.load(tmpdir)
            assert loaded.is_trained is True
            pred_after = loaded.predict_pair(a, b)
            assert abs(pred_before - pred_after) < 1e-10

    def test_predict_pair_output_range(self):
        """Trained model output is in (0, 1)."""
        model = PairwiseRankerModel(input_dim=8)
        model._trained = True
        for _ in range(20):
            a = np.random.randn(8)
            b = np.random.randn(8)
            prob = model.predict_pair(a, b)
            assert 0.0 < prob < 1.0

    def test_input_dim_property(self):
        model = PairwiseRankerModel(input_dim=18)
        assert model.input_dim == 18


# ---------------------------------------------------------------------------
# PairwiseRanker tests
# ---------------------------------------------------------------------------


class TestPairwiseRanker:
    def test_fallback_keyword_overlap(self):
        """Without a trained model, PairwiseRanker falls back to keyword overlap."""
        evt = event("mechanical trigger returns")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]
        ranker = PairwiseRanker()
        ranked = ranker.rank(evt, None, candidates)

        assert isinstance(ranked, list)
        assert len(ranked) >= 2
        assert all(isinstance(r, RankedAnchor) for r in ranked)
        # Anchor B should rank first (keyword overlap)
        assert ranked[0].anchor_id == "B"

    def test_null_anchor_wins_when_no_overlap(self):
        """When no candidate overlaps with the event, NULL_ANCHOR takes rank 1."""
        evt = event("invoice travel cooking")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]
        ranker = PairwiseRanker()
        ranked = ranker.rank(evt, None, candidates)
        assert ranked[0].anchor_id == NULL_ANCHOR.id

    def test_pairwise_with_trained_model(self):
        """PairwiseRanker with a mock trained model uses pairwise comparison."""
        evt = event("mechanical trigger")
        candidates = [
            anchor("A", "semantic competition"),
            anchor("B", "mechanical trigger"),
        ]

        # Create a mock model that is trained and prefers B over A
        mock_model = MagicMock(spec=PairwiseRankerModel)
        mock_model.is_trained = True

        def mock_predict_pair(feat_i, feat_j):
            # Infer which anchor is i vs j from the null_anchor feature
            # Last feature is is_null_anchor; second-to-last is created_at_delta
            # A real model would use all features; we check if feat_i's last
            # element (is_null_anchor) is 1.0 to identify NULL_ANCHOR
            if feat_i[-1] == 1.0:
                # i is NULL_ANCHOR — j is preferred
                return 0.2
            if feat_j[-1] == 1.0:
                # j is NULL_ANCHOR — i is preferred
                return 0.8
            # Between A and B, prefer B (assume B has higher bm25 in features)
            # For simplicity: use the first feature (bm25_score) to decide
            if feat_i[0] > feat_j[0]:
                return 0.7
            return 0.3

        mock_model.predict_pair = mock_predict_pair
        ranker = PairwiseRanker(model=mock_model)
        ranked = ranker.rank(evt, None, candidates)

        assert isinstance(ranked, list)
        assert all(isinstance(r, RankedAnchor) for r in ranked)
        # NULL_ANCHOR should not be rank 1 (non-null candidates win)
        assert ranked[0].anchor_id != NULL_ANCHOR.id

    def test_ranked_anchor_no_confidence_or_score(self):
        """RankedAnchor output has no confidence or score fields."""
        evt = event("alpha beta")
        candidates = [anchor("A", "alpha")]
        ranker = PairwiseRanker()
        ranked = ranker.rank(evt, None, candidates)

        for r in ranked:
            assert not hasattr(r, "confidence")
            assert not hasattr(r, "score")

    def test_reason_text_contains_pairwise_preference(self):
        """When using trained model, reason text mentions pairwise preference."""
        evt = event("alpha beta")
        candidates = [anchor("A", "alpha")]

        # Use a mock trained model so we go through the pairwise path
        mock_model = MagicMock(spec=PairwiseRankerModel)
        mock_model.is_trained = True
        mock_model.predict_pair = lambda fi, fj: 0.8 if fi[-1] == 0.0 else 0.2
        ranker = PairwiseRanker(model=mock_model)
        ranked = ranker.rank(evt, None, candidates)

        for r in ranked:
            assert "Pairwise preference" in r.reason_text
