from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.anchor_registry import AnchorRegistry


def anchor(anchor_id, text, state="proposed", refs=()):
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=refs,
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def test_register_and_query_anchor_by_state():
    registry = AnchorRegistry()
    registry.register(anchor("A", "semantic competition", "active"))
    registry.register(anchor("B", "mechanical trigger", "proposed"))

    active = registry.query(lifecycle_state=LifecycleState.ACTIVE)

    assert [item.id for item in active] == ["A"]


def test_transition_proposed_to_active():
    registry = AnchorRegistry([anchor("A", "semantic competition")])

    updated = registry.transition("A", LifecycleState.ACTIVE)

    assert updated.lifecycle_state == "active"
    assert registry.get("A").lifecycle_state == "active"


def test_merge_combines_refs_and_keeps_stronger_state():
    registry = AnchorRegistry(
        [
            anchor("A", "semantic competition", "proposed", ("evt_1",)),
            anchor("B", "anchor competition", "active", ("evt_2",)),
        ]
    )

    merged = registry.merge("A", "B", "semantic anchor competition")

    assert merged.lifecycle_state == "active"
    assert merged.evidence_refs == ("evt_1", "evt_2")
    assert [item.id for item in registry.all()] == ["A"]


def test_query_active_does_not_return_dormant():
    registry = AnchorRegistry(
        [
            anchor("A", "semantic competition", "active"),
            anchor("B", "old anchor", "dormant"),
        ]
    )

    active = registry.query(lifecycle_state="active")

    assert [item.id for item in active] == ["A"]
