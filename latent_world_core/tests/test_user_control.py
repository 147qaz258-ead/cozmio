from __future__ import annotations

import json
from pathlib import Path
import tempfile

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.user_control import UserControl, DecisionTrace
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_evidence import Evidence
from latent_world_core.ranker import RankedAnchor


# -- helpers --


def _anchor(anchor_id: str, kind: str = "principle", state: str = "active") -> Anchor:
    return Anchor(
        id=anchor_id,
        kind=kind,
        text=f"text-{anchor_id}",
        evidence_refs=(),
        lifecycle_state=state,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def _evidence(eid: str = "evt_1") -> Evidence:
    return Evidence(
        id=eid,
        kind="ocr_span",
        raw_text="some text",
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


def _decision(decision_id: str = "decision_evt_1_A", winner_id: str = "A") -> WakeDecision:
    return WakeDecision(
        id=decision_id,
        kind="wake_decision",
        event_id="evt_1",
        winner_anchor_id=winner_id,
        decision_type="surface",
        ranked_anchor_ids=("A", "B", "NULL"),
        evidence_refs=("evt_1",),
        reason_text="reason",
        decided_at="2026-07-05T00:00:00+08:00",
    )


def _ranked() -> list[RankedAnchor]:
    return [
        RankedAnchor(anchor_id="A", rank=1, reason_text="match"),
        RankedAnchor(anchor_id="B", rank=2, reason_text="partial"),
        RankedAnchor(anchor_id="NULL", rank=3, reason_text="none"),
    ]


def _make_control(**kwargs) -> tuple[UserControl, AnchorRegistry]:
    registry = AnchorRegistry([_anchor("A"), _anchor("B")])
    tmp = tempfile.mkdtemp()
    ctrl = UserControl(anchor_registry=registry, output_dir=Path(tmp), **kwargs)
    return ctrl, registry


# -- 1. disable_anchor_kind --


def test_disable_anchor_kind_expires_all_anchors_of_kind():
    ctrl, registry = _make_control()
    registry.register(_anchor("C", kind="topic"))

    expired = ctrl.disable_anchor_kind("principle")

    assert len(expired) == 2
    for anchor in registry.query(kind="principle"):
        assert anchor.lifecycle_state == LifecycleState.EXPIRED.value
    # topic anchor unaffected
    topic = registry.get("C")
    assert topic.lifecycle_state == "active"


def test_disable_anchor_kind_noop_if_already_expired():
    ctrl, registry = _make_control()
    registry.transition("A", LifecycleState.EXPIRED)

    expired = ctrl.disable_anchor_kind("principle")

    # only B was not already expired
    assert len(expired) == 1
    assert expired[0].id == "B"


# -- 2. delete_anchor --


def test_delete_anchor_removes_from_registry():
    ctrl, registry = _make_control()

    deleted = ctrl.delete_anchor("A")

    assert deleted.id == "A"
    assert _anchor_not_in(registry, "A")


def _anchor_not_in(registry: AnchorRegistry, anchor_id: str) -> bool:
    try:
        registry.get(anchor_id)
        return False
    except KeyError:
        return True


def test_delete_anchor_unknown_raises():
    ctrl, _ = _make_control()
    try:
        ctrl.delete_anchor("NONEXISTENT")
        assert False, "Expected KeyError"
    except KeyError:
        pass


# -- 3. get_decision_trace --


def test_get_decision_trace_returns_full_trace():
    ctrl, registry = _make_control()
    decision = _decision()
    event = _evidence()
    ranked = _ranked()
    ctrl.record_decision(decision, event, ranked)

    trace = ctrl.get_decision_trace(decision.id)

    assert isinstance(trace, DecisionTrace)
    assert trace.decision.id == decision.id
    assert trace.event.id == event.id
    assert len(trace.ranked_candidates) == 3
    assert trace.null_anchor_position == 3
    assert trace.user_verdict is None


def test_get_decision_trace_unknown_raises():
    ctrl, _ = _make_control()
    try:
        ctrl.get_decision_trace("nonexistent")
        assert False, "Expected KeyError"
    except KeyError:
        pass


# -- 4. get_winner_anchor --


def test_get_winner_anchor_returns_anchor():
    ctrl, registry = _make_control()
    decision = _decision()
    event = _evidence()
    ctrl.record_decision(decision, event, _ranked())

    winner = ctrl.get_winner_anchor(decision.id)

    assert winner.id == "A"
    assert winner.kind == "principle"


def test_get_winner_anchor_unknown_decision_raises():
    ctrl, _ = _make_control()
    try:
        ctrl.get_winner_anchor("nonexistent")
        assert False, "Expected KeyError"
    except KeyError:
        pass


# -- 5. revoke_decision --


def test_revoke_decision_marks_revoked():
    ctrl, _ = _make_control()
    decision = _decision()
    ctrl.record_decision(decision, _evidence(), _ranked())

    ctrl.revoke_decision(decision.id)

    trace = ctrl.get_decision_trace(decision.id)
    assert trace.user_verdict == "revoked"


def test_revoke_decision_unknown_raises():
    ctrl, _ = _make_control()
    try:
        ctrl.revoke_decision("nonexistent")
        assert False, "Expected KeyError"
    except KeyError:
        pass


# -- 6. pause / resume --


def test_pause_and_resume_wake_core():
    ctrl, _ = _make_control()

    assert ctrl.is_paused is False

    ctrl.pause_wake_core()
    assert ctrl.is_paused is True

    ctrl.resume_wake_core()
    assert ctrl.is_paused is False


# -- persistence --


def test_actions_logged_to_jsonl():
    ctrl, _ = _make_control()
    ctrl.pause_wake_core()
    ctrl.resume_wake_core()

    log_path = ctrl._action_log_path
    assert log_path.exists()
    with log_path.open("r", encoding="utf-8") as fh:
        lines = [json.loads(line) for line in fh if line.strip()]

    assert lines[0]["action"] == "pause_wake_core"
    assert lines[1]["action"] == "resume_wake_core"
