"""Learning-to-Rank ranker for Wake Anchor ranking.

Fuses BM25, dense embedding, and cross-encoder scores with anchor metadata
into a feature vector, then uses a trained LTR model (XGBoost rank:ndcg)
to produce the final ranking.

If no trained LTR model is available, falls back to cross-encoder score
sorting (or keyword overlap if no cross-encoder is configured).

Feature list (each feature has a clear source):

| Feature                | Source              | Type                     |
|------------------------|---------------------|--------------------------|
| bm25_score             | BM25Retriever       | float                    |
| embedding_score        | DenseRetriever      | float                    |
| cross_encoder_score    | CrossEncoderRanker  | float                    |
| sparse_score           | SparseRetriever     | float                    |
| colbert_score          | ColBERTRetriever    | float                    |
| pairwise_score         | PairwiseRanker      | float                    |
| anchor_kind            | Anchor.kind         | categorical (one-hot)    |
| anchor_lifecycle_state | Anchor.lifecycle_state | categorical (one-hot) |
| anchor_source_kind     | Anchor.source_kind  | categorical (one-hot)    |
| created_at_delta       | system - Anchor.created_at | float (seconds)    |
| is_null_anchor         | constant            | binary                   |
"""
from __future__ import annotations

from datetime import datetime, timezone
from typing import Dict, List, Optional

import numpy as np

from latent_world_core.models.ltr import LTRModel
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import (
    RankedAnchor,
    anchor_support_score,
    ensure_null_anchor,
    ranked_output,
)
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.wake_evidence import Evidence
from latent_world_core.retrieval import token_counts


# ---------------------------------------------------------------------------
# Categorical encoding maps — stable enumeration of all known values
# ---------------------------------------------------------------------------

KIND_CATEGORIES: list[str] = [
    "principle",
    "fact",
    "task",
    "preference",
    "null",
]

LIFECYCLE_CATEGORIES: list[str] = [s.value for s in LifecycleState]

SOURCE_KIND_CATEGORIES: list[str] = [k.value for k in SourceKind]


def _one_hot(value: str, categories: list[str]) -> list[float]:
    """Return a one-hot vector for *value* over *categories*."""
    vec = [0.0] * len(categories)
    if value in categories:
        vec[categories.index(value)] = 1.0
    return vec


def _parse_iso_delta(created_at: str, now: Optional[datetime] = None) -> float:
    """Compute seconds between *now* and *created_at* ISO-8601 timestamp."""
    if now is None:
        now = datetime.now(timezone.utc)
    try:
        created = datetime.fromisoformat(created_at)
        if created.tzinfo is None:
            created = created.replace(tzinfo=timezone.utc)
        delta = (now - created).total_seconds()
        return max(delta, 0.0)
    except (ValueError, TypeError):
        return 0.0


# ---------------------------------------------------------------------------
# Feature vector construction
# ---------------------------------------------------------------------------

FEATURE_NAMES: list[str] = [
    "bm25_score",
    "embedding_score",
    "cross_encoder_score",
    "sparse_score",
    "colbert_score",
    "pairwise_score",
    *[f"kind_{c}" for c in KIND_CATEGORIES],
    *[f"lifecycle_{c}" for c in LIFECYCLE_CATEGORIES],
    *[f"source_{c}" for c in SOURCE_KIND_CATEGORIES],
    "created_at_delta",
    "is_null_anchor",
]


def build_feature_vector(
    anchor: Anchor,
    retrieval_scores: Optional[Dict[str, Dict[str, float]]] = None,
    cross_encoder_score: float = 0.0,
    now: Optional[datetime] = None,
) -> np.ndarray:
    """Build the feature vector for a single candidate anchor.

    Args:
        anchor: The candidate anchor.
        retrieval_scores: Mapping from source ("bm25", "dense", "sparse",
            "colbert") to {anchor_id: score}.  Missing entries default to 0.0.
        cross_encoder_score: Score from the cross-encoder reranker.
        now: Reference time for computing created_at_delta.

    Returns:
        1-D numpy array of length len(FEATURE_NAMES).
    """
    if retrieval_scores is None:
        retrieval_scores = {}

    bm25_scores = retrieval_scores.get("bm25", {})
    dense_scores = retrieval_scores.get("dense", {})
    sparse_scores = retrieval_scores.get("sparse", {})
    colbert_scores = retrieval_scores.get("colbert", {})

    bm25_score = bm25_scores.get(anchor.id, 0.0)
    embedding_score = dense_scores.get(anchor.id, 0.0)
    sparse_score = sparse_scores.get(anchor.id, 0.0)
    colbert_score = colbert_scores.get(anchor.id, 0.0)

    # pairwise_score is derived from pairwise comparison; default 0.0
    pairwise_score = 0.0

    kind_onehot = _one_hot(anchor.kind, KIND_CATEGORIES)
    lifecycle_onehot = _one_hot(anchor.lifecycle_state, LIFECYCLE_CATEGORIES)
    source_onehot = _one_hot(anchor.source_kind, SOURCE_KIND_CATEGORIES)

    created_at_delta = _parse_iso_delta(anchor.created_at, now)
    is_null = 1.0 if anchor.id == NULL_ANCHOR.id else 0.0

    features = [
        bm25_score,
        embedding_score,
        cross_encoder_score,
        sparse_score,
        colbert_score,
        pairwise_score,
        *kind_onehot,
        *lifecycle_onehot,
        *source_onehot,
        created_at_delta,
        is_null,
    ]

    return np.array(features, dtype=np.float64)


