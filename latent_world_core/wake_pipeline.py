"""End-to-end Wake Pipeline: raw event -> Evidence -> WakeDecision -> SurfaceIntent.

WakePipeline is a downstream consumer of RuntimePipeline, not a replacement.
- RuntimePipeline: raw signal -> ActivitySignal -> Disturbance -> inject -> tick -> terrain
- WakePipeline: raw event -> Evidence -> WakeDecision -> SurfaceIntent
"""
from __future__ import annotations

import json
from typing import Optional, Union

from latent_world_core.evidence_intake import EvidenceIntake
from latent_world_core.surface_adapter import SurfaceAdapter, SurfaceIntent
from latent_world_core.wake_core import WakeCore
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.ranker import WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import LTRRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever


class _NullStore:
    """Read-only empty store used when runtime stores are not wired yet."""

    def query(self, *args: object, **kwargs: object) -> list[object]:
        return []


class WakePipeline:
    """Orchestrates the full wake pipeline from raw event to SurfaceIntent."""

    def __init__(
        self,
        wake_core: WakeCore,
        evidence_intake: EvidenceIntake,
        surface_adapter: SurfaceAdapter,
        anchor_registry: AnchorRegistry,
        evidence_store: object | None = None,
        memory_store: object | None = None,
    ) -> None:
        self.wake_core = wake_core
        self.evidence_intake = evidence_intake
        self.surface_adapter = surface_adapter
        self.anchor_registry = anchor_registry
        self.evidence_store = evidence_store or _NullStore()
        self.memory_store = memory_store or _NullStore()

    @classmethod
    def create_with_hybrid(
        cls,
        anchor_registry: AnchorRegistry,
        hybrid_retriever: HybridRetriever | None = None,
        ranker: Union[WakeRanker, CrossEncoderRanker, LTRRanker, None] = None,
        evidence_intake: EvidenceIntake | None = None,
        surface_adapter: SurfaceAdapter | None = None,
        evidence_store: object | None = None,
        memory_store: object | None = None,
    ) -> "WakePipeline":
        """Create a pipeline using Plan 2's selected fusion path.

        If *hybrid_retriever* is not provided, a default HybridRetriever is
        constructed (BM25 + Dense, with SPLADE/ColBERT if available).
        If *ranker* is not provided, WakeRanker is used. CrossEncoderRanker
        and LTRRanker remain supported as explicit experimental rankers.

        The anchor registry is indexed into the hybrid retriever on creation.
        """
        if hybrid_retriever is None:
            hybrid_retriever = HybridRetriever()
        if ranker is None:
            ranker = WakeRanker()

        hybrid_retriever.index(anchor_registry.all())
        wake_core = WakeCore(retriever=hybrid_retriever, ranker=ranker)

        return cls(
            wake_core=wake_core,
            evidence_intake=evidence_intake or EvidenceIntake(),
            surface_adapter=surface_adapter or SurfaceAdapter(),
            anchor_registry=anchor_registry,
            evidence_store=evidence_store,
            memory_store=memory_store,
        )

    def process_raw_event(self, raw_event: dict) -> Optional[SurfaceIntent]:
        """Process a raw event dict through the full wake pipeline.

        Steps:
        1. Convert raw event to Evidence via EvidenceIntake.
        2. Run WakeCore to produce a WakeDecision.
        3. If decision_type is "surface", render a SurfaceIntent.

        Returns SurfaceIntent when the decision is "surface", None otherwise.
        """
        # 1. Convert raw event to Evidence
        evidence = self.evidence_intake.from_jsonl_line(json.dumps(raw_event))

        # 2. Run WakeCore
        decision = self.wake_core.run(
            event=evidence,
            evidence_store=self.evidence_store,
            anchor_registry=self.anchor_registry,
            world_model_or_memory_store=self.memory_store,
        )

        # 3. If surface, generate SurfaceIntent
        if decision.decision_type == "surface":
            anchor = self.anchor_registry.get(decision.winner_anchor_id)
            return self.surface_adapter.render(decision, evidence, anchor)

        return None
