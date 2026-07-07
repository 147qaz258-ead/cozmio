import pytest

from latent_world_core.surface_adapter import SurfaceAdapter, SurfaceIntent, GENERIC_HELP_PHRASES
from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_anchor import Anchor, SourceKind
from latent_world_core.wake_evidence import Evidence


def _anchor(anchor_id: str = "A", text: str = "test anchor") -> Anchor:
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=(),
        lifecycle_state="active",
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def _event(raw_text: str = "screen text") -> Evidence:
    return Evidence(
        id="evt_1",
        kind="ocr_span",
        raw_text=raw_text,
        source="manual",
        captured_at="2026-07-05T00:00:00+08:00",
        location={},
        privacy_level="local_only",
    )


def _decision(
    decision_type: str = "surface",
    winner_anchor_id: str = "A",
    reason_text: str = "matched pattern",
) -> WakeDecision:
    return WakeDecision(
        id="decision_1",
        kind="wake_decision",
        event_id="evt_1",
        winner_anchor_id=winner_anchor_id,
        decision_type=decision_type,
        ranked_anchor_ids=(winner_anchor_id,),
        evidence_refs=("evt_1",),
        reason_text=reason_text,
        decided_at="2026-07-05T00:00:00+08:00",
    )


class TestNullDecisionReturnsEmpty:
    def test_null_returns_empty_message(self):
        adapter = SurfaceAdapter()
        decision = _decision(decision_type="null", winner_anchor_id="NULL")
        event = _event()
        anchor = _anchor()

        result = adapter.render(decision, event, anchor)

        assert isinstance(result, SurfaceIntent)
        assert result.decision_type == "null"
        assert result.message == ""
        assert result.allowed_actions == []

    def test_null_preserves_winner_anchor_id(self):
        adapter = SurfaceAdapter()
        decision = _decision(decision_type="null", winner_anchor_id="NULL")

        result = adapter.render(decision, _event(), _anchor())

        assert result.winner_anchor_id == "NULL"


class TestPrepareDecisionReturnsSilent:
    def test_prepare_returns_empty_message(self):
        adapter = SurfaceAdapter()
        decision = _decision(decision_type="prepare")
        event = _event()
        anchor = _anchor()

        result = adapter.render(decision, event, anchor)

        assert isinstance(result, SurfaceIntent)
        assert result.decision_type == "prepare"
        assert result.message == ""
        assert result.allowed_actions == []


class TestSurfaceDecision:
    def test_surface_message_contains_anchor_text(self):
        adapter = SurfaceAdapter()
        anchor = _anchor(text="Rust编译错误")
        decision = _decision(reason_text="检测到编译失败")
        event = _event()

        result = adapter.render(decision, event, anchor)

        assert "Rust编译错误" in result.message

    def test_surface_message_contains_reason(self):
        adapter = SurfaceAdapter()
        anchor = _anchor(text="Rust编译错误")
        decision = _decision(reason_text="检测到编译失败")
        event = _event()

        result = adapter.render(decision, event, anchor)

        assert "检测到编译失败" in result.message

    def test_surface_preserves_decision_type_and_winner(self):
        adapter = SurfaceAdapter()
        decision = _decision(decision_type="surface", winner_anchor_id="A")
        result = adapter.render(decision, _event(), _anchor())

        assert result.decision_type == "surface"
        assert result.winner_anchor_id == "A"


class TestNoGenericHelpPhrases:
    @pytest.mark.parametrize("phrase", GENERIC_HELP_PHRASES)
    def test_generic_help_phrase_raises(self, phrase):
        """SurfaceAdapter must reject messages containing generic help phrases."""
        adapter = SurfaceAdapter()
        anchor = _anchor(text=phrase)
        decision = _decision(reason_text="something")

        with pytest.raises(ValueError, match="generic help phrase"):
            adapter.render(decision, _event(), anchor)

