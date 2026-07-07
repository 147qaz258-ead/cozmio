from __future__ import annotations

from wake_core.anchor import Anchor
from wake_core.anchor_registry import AnchorRegistry
from wake_core.context_projection import assemble_context
from wake_core.evidence import Evidence
from wake_core.null_anchor import NULL_ANCHOR
from wake_core.ranker import WakeRanker
from wake_core.retrieval import AnchorRetriever
from wake_core.wake_decision import WakeDecision, build_wake_decision


class WakeCore:
    def __init__(self, retriever: AnchorRetriever, ranker: WakeRanker) -> None:
        self.retriever = retriever
        self.ranker = ranker

    def run(
        self,
        event: Evidence,
        evidence_store: object,
        anchor_registry: AnchorRegistry,
        memory_store: object,
    ) -> WakeDecision:
        if hasattr(self.retriever, "bind_registry"):
            self.retriever.bind_registry(anchor_registry)
        context = assemble_context(event, evidence_store, anchor_registry, memory_store)
        candidates = self.retriever.retrieve(event, context)
        candidates = append_null_anchor(candidates)
        ranked = self.ranker.rank(event, context, candidates)
        winner = ranked[0]
        winner_anchor = find_anchor(candidates, winner.anchor_id)
        return build_wake_decision(event, winner, ranked, winner_anchor=winner_anchor)


def append_null_anchor(candidates: list[Anchor]) -> list[Anchor]:
    if any(anchor.id == NULL_ANCHOR.id for anchor in candidates):
        return candidates
    return candidates + [NULL_ANCHOR]


def find_anchor(candidates: list[Anchor], anchor_id: str) -> Anchor | None:
    for anchor in candidates:
        if anchor.id == anchor_id:
            return anchor
    return None
