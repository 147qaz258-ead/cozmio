from latent_world_core.anchor import Anchor, AnchorLifecycle, AnchorSourceKind
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.context_projection import ContextProjection
from latent_world_core.evidence_ext import WakeEvidence
from latent_world_core.retrieval import AnchorRetriever


def _anchor(anchor_id: str, text: str, state: str = "active") -> Anchor:
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=("evt_1",),
        lifecycle_state=state,
        source_kind=AnchorSourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+00:00",
    )


def _event(text: str) -> WakeEvidence:
    return WakeEvidence(
        id="evt_1",
        kind="user_input",
        raw_text=text,
        source="manual",
        captured_at="2026-07-05T00:00:00+00:00",
        location={},
        privacy_level="local_only",
    )


def test_retrieval_returns_anchor_objects_only():
    event = _event("alpha topic")
    registry = AnchorRegistry([_anchor("A", "alpha topic")])
    context = ContextProjection(event=event, recent_evidence=(), active_anchors=tuple(registry.all()))

    result = AnchorRetriever(registry).retrieve(event, context)

    assert result
    assert all(isinstance(item, Anchor) for item in result)
    assert not any(hasattr(item, "decision_type") for item in result)


def test_retrieval_includes_proposed_candidates():
    event = _event("candidate topic")
    proposed = _anchor("P", "candidate topic", AnchorLifecycle.PROPOSED.value)
    registry = AnchorRegistry([proposed])
    context = ContextProjection(event=event, recent_evidence=(), active_anchors=())

    result = AnchorRetriever(registry).retrieve(event, context)

    assert [item.id for item in result] == ["P"]
