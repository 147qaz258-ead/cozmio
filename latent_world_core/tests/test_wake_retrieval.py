from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.context_projection import ContextProjection
from latent_world_core.wake_evidence import Evidence
from latent_world_core.retrieval import AnchorRetriever


def anchor(anchor_id, text, state="active"):
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=(),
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


def test_retrieval_returns_anchor_objects_only():
    registry = AnchorRegistry([anchor("A", "mechanical trigger"), anchor("B", "semantic competition")])
    evt = event("mechanical trigger is back")
    context = ContextProjection(evt, (evt,), tuple(registry.query(lifecycle_state="active")), ())

    result = AnchorRetriever(registry).retrieve(evt, context, top_k=2)

    assert [item.id for item in result] == ["A", "B"]
    assert all(isinstance(item, Anchor) for item in result)


def test_retrieval_includes_proposed_candidates():
    registry = AnchorRegistry([anchor("A", "fresh hypothesis", "proposed")])
    evt = event("fresh hypothesis appears")
    context = ContextProjection(evt, (evt,), (), ())

    result = AnchorRetriever(registry).retrieve(evt, context, top_k=10)

    assert [item.id for item in result] == ["A"]
