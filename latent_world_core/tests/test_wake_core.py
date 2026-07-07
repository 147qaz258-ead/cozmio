from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.ranker import RankedAnchor, WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import LTRRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.wake_core import WakeCore
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


class _EvidenceStore:
    def __init__(self, evidence):
        self.evidence = evidence

    def query(self, since):
        return list(self.evidence)


class _MemoryStore:
    def query(self, kind):
        return []


def anchor(anchor_id, text, state="active"):
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=("anchor-seed-evidence",),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def event(text):
    return Evidence(
        id="evt_1",
        kind="ocr_span",
        raw_text=text,
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


# ------------------------------------------------------------------
# Legacy interface (AnchorRetriever + WakeRanker)
# ------------------------------------------------------------------


def test_wake_core_runs_end_to_end_with_null_anchor_available():
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([anchor("A", "mechanical trigger")])
    core = WakeCore(AnchorRetriever(), WakeRanker())

    decision = core.run(evt, _EvidenceStore([evt]), registry, _MemoryStore())

    assert decision.winner_anchor_id == "A"
    assert "NULL" in decision.ranked_anchor_ids


# ------------------------------------------------------------------
# HybridRetriever + LTRRanker (mocked to avoid model download)
# ------------------------------------------------------------------


class _StubBM25Retriever:
    """Stub BM25 retriever that returns pre-built results."""

    def __init__(self, results=None):
        self._results = results or []

    def index(self, anchors):
        pass

    def retrieve(self, event, top_k=10):
        return self._results[:top_k]


class _StubDenseRetriever:
    """Stub dense retriever that returns pre-built results."""

    def __init__(self, results=None):
        self._results = results or []

    def index(self, anchors):
        pass

    def retrieve(self, event, top_k=10):
        return self._results[:top_k]


class _StubLTRModel:
    """Stub LTR model that returns fixed scores (untrained)."""

    def __init__(self, trained=False):
        self._trained = trained

    @property
    def is_trained(self):
        return self._trained

    def predict(self, feature_matrix):
        import numpy as np
        return np.zeros(len(feature_matrix))


class _StubCrossEncoderModel:
    """Stub cross-encoder model that returns fixed scores."""

    def rerank(self, query, documents):
        from latent_world_core.models.reranker import RerankResult
        return [
            RerankResult(index=i, score=float(len(documents) - i), text=documents[i])
            for i in range(len(documents))
        ]


def _make_hybrid_retriever(anchors):
    """Build a HybridRetriever with stub sub-retrievers, pre-indexed."""
    from latent_world_core.retrieval_fusion import ReciprocalRankFusion, RetrievalResult

    # Build stub results from anchors
    bm25_results = [
        RetrievalResult(anchor_id=a.id, score=float(len(anchors) - i), source="bm25")
        for i, a in enumerate(anchors)
        if a.id != "NULL"
    ]
    dense_results = [
        RetrievalResult(anchor_id=a.id, score=float(len(anchors) - i) * 0.9, source="dense")
        for i, a in enumerate(anchors)
        if a.id != "NULL"
    ]

    bm25 = _StubBM25Retriever(bm25_results)
    dense = _StubDenseRetriever(dense_results)
    fuser = ReciprocalRankFusion()

    retriever = HybridRetriever(
        bm25_retriever=bm25,
        dense_retriever=dense,
        fuser=fuser,
    )
    # Pre-index anchors so the local registry is populated
    retriever.index(anchors)
    return retriever


def test_wake_core_hybrid_ltr_end_to_end():
    """WakeCore with HybridRetriever + LTRRanker runs end-to-end."""
    a1 = anchor("A", "mechanical trigger")
    a2 = anchor("B", "unrelated topic")
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([a1, a2])

    retriever = _make_hybrid_retriever([a1, a2])
    ltr_model = _StubLTRModel(trained=False)
    ranker = LTRRanker(ltr_model=ltr_model, cross_encoder_ranker=None)
    core = WakeCore(retriever=retriever, ranker=ranker)

    decision = core.run(evt, _EvidenceStore([evt]), registry, _MemoryStore())

    assert decision.winner_anchor_id is not None
    assert "NULL" in decision.ranked_anchor_ids


def test_wake_core_hybrid_cross_encoder_end_to_end():
    """WakeCore with HybridRetriever + CrossEncoderRanker runs end-to-end."""
    a1 = anchor("A", "mechanical trigger")
    a2 = anchor("B", "unrelated topic")
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([a1, a2])

    retriever = _make_hybrid_retriever([a1, a2])
    ce_model = _StubCrossEncoderModel()
    ranker = CrossEncoderRanker(cross_encoder_model=ce_model)
    core = WakeCore(retriever=retriever, ranker=ranker)

    decision = core.run(evt, _EvidenceStore([evt]), registry, _MemoryStore())

    assert decision.winner_anchor_id is not None
    assert "NULL" in decision.ranked_anchor_ids


def test_wake_core_run_with_evidence():
    """run_with_evidence works with HybridRetriever + LTRRanker."""
    a1 = anchor("A", "mechanical trigger")
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([a1])

    retriever = _make_hybrid_retriever([a1])
    ltr_model = _StubLTRModel(trained=False)
    ranker = LTRRanker(ltr_model=ltr_model, cross_encoder_ranker=None)
    core = WakeCore(retriever=retriever, ranker=ranker)

    decision = core.run_with_evidence(evt, _EvidenceStore([evt]), registry, _MemoryStore())

    assert decision.winner_anchor_id is not None
    assert "NULL" in decision.ranked_anchor_ids
    assert decision.event_id == "evt_1"


def test_wake_core_run_with_evidence_cross_encoder():
    """run_with_evidence works with HybridRetriever + CrossEncoderRanker."""
    a1 = anchor("A", "mechanical trigger")
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([a1])

    retriever = _make_hybrid_retriever([a1])
    ce_model = _StubCrossEncoderModel()
    ranker = CrossEncoderRanker(cross_encoder_model=ce_model)
    core = WakeCore(retriever=retriever, ranker=ranker)

    decision = core.run_with_evidence(evt, _EvidenceStore([evt]), registry, _MemoryStore())

    assert decision.winner_anchor_id is not None
    assert "NULL" in decision.ranked_anchor_ids


def test_wake_core_backward_compatibility():
    """Old-style WakeCore(AnchorRetriever(), WakeRanker()) still works."""
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([anchor("A", "mechanical trigger")])
    core = WakeCore(AnchorRetriever(), WakeRanker())

    decision = core.run(evt, _EvidenceStore([evt]), registry, _MemoryStore())

    assert decision.winner_anchor_id == "A"
    assert "NULL" in decision.ranked_anchor_ids
