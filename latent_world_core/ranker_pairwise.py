"""Pairwise Preference Ranker for Wake Anchor ranking.

Compares every pair of candidate anchors and aggregates pairwise
preferences into a total ranking using win counts.  NULL_ANCHOR always
participates (ensure_null_anchor pattern).

When no trained PairwiseRankerModel is available, falls back to keyword
overlap scoring.
"""
from __future__ import annotations

from datetime import datetime, timezone
from typing import Optional

import numpy as np

from latent_world_core.models.pairwise_ranker import PairwiseRankerModel
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import RankedAnchor, ensure_null_anchor, ranked_output
from latent_world_core.ranker_ltr import build_feature_vector
from latent_world_core.retrieval import keyword_overlap, token_counts
from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence


class PairwiseRanker:
    """Ranks candidate anchors using pairwise preference comparison.

    For each pair (i, j), computes P(anchor_i > anchor_j | event) via
    PairwiseRankerModel.  Aggregates pairwise preferences into a total
    ranking using win counts.  Falls back to keyword overlap when no
    trained model is available.
    """

    def __init__(self, model: PairwiseRankerModel | None = None) -> None:
        if model is None:
            model = PairwiseRankerModel()
        self._model = model

    def rank(
        self,
        event: Evidence,
        context: object,
        candidates: list[Anchor],
        retrieval_scores: Optional[dict[str, dict[str, float]]] = None,
    ) -> list[RankedAnchor]:
        """Rank candidates using pairwise comparison.

        Args:
            event: The evidence event.
            context: ContextProjection (unused directly, kept for API
                compatibility with other rankers).
            candidates: Candidate anchors (NULL_ANCHOR added automatically).
            retrieval_scores: Optional mapping from source ("bm25", "dense")
                to {anchor_id: score} for feature vector construction.

        Returns:
            RankedAnchor list sorted by descending win count.
        """
        unique_candidates = ensure_null_anchor(candidates)

        if self._model.is_trained:
            return self._rank_pairwise(event, unique_candidates, retrieval_scores)
        else:
            return self._rank_keyword(event, unique_candidates)

    # ------------------------------------------------------------------
    # Ranking strategies
    # ------------------------------------------------------------------

    def _rank_pairwise(
        self,
        event: Evidence,
        candidates: list[Anchor],
        retrieval_scores: Optional[dict[str, dict[str, float]]],
    ) -> list[RankedAnchor]:
        """Rank using pairwise preference model with win-count aggregation."""
        now = datetime.now(timezone.utc)

        # Build feature vectors for all candidates
        features: dict[str, np.ndarray] = {}
        for anchor in candidates:
            ce_score = 0.0  # No cross-encoder scores available here
            features[anchor.id] = build_feature_vector(
                anchor, retrieval_scores, ce_score, now
            )

        # Compute pairwise win counts
        win_counts: dict[str, int] = {anchor.id: 0 for anchor in candidates}
        n = len(candidates)
        for i in range(n):
            for j in range(i + 1, n):
                id_i = candidates[i].id
                id_j = candidates[j].id
                prob_i_over_j = self._model.predict_pair(
                    features[id_i], features[id_j]
                )
                if prob_i_over_j > 0.5:
                    win_counts[id_i] += 1
                elif prob_i_over_j < 0.5:
                    win_counts[id_j] += 1
                # Exact 0.5: no win awarded (tie)

        # Sort by descending win count, then by id for stability
        ordered = sorted(
            candidates,
            key=lambda a: (-win_counts[a.id], a.id),
        )

        # Check if any non-null candidate has wins
        has_non_null_wins = any(
            win_counts[a.id] > 0 for a in candidates if a.id != NULL_ANCHOR.id
        )

        if not has_non_null_wins:
            # NULL_ANCHOR wins — no candidate was preferred
            null_first_ordered = [
                a for a in ordered if a.id == NULL_ANCHOR.id
            ] + [a for a in ordered if a.id != NULL_ANCHOR.id]
            return _pairwise_ranked_output(
                null_first_ordered, win_counts, null_first=True
            )

        return _pairwise_ranked_output(ordered, win_counts, null_first=False)

    def _rank_keyword(
        self,
        event: Evidence,
        candidates: list[Anchor],
    ) -> list[RankedAnchor]:
        """Fallback: rank using keyword overlap."""
        event_tokens = token_counts(event.raw_text)
        non_null_counts = {
            anchor.id: keyword_overlap(event_tokens, token_counts(anchor.text))
            for anchor in candidates
            if anchor.id != NULL_ANCHOR.id
        }
        if not non_null_counts or max(non_null_counts.values()) < 1:
            ordered = [NULL_ANCHOR] + [
                a for a in candidates if a.id != NULL_ANCHOR.id
            ]
            return ranked_output(ordered, null_first=True)

        ordered = sorted(
            candidates,
            key=lambda anchor: (
                -keyword_overlap(event_tokens, token_counts(anchor.text)),
                anchor.id == NULL_ANCHOR.id,
                anchor.id,
            ),
        )
        return ranked_output(ordered, null_first=False)


def _pairwise_ranked_output(
    anchors: list[Anchor],
    win_counts: dict[str, int],
    null_first: bool,
) -> list[RankedAnchor]:
    """Build RankedAnchor list with pairwise-specific reason text."""
    ranked: list[RankedAnchor] = []
    for index, anchor in enumerate(anchors, start=1):
        wins = win_counts[anchor.id]
        total_opponents = len(anchors) - 1
        if anchor.id == NULL_ANCHOR.id and null_first:
            reason = "Pairwise preference: no candidate preferred over null"
        elif anchor.id == NULL_ANCHOR.id:
            reason = f"Pairwise preference: NULL wins over {wins} of {total_opponents} candidates"
        else:
            reason = f"Pairwise preference: {anchor.id} wins over {wins} of {total_opponents} candidates"
        ranked.append(
            RankedAnchor(anchor_id=anchor.id, rank=index, reason_text=reason)
        )
    return ranked
