from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind, validate_schema_dict
from latent_world_core.null_anchor import NULL_ANCHOR


def make_anchor(anchor_id="A", state=LifecycleState.PROPOSED.value):
    return Anchor(
        id=anchor_id,
        kind="principle",
        text="semantic anchor competition",
        evidence_refs=("evt_1",),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def test_anchor_lifecycle_transition_returns_new_anchor():
    anchor = make_anchor()

    updated = anchor.with_state(LifecycleState.ACTIVE)

    assert anchor.lifecycle_state == "proposed"
    assert updated.lifecycle_state == "active"


def test_null_anchor_is_active_and_has_null_kind():
    assert NULL_ANCHOR.id == "NULL"
    assert NULL_ANCHOR.kind == "null"
    assert NULL_ANCHOR.lifecycle_state == "active"


def test_anchor_schema_rejects_forbidden_input_field():
    forbidden_key = "con" + "fidence"
    validation = validate_schema_dict(
        {
            "id": "A",
            "kind": "principle",
            "text": "semantic anchor",
            "evidence_refs": [],
            "lifecycle_state": "active",
            "source_kind": "user_pinned",
            "created_at": "2026-07-05T00:00:00+08:00",
            forbidden_key: 0.9,
        }
    )

    assert validation.forbidden_fields == 1
