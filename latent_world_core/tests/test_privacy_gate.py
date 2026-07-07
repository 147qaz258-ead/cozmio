from __future__ import annotations

import pytest

from latent_world_core.wake_evidence import Evidence
from latent_world_core.privacy_gate import PrivacyGate


def _make_evidence(privacy_level: str) -> Evidence:
    return Evidence(
        id="ev-001",
        kind="text",
        raw_text="sample evidence",
        source="test",
        captured_at="2026-07-05T00:00:00Z",
        location={"file": "/tmp/test.py"},
        privacy_level=privacy_level,
    )


class TestPrivacyGateCheck:
    """Test PrivacyGate.check for each privacy_level / action combination."""

    def test_local_only_cannot_embed(self) -> None:
        ev = _make_evidence("local_only")
        assert PrivacyGate.check(ev, "embed") is False

    def test_local_only_cannot_send_remote(self) -> None:
        ev = _make_evidence("local_only")
        assert PrivacyGate.check(ev, "send_remote") is False

    def test_can_embed_can_embed(self) -> None:
        ev = _make_evidence("can_embed")
        assert PrivacyGate.check(ev, "embed") is True

    def test_can_embed_cannot_send_remote(self) -> None:
        ev = _make_evidence("can_embed")
        assert PrivacyGate.check(ev, "send_remote") is False

    def test_can_send_remote_can_embed(self) -> None:
        ev = _make_evidence("can_send_remote")
        assert PrivacyGate.check(ev, "embed") is True

    def test_can_send_remote_can_send_remote(self) -> None:
        ev = _make_evidence("can_send_remote")
        assert PrivacyGate.check(ev, "send_remote") is True

    def test_any_privacy_level_can_show_to_user(self) -> None:
        for level in ("local_only", "can_embed", "can_send_remote"):
            ev = _make_evidence(level)
            assert PrivacyGate.check(ev, "show_to_user") is True

    def test_unknown_action_denied(self) -> None:
        ev = _make_evidence("can_send_remote")
        assert PrivacyGate.check(ev, "unknown_action") is False

    def test_unknown_privacy_level_denied(self) -> None:
        ev = _make_evidence("invalid_level")
        # Evidence validation allows any string for privacy_level,
        # but PrivacyGate should deny unknown levels.
        assert PrivacyGate.check(ev, "embed") is False


class TestPrivacyGateFilter:
    """Test PrivacyGate.filter_evidences."""

    def test_filter_removes_local_only_from_embed(self) -> None:
        ev_local = _make_evidence("local_only")
        ev_embed = _make_evidence("can_embed")
        ev_remote = _make_evidence("can_send_remote")
        result = PrivacyGate.filter_evidences(
            [ev_local, ev_embed, ev_remote], "embed"
        )
        assert result == [ev_embed, ev_remote]

    def test_filter_removes_local_only_and_can_embed_from_send_remote(self) -> None:
        ev_local = _make_evidence("local_only")
        ev_embed = _make_evidence("can_embed")
        ev_remote = _make_evidence("can_send_remote")
        result = PrivacyGate.filter_evidences(
            [ev_local, ev_embed, ev_remote], "send_remote"
        )
        assert result == [ev_remote]

    def test_filter_keeps_all_for_show_to_user(self) -> None:
        ev_local = _make_evidence("local_only")
        ev_embed = _make_evidence("can_embed")
        ev_remote = _make_evidence("can_send_remote")
        result = PrivacyGate.filter_evidences(
            [ev_local, ev_embed, ev_remote], "show_to_user"
        )
        assert result == [ev_local, ev_embed, ev_remote]

    def test_filter_empty_list(self) -> None:
        result = PrivacyGate.filter_evidences([], "embed")
        assert result == []
