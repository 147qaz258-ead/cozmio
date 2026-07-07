from __future__ import annotations

import re
from collections import Counter
from typing import Dict, List

from latent_world_core.wake_anchor import Anchor, LifecycleState
from latent_world_core.context_projection import ContextProjection
from latent_world_core.wake_evidence import Evidence


TOKEN_RE = re.compile(r"[\w]+", re.UNICODE)


class AnchorRetriever:
    def __init__(self, anchor_registry: object | None = None) -> None:
        self.anchor_registry = anchor_registry

    def bind_registry(self, anchor_registry: object) -> None:
        self.anchor_registry = anchor_registry

    def retrieve(
        self,
        event: Evidence,
        context: ContextProjection,
        top_k: int = 10,
    ) -> list[Anchor]:
        anchors = self._candidate_anchors(context)
        event_tokens = token_counts(event.raw_text)
        ranked = sorted(
            anchors,
            key=lambda anchor: (-keyword_overlap(event_tokens, token_counts(anchor.text)), anchor.id),
        )
        return ranked[:top_k]

    def _candidate_anchors(self, context: ContextProjection) -> list[Anchor]:
        seen: set[str] = set()
        candidates: list[Anchor] = []
        for anchor in context.active_anchors:
            if anchor.id not in seen and anchor.id != "NULL":
                seen.add(anchor.id)
                candidates.append(anchor)
        if self.anchor_registry is None:
            return candidates
        for state in (LifecycleState.ACTIVE.value, LifecycleState.PROPOSED.value):
            for anchor in self.anchor_registry.query(lifecycle_state=state):
                if anchor.id not in seen and anchor.id != "NULL":
                    seen.add(anchor.id)
                    candidates.append(anchor)
        return candidates


class HybridRetriever:
    """Retrieves anchors using BM25 + Dense + SPLADE + ColBERT fused via RRF.

    Recall should prefer breadth over narrowness: the ranker can filter
    out wrong candidates, but if the correct Anchor was never retrieved,
    it cannot be recovered downstream.
    """

    def __init__(
        self,
        bm25_retriever: BM25Retriever | None = None,
        dense_retriever: DenseRetriever | None = None,
        sparse_retriever: object | None = None,
        colbert_retriever: object | None = None,
        fuser: ReciprocalRankFusion | None = None,
        top_k_per_retriever: int = 20,
    ) -> None:
        if bm25_retriever is None:
            from latent_world_core.retrieval_bm25 import BM25Retriever
            bm25_retriever = BM25Retriever()
        if dense_retriever is None:
            from latent_world_core.retrieval_dense import DenseRetriever
            from latent_world_core.models.embedding import EmbeddingModel
            dense_retriever = DenseRetriever(EmbeddingModel())
        if fuser is None:
            from latent_world_core.retrieval_fusion import ReciprocalRankFusion
            fuser = ReciprocalRankFusion()

        self._bm25 = bm25_retriever
        self._dense = dense_retriever
        self._sparse = sparse_retriever
        self._colbert = colbert_retriever
        self._fuser = fuser
        self._top_k_per_retriever = top_k_per_retriever
        self._anchor_registry: Dict[str, Anchor] = {}

    def index(self, anchors: List[Anchor]) -> None:
        """Index anchors in all available retrievers.

        Also stores a local registry for Anchor lookup by id.
        """
        for a in anchors:
            if a.id != "NULL":
                self._anchor_registry[a.id] = a
        self._bm25.index(anchors)
        self._dense.index(anchors)
        if self._sparse is not None and hasattr(self._sparse, "index"):
            self._sparse.index(anchors)
        if self._colbert is not None and hasattr(self._colbert, "index"):
            self._colbert.index(anchors)

    def retrieve(self, event: Evidence, top_k: int = 10) -> List[Anchor]:
        """Retrieve anchors relevant to event via multi-path RRF fusion.

        Args:
            event: The evidence event to retrieve anchors for.
            top_k: Number of anchors to return.

        Returns:
            Top_k Anchor objects sorted by descending RRF fusion score.
        """
        bm25_results = self._bm25.retrieve(event, top_k=self._top_k_per_retriever)
        dense_results = self._dense.retrieve(event, top_k=self._top_k_per_retriever)

        # Convert BM25/Dense RetrievalResults to fusion RetrievalResults
        from latent_world_core.retrieval_fusion import RetrievalResult as FusionResult

        bm25_fusion = [
            FusionResult(anchor_id=r.anchor_id, score=r.score, source="bm25")
            for r in bm25_results
        ]
        dense_fusion = [
            FusionResult(anchor_id=r.anchor_id, score=r.score, source="dense")
            for r in dense_results
        ]

        fusion_input: Dict[str, list] = {"bm25": bm25_fusion, "dense": dense_fusion}

        # Add SPLADE (sparse) results if available
        if self._sparse is not None:
            sparse_results = self._sparse.retrieve(event, top_k=self._top_k_per_retriever)
            sparse_fusion = [
                FusionResult(anchor_id=r.anchor_id, score=r.score, source="sparse")
                for r in sparse_results
            ]
            fusion_input["sparse"] = sparse_fusion

        # Add ColBERT results if available
        if self._colbert is not None:
            colbert_results = self._colbert.retrieve(event, top_k=self._top_k_per_retriever)
            colbert_fusion = [
                FusionResult(anchor_id=r.anchor_id, score=r.score, source="colbert")
                for r in colbert_results
            ]
            fusion_input["colbert"] = colbert_fusion

        fused = self._fuser.fuse(fusion_input)

        anchors: List[Anchor] = []
        for result in fused[:top_k]:
            anchor = self._anchor_registry.get(result.anchor_id)
            if anchor is not None:
                anchors.append(anchor)
        return anchors


def tokenize(text: str) -> list[str]:
    return [token.lower() for token in TOKEN_RE.findall(text)]


def token_counts(text: str) -> Counter[str]:
    return Counter(tokenize(text))


def keyword_overlap(left: Counter[str], right: Counter[str]) -> int:
    return sum(min(left[token], right[token]) for token in left.keys() & right.keys())
