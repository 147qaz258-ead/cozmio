"""Multi-path fusion for Wake Anchor retrieval.

Reciprocal Rank Fusion (RRF) and Weighted Fusion combine results from
multiple retrievers (BM25, dense, SPLADE/sparse, ColBERT) into a single
ranked list.

Fusion scores are retrieval scores used for ranking only.
They do NOT represent confidence or intervention-worthiness.
"""
from __future__ import annotations

from dataclasses import dataclass
from typing import Dict, List


@dataclass(frozen=True)
class RetrievalResult:
    """A single retrieval hit from fusion."""

    anchor_id: str
    score: float
    source: str = "rrf"


class ReciprocalRankFusion:
    """Fuses multiple retrieval result lists using Reciprocal Rank Fusion.

    RRF formula:  score_d = sum( 1 / (k + rank_i(d)) )
    where rank_i(d) is the 1-based rank of document d in retriever i.

    The constant k (default 60) dampens the influence of high ranks,
    preventing a single retriever from dominating the fused ranking.
    """

    def fuse(
        self,
        results: Dict[str, List[RetrievalResult]],
        k: int = 60,
    ) -> List[RetrievalResult]:
        """Fuse retrieval results from multiple retrievers via RRF.

        Args:
            results: Mapping from retriever name to its ranked result list.
                     Each list is assumed to be in descending score order.
            k: RRF damping constant (default 60).

        Returns:
            Fused results sorted by descending RRF score, each with source="rrf".
        """
        rrf_scores: Dict[str, float] = {}

        for _retriever_name, ranked_list in results.items():
            for rank, result in enumerate(ranked_list, start=1):
                aid = result.anchor_id
                rrf_scores[aid] = rrf_scores.get(aid, 0.0) + 1.0 / (k + rank)

        fused = [
            RetrievalResult(anchor_id=aid, score=score, source="rrf")
            for aid, score in rrf_scores.items()
        ]
        fused.sort(key=lambda r: r.score, reverse=True)
        return fused


class WeightedFusion:
    """Fuses multiple retrieval result lists using weighted score combination.

    Weighted score:  score_d = sum( weight_i * normalized_score_i(d) )
    where normalized_score_i(d) = score_i(d) / max_score_i across retriever i.
    """

    def fuse(
        self,
        results: Dict[str, List[RetrievalResult]],
        weights: Dict[str, float],
    ) -> List[RetrievalResult]:
        """Fuse retrieval results using weighted normalized scores.

        Args:
            results: Mapping from retriever name to its ranked result list.
            weights: Mapping from retriever name to its fusion weight.
                     Weights are applied to min-max normalized scores.

        Returns:
            Fused results sorted by descending weighted score, each with source="weighted".
        """
        weighted_scores: Dict[str, float] = {}

        for retriever_name, ranked_list in results.items():
            if not ranked_list:
                continue
            w = weights.get(retriever_name, 1.0)
            max_score = max(r.score for r in ranked_list)
            if max_score <= 0:
                max_score = 1.0
            for result in ranked_list:
                aid = result.anchor_id
                normalized = result.score / max_score
                weighted_scores[aid] = weighted_scores.get(aid, 0.0) + w * normalized

        fused = [
            RetrievalResult(anchor_id=aid, score=score, source="weighted")
            for aid, score in weighted_scores.items()
        ]
        fused.sort(key=lambda r: r.score, reverse=True)
        return fused
