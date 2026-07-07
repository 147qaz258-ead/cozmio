from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.context_projection import assemble_context
from latent_world_core.wake_evidence import Evidence


class _EvidenceStore:
    def __init__(self, evidence):
        self.evidence = evidence
        self.calls = 0

    def query(self, since):
        self.calls += 1
        return list(self.evidence)


class _MemoryStore:
    def query(self, kind):
        return [{"text": "主动性来自锚点竞争"}]


def test_context_projection_is_deterministic_for_same_inputs():
    event = Evidence(
        id="evt_1",
        kind="ocr_span",
        raw_text="semantic competition",
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )
    anchor = Anchor(
        id="A",
        kind="principle",
        text="semantic competition",
        evidence_refs=(),
        lifecycle_state="active",
        source_kind=SourceKind.USER_PINNED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )
    evidence_store = _EvidenceStore([event])
    registry = AnchorRegistry([anchor])
    memory_store = _MemoryStore()

    first = assemble_context(event, evidence_store, registry, memory_store)
    second = assemble_context(event, evidence_store, registry, memory_store)

    assert first == second
    assert evidence_store.calls == 2