# ---------------------------------------------------------------------------
# LTRRanker
# ---------------------------------------------------------------------------


class LTRRanker:
    """Reranks candidate anchors using a Learning-to-Rank feature fusion model.

    Falls back to cross-encoder score sorting when no trained LTR model is
    available.  If no cross-encoder is configured either, falls back to
    keyword overlap.
    """

    def __init__(
        self,
        ltr_model: LTRModel | None = None,
        cross_encoder_ranker: CrossEncoderRanker | None = None,
    ) -> None:
        if ltr_model is None:
            ltr_model = LTRModel()
        self._ltr_model = ltr_model
        self._cross_encoder = cross_encoder_ranker

    def rank(
        self,
        event: Evidence,
        candidates: list[Anchor],
        retrieval_scores: Optional[Dict[str, Dict[str, float]]] = None,
    ) -> list[RankedAnchor]:
        """Rank *candidates* against *event* using LTR feature fusion.

        Args:
            event: The evidence event.
            candidates: Candidate anchors (NULL_ANCHOR added automatically).
            retrieval_scores: Mapping from source ("bm25", "dense") to
                {anchor_id: score} from earlier retrieval stages.

        Returns:
            RankedAnchor list sorted by descending relevance.
        """
        unique_candidates = ensure_null_anchor(candidates)

        # Compute cross-encoder scores for non-null candidates
        ce_scores: Dict[str, float] = {}
        non_null = [a for a in unique_candidates if a.id != NULL_ANCHOR.id]
        if self._cross_encoder is not None and non_null:
            ce_ranked = self._cross_encoder.rerank(event, non_null)
            for r in ce_ranked:
                # Match RankedAnchor.anchor_id back to anchor
                ce_scores[r.anchor_id] = _extract_ce_score(r.reason_text)

        if self._ltr_model.is_trained:
            return self._rank_ltr(event, unique_candidates, retrieval_scores, ce_scores)
        elif self._cross_encoder is not None:
            return self._rank_cross_encoder(event, unique_candidates)
        else:
            return self._rank_keyword(event, unique_candidates)

    # ------------------------------------------------------------------
    # Ranking strategies
    # ------------------------------------------------------------------

    def _rank_ltr(
        self,
        event: Evidence,
        candidates: list[Anchor],
        retrieval_scores: Optional[Dict[str, Dict[str, float]]],
        ce_scores: Dict[str, float],
    ) -> list[RankedAnchor]:
        """Rank using the trained LTR model."""
        now = datetime.now(timezone.utc)
        feature_matrix = np.vstack([
            build_feature_vector(a, retrieval_scores, ce_scores.get(a.id, 0.0), now)
            for a in candidates
        ])

        scores = self._ltr_model.predict(feature_matrix)

        # Sort candidates by descending LTR score
        paired = list(zip(candidates, scores))
        paired.sort(key=lambda x: -x[1])

        # Check if any non-null candidate has a positive score
        has_positive = any(
            s > 0 and a.id != NULL_ANCHOR.id for a, s in paired
        )

        if not has_positive:
            ordered = [a for a, _ in paired if a.id == NULL_ANCHOR.id] + \
                      [a for a, _ in paired if a.id != NULL_ANCHOR.id]
            return ranked_output(ordered, null_first=True)

        ordered = [a for a, _ in paired]
        return ranked_output(ordered, null_first=False)

    def _rank_cross_encoder(
        self,
        event: Evidence,
        candidates: list[Anchor],
    ) -> list[RankedAnchor]:
        """Fallback: rank using cross-encoder scores."""
        return self._cross_encoder.rerank(event, candidates)

    def _rank_keyword(
        self,
        event: Evidence,
        candidates: list[Anchor],
    ) -> list[RankedAnchor]:
        """Fallback: rank using keyword overlap."""
        event_tokens = token_counts(event.raw_text)
        non_null_scores = {
            anchor.id: anchor_support_score(event.raw_text, anchor.text, event_tokens)
            for anchor in candidates
            if anchor.id != NULL_ANCHOR.id
        }
        if not non_null_scores or max(non_null_scores.values()) < 1:
            ordered = [NULL_ANCHOR] + [a for a in candidates if a.id != NULL_ANCHOR.id]
            return ranked_output(
                ordered,
                null_first=True,
                null_reason="否定线索覆盖了主要重合词，非空锚点的机械支持不足，Null Anchor 胜出。",
            )

        ordered = sorted(
            candidates,
            key=lambda anchor: (
                -anchor_support_score(event.raw_text, anchor.text, event_tokens),
                anchor.id == NULL_ANCHOR.id,
                anchor.id,
            ),
        )
        return ranked_output(ordered, null_first=False)


def _extract_ce_score(reason_text: str) -> float:
    """Extract a numeric score from RankedAnchor.reason_text if available.

    Since RankedAnchor does not carry a numeric score field, we return 0.0
    as a neutral default.  When the cross-encoder is used as a fallback
    ranking strategy, its rerank() method produces the full RankedAnchor
    list directly — no score extraction needed.
    """
    return 0.0
