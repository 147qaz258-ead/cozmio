from wake_core.anchor_registry import AnchorRegistry
from wake_core.ranker import WakeRanker
from wake_core.retrieval import AnchorRetriever
from wake_core.wake_core import WakeCore
from tests.test_context_projection import EvidenceStore, MemoryStore
from tests.test_retrieval import anchor, event


def test_wake_core_runs_end_to_end_with_null_anchor_available():
    evt = event("mechanical trigger returns")
    registry = AnchorRegistry([anchor("A", "mechanical trigger")])
    core = WakeCore(AnchorRetriever(), WakeRanker())

    decision = core.run(evt, EvidenceStore([evt]), registry, MemoryStore())

    assert decision.winner_anchor_id == "A"
    assert "NULL" in decision.ranked_anchor_ids
