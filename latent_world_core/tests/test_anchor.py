from latent_world_core.anchor import Anchor, AnchorLifecycle, AnchorSourceKind, NULL_ANCHOR


def test_plan_facing_anchor_import_and_null_anchor():
    assert NULL_ANCHOR.id == "NULL"
    assert NULL_ANCHOR.lifecycle_state == AnchorLifecycle.ACTIVE.value


def test_plan_facing_anchor_lifecycle_transition():
    anchor = Anchor(
        id="A",
        kind="principle",
        text="semantic anchor",
        evidence_refs=("evt_1",),
        lifecycle_state=AnchorLifecycle.PROPOSED.value,
        source_kind=AnchorSourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+00:00",
    )

    assert anchor.with_state(AnchorLifecycle.ACTIVE).lifecycle_state == "active"
