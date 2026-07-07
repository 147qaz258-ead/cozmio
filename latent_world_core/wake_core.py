from __future__ import annotations

from typing import Union

from latent_world_core.anchor import Anchor, NULL_ANCHOR
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.context_projection import assemble_context
from latent_world_core.evidence_ext import WakeEvidence
from latent_world_core.ranker import RankedAnchor, WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import LTRRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.wake_decision import WakeDecision, build_wake_decision


class WakeCore:
    """Wake anchor ranking engine.

    The default path is the Slice 1 keyword baseline:
    AnchorRetriever + WakeRanker. The richer retrievers/rankers remain accepted
    for compatibility with existing experimental tests.
    """

    def __init__(
        self,
        retriever: Union[AnchorRetriever, HybridRetriever, None] = None,
        ranker: Union[WakeRanker, CrossEncoderRanker, LTRRanker, None] = None,
    ) -> None:
        self.retriever = retriever or AnchorRetriever()
        self.ranker = ranker or WakeRanker()

    def run(
        self,
        event: WakeEvidence,
        evidence_store: object,
        anchor_registry: AnchorRegistry,
        world_model_or_memory_store: object,
        memory_store: object | None = None,
    ) -> WakeDecision:
        world_model, memory = split_world_and_memory(world_model_or_memory_store, memory_store)
        if isinstance(self.retriever, HybridRetriever) or not isinstance(self.ranker, WakeRanker):
            return self.run_with_evidence(event, evidence_store, anchor_registry, world_model, memory)

        if hasattr(self.retriever, "bind_registry"):
            self.retriever.bind_registry(anchor_registry)
        context = assemble_context(event, evidence_store, anchor_registry, world_model, memory)
        candidates = append_null_anchor(self.retriever.retrieve(event, context))
        ranked = self.ranker.rank(event, context, candidates)
        winner = ranked[0]
        winner_anchor = find_anchor(candidates, winner.anchor_id)
        return build_wake_decision(event, winner, ranked, winner_anchor=winner_anchor)

    def run_with_evidence(
        self,
        event: WakeEvidence,
        evidence_store: object,
        anchor_registry: AnchorRegistry,
        world_model_or_memory_store: object,
        memory_store: object | None = None,
    ) -> WakeDecision:
        world_model, memory = split_world_and_memory(world_model_or_memory_store, memory_store)
        if isinstance(self.retriever, HybridRetriever):
            self.retriever.index(anchor_registry.all())
            candidates = self.retriever.retrieve(event)
        else:
            if hasattr(self.retriever, "bind_registry"):
                self.retriever.bind_registry(anchor_registry)
            context = assemble_context(event, evidence_store, anchor_registry, world_model, memory)
            candidates = self.retriever.retrieve(event, context)

        candidates = append_null_anchor(candidates)
        ranked = self._rank_candidates(event, candidates, evidence_store, anchor_registry, world_model, memory)
        winner = ranked[0]
        winner_anchor = find_anchor(candidates, winner.anchor_id)
        return build_wake_decision(event, winner, ranked, winner_anchor=winner_anchor)

    def _rank_candidates(
        self,
        event: WakeEvidence,
        candidates: list[Anchor],
        evidence_store: object,
        anchor_registry: AnchorRegistry,
        world_model: object | None,
        memory_store: object,
    ) -> list[RankedAnchor]:
        if isinstance(self.ranker, LTRRanker):
            return self.ranker.rank(
                event,
                candidates,
                retrieval_scores=self._collect_retrieval_scores(event),
            )
        if isinstance(self.ranker, CrossEncoderRanker):
            return self.ranker.rerank(event, candidates)

        context = assemble_context(event, evidence_store, anchor_registry, world_model, memory_store)
        return self.ranker.rank(event, context, candidates)

    def _collect_retrieval_scores(self, event: WakeEvidence) -> dict[str, dict[str, float]]:
        if not isinstance(self.retriever, HybridRetriever):
            return {}

        scores: dict[str, dict[str, float]] = {}
        if hasattr(self.retriever, "_bm25") and hasattr(self.retriever._bm25, "retrieve"):
            from latent_world_core.retrieval_bm25 import BM25Retriever

            if isinstance(self.retriever._bm25, BM25Retriever):
                bm25_results = self.retriever._bm25.retrieve(
                    event,
                    top_k=self.retriever._top_k_per_retriever,
                )
                scores["bm25"] = {result.anchor_id: result.score for result in bm25_results}

        if hasattr(self.retriever, "_dense") and hasattr(self.retriever._dense, "retrieve"):
            from latent_world_core.retrieval_dense import DenseRetriever

            if isinstance(self.retriever._dense, DenseRetriever):
                dense_results = self.retriever._dense.retrieve(
                    event,
                    top_k=self.retriever._top_k_per_retriever,
                )
                scores["dense"] = {result.anchor_id: result.score for result in dense_results}
        return scores


def split_world_and_memory(
    world_model_or_memory_store: object,
    memory_store: object | None,
) -> tuple[object | None, object]:
    if memory_store is None:
        return None, world_model_or_memory_store
    return world_model_or_memory_store, memory_store


def append_null_anchor(candidates: list[Anchor]) -> list[Anchor]:
    if any(anchor.id == NULL_ANCHOR.id for anchor in candidates):
        return candidates
    return candidates + [NULL_ANCHOR]


def find_anchor(candidates: list[Anchor], anchor_id: str) -> Anchor | None:
    for anchor in candidates:
        if anchor.id == anchor_id:
            return anchor
    return None
