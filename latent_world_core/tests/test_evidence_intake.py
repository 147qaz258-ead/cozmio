"""Tests for evidence_ext conversion functions and EvidenceIntake.

Verification: 5 input sources (ocr_span, window_event, file_change, email,
web_page) each produce a valid Evidence with correct fields and no semantic
judgment fields.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

# ---------------------------------------------------------------------------
# Bootstrap: add repo root to sys.path so latent_world_core modules can be imported.
# ---------------------------------------------------------------------------

_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.wake_evidence import Evidence

# Import the modules under test.  We import the functions directly; the
# latent_world_core package __init__.py has a broken import chain so we
# register a minimal package stub first.
if "latent_world_core" not in sys.modules:
    import types as _types

    _pkg = _types.ModuleType("latent_world_core")
    _pkg.__path__ = [str(Path(_REPO_ROOT) / "latent_world_core")]
    _pkg.__file__ = str(Path(_REPO_ROOT) / "latent_world_core" / "__init__.py")
    sys.modules["latent_world_core"] = _pkg

from latent_world_core.evidence_ext import (
    WakeEvidence,
    from_ocr_span,
    from_window_event,
    from_file_change,
    from_email,
    from_web_page,
)
from latent_world_core.evidence_intake import EvidenceIntake


# ---------------------------------------------------------------------------
# from_ocr_span
# ---------------------------------------------------------------------------

def test_from_ocr_span_basic():
    frame = {
        "text": "Hello World",
        "window_id": "win-42",
        "bbox": [10, 20, 200, 40],
        "timestamp": "2026-07-05T12:00:00+00:00",
    }
    ev = from_ocr_span(frame)
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "ocr_span"
    assert ev.raw_text == "Hello World"
    assert ev.source == "screen_memory"
    assert ev.privacy_level == "local_only"
    assert ev.location == {"window_id": "win-42", "bbox": [10, 20, 200, 40]}
    assert ev.captured_at == "2026-07-05T12:00:00+00:00"


def test_from_ocr_span_ocr_text_key():
    """Accept 'ocr_text' as an alternative key for the text field."""
    frame = {
        "ocr_text": "Alt text key",
        "window_id": "win-1",
        "bbox": [0, 0, 100, 20],
        "timestamp": "2026-07-05T10:00:00+00:00",
    }
    ev = from_ocr_span(frame)
    assert ev.raw_text == "Alt text key"


def test_from_ocr_span_no_semantic_fields():
    """Evidence must not contain summary, entities, or confidence."""
    frame = {
        "text": "Some OCR",
        "window_id": "w1",
        "bbox": [0, 0, 1, 1],
        "timestamp": "2026-07-05T10:00:00+00:00",
    }
    ev = from_ocr_span(frame)
    d = ev.to_dict()
    for forbidden in ("normalized_text", "entities", "event_summary", "confidence", "ttl"):
        assert forbidden not in d


# ---------------------------------------------------------------------------
# from_window_event
# ---------------------------------------------------------------------------

def test_from_window_event_basic():
    event = {
        "window_id": "win-99",
        "window_title": "VS Code — main.rs",
        "process_name": "code.exe",
        "timestamp": "2026-07-05T13:00:00+00:00",
    }
    ev = from_window_event(event)
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "window_event"
    assert ev.raw_text == "VS Code — main.rs"
    assert ev.source == "fact_stream"
    assert ev.privacy_level == "local_only"
    assert ev.location == {"window_id": "win-99", "file_path": "code.exe"}
    assert ev.captured_at == "2026-07-05T13:00:00+00:00"


# ---------------------------------------------------------------------------
# from_file_change
# ---------------------------------------------------------------------------

def test_from_file_change_basic():
    event = {
        "path": "/home/user/project/src/main.rs",
        "change_type": "modified",
        "timestamp": "2026-07-05T14:00:00+00:00",
    }
    ev = from_file_change(event)
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "file_change"
    assert ev.raw_text == "/home/user/project/src/main.rs modified"
    assert ev.source == "file_watcher"
    assert ev.privacy_level == "can_embed"
    assert ev.location == {"file_path": "/home/user/project/src/main.rs"}
    assert ev.captured_at == "2026-07-05T14:00:00+00:00"


# ---------------------------------------------------------------------------
# from_email
# ---------------------------------------------------------------------------

def test_from_email_basic():
    email = {
        "from": "alice@example.com",
        "subject": "Meeting tomorrow",
        "body": "Hi, let's meet at 3pm.",
        "source": "email",
        "timestamp": "2026-07-05T15:00:00+00:00",
    }
    ev = from_email(email)
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "email_message"
    assert ev.raw_text == "Hi, let's meet at 3pm."
    assert ev.source == "email"
    assert ev.privacy_level == "can_embed"
    assert ev.location == {"window_id": "alice@example.com", "file_path": "Meeting tomorrow"}
    assert ev.captured_at == "2026-07-05T15:00:00+00:00"


# ---------------------------------------------------------------------------
# from_web_page
# ---------------------------------------------------------------------------

def test_from_web_page_basic():
    page = {
        "url": "https://example.com/docs",
        "title": "Documentation",
        "content": "This is the page content.",
        "timestamp": "2026-07-05T16:00:00+00:00",
    }
    ev = from_web_page(page)
    assert isinstance(ev, WakeEvidence)
    assert ev.kind == "web_page"
    assert ev.raw_text == "This is the page content."
    assert ev.source == "https://example.com/docs"
    assert ev.privacy_level == "can_embed"
    assert ev.location == {"window_id": "https://example.com/docs", "file_path": "Documentation"}
    assert ev.captured_at == "2026-07-05T16:00:00+00:00"


from latent_world_core.evidence_intake import EvidenceIntake
from latent_world_core.email_adapter import EmailAdapter
from latent_world_core.web_adapter import WebAdapter


# ---------------------------------------------------------------------------
# EmailAdapter — maildir polling
# ---------------------------------------------------------------------------

def test_email_adapter_poll_empty_dir(tmp_path):
    """poll() on a maildir with no new/ directory returns an empty list."""
    adapter = EmailAdapter(maildir_path=tmp_path)
    result = adapter.poll()
    assert result == []


def test_email_adapter_poll_reads_new_messages(tmp_path):
    """poll() reads messages from new/ and returns Evidence objects."""
    new_dir = tmp_path / "new"
    new_dir.mkdir()

    # Write a simple RFC-2822 message using write_bytes for exact line endings
    (new_dir / "1700000000.M123").write_bytes(
        b"From: bob@example.com\r\n"
        b"Subject: Test subject\r\n"
        b"Date: Sat, 05 Jul 2026 10:00:00 +0000\r\n"
        b"\r\n"
        b"Hello from maildir.\r\n",
    )

    adapter = EmailAdapter(maildir_path=tmp_path)
    evidences = adapter.poll()
    assert len(evidences) == 1
    ev = evidences[0]
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "email_message"
    assert "Hello from maildir" in ev.raw_text
    assert ev.source == "email"
    assert ev.privacy_level == "can_embed"


def test_email_adapter_poll_skips_malformed(tmp_path):
    """poll() silently skips files that cannot be parsed as email."""
    new_dir = tmp_path / "new"
    new_dir.mkdir()
    (new_dir / "garbage").write_bytes(b"\x00\x01\x02\x03")

    adapter = EmailAdapter(maildir_path=tmp_path)
    evidences = adapter.poll()
    assert len(evidences) == 0


def test_email_adapter_poll_multiple_messages(tmp_path):
    """poll() returns one Evidence per message in new/."""
    new_dir = tmp_path / "new"
    new_dir.mkdir()

    for i in range(3):
        (new_dir / f"msg_{i}").write_bytes(
            f"From: sender{i}@example.com\r\n"
            f"Subject: Subject {i}\r\n"
            f"Date: Sat, 05 Jul 2026 10:0{i}:00 +0000\r\n"
            "\r\n"
            f"Body {i}.\r\n".encode("utf-8"),
        )

    adapter = EmailAdapter(maildir_path=tmp_path)
    evidences = adapter.poll()
    assert len(evidences) == 3
    for ev in evidences:
        assert ev.kind == "email_message"
        assert ev.privacy_level == "can_embed"


# ---------------------------------------------------------------------------
# EvidenceIntake — unified entry point
# ---------------------------------------------------------------------------

def test_evidence_intake_convert_ocr():
    intake = EvidenceIntake()
    frame = {
        "text": "Intake OCR",
        "window_id": "w-intake",
        "bbox": [5, 5, 50, 15],
        "timestamp": "2026-07-05T17:00:00+00:00",
    }
    ev = intake.convert("ocr_span", frame)
    assert ev.kind == "ocr_span"
    assert ev.raw_text == "Intake OCR"


def test_evidence_intake_convert_unknown_kind_raises():
    intake = EvidenceIntake()
    with pytest.raises(ValueError, match="unsupported evidence kind"):
        intake.convert("unknown_kind", {})


def test_evidence_intake_from_jsonl_line():
    record = {
        "id": "test-001",
        "kind": "file_change",
        "raw_text": "/tmp/test.txt created",
        "source": "file_watcher",
        "captured_at": "2026-07-05T18:00:00+00:00",
        "location": {"file_path": "/tmp/test.txt"},
        "privacy_level": "can_embed",
        "path": "/tmp/test.txt",
        "change_type": "created",
        "timestamp": "2026-07-05T18:00:00+00:00",
    }
    line = json.dumps(record)
    ev = EvidenceIntake.from_jsonl_line(line)
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "file_change"
    assert ev.raw_text == "/tmp/test.txt created"


def test_evidence_intake_from_jsonl_line_preserves_canonical_ocr_raw_text():
    record = {
        "schema_version": "1",
        "id": "replay_evt_001",
        "kind": "ocr_span",
        "raw_text": "surfacetopic001 evidence arrives with project cue",
        "source": "fixed_replay_wake_arena_mixed",
        "captured_at": "2026-07-06T07:05:41.972305+00:00",
        "privacy_level": "local_only",
        "location": {"sample_id": "wa_surface_001"},
    }

    ev = EvidenceIntake.from_jsonl_line(json.dumps(record))

    assert ev.id == "replay_evt_001"
    assert ev.kind == "ocr_span"
    assert ev.raw_text == "surfacetopic001 evidence arrives with project cue"
    assert ev.source == "fixed_replay_wake_arena_mixed"
    assert ev.location == {"sample_id": "wa_surface_001"}


def test_evidence_intake_from_jsonl_line_unknown_kind_fallback():
    """When kind is not in KIND_TO_CONVERTER, build Evidence from record fields."""
    record = {
        "id": "test-002",
        "kind": "user_input",
        "raw_text": "typed something",
        "source": "keyboard",
        "captured_at": "2026-07-05T19:00:00+00:00",
        "location": {},
        "privacy_level": "local_only",
    }
    line = json.dumps(record)
    ev = EvidenceIntake.from_jsonl_line(line)
    assert hasattr(ev, "id") and hasattr(ev, "kind")
    assert ev.kind == "user_input"
    assert ev.raw_text == "typed something"


# ---------------------------------------------------------------------------
# WebAdapter — clipboard and bookmark conversion
# ---------------------------------------------------------------------------

def test_web_adapter_from_clipboard():
    """from_clipboard converts clipboard text + URL into a web_page Evidence."""
    adapter = WebAdapter()
    ev = adapter.from_clipboard(
        text="Some copied text from a web page.",
        url="https://example.com/article",
    )
    assert isinstance(ev, WakeEvidence)
    assert ev.kind == "web_page"
    assert ev.raw_text == "Some copied text from a web page."
    assert ev.source == "https://example.com/article"
    assert ev.privacy_level == "can_embed"
    assert ev.captured_at != ""


def test_web_adapter_from_clipboard_no_semantic_fields():
    """Evidence from clipboard must not contain forbidden semantic fields."""
    adapter = WebAdapter()
    ev = adapter.from_clipboard(text="Clipboard content", url="https://example.com")
    d = ev.to_dict()
    for forbidden in ("normalized_text", "entities", "event_summary", "confidence", "ttl"):
        assert forbidden not in d


def test_web_adapter_from_bookmark():
    """from_bookmark converts a bookmark dict into a web_page Evidence."""
    adapter = WebAdapter()
    bookmark = {
        "url": "https://example.com/docs",
        "title": "Documentation",
        "description": "Official documentation site.",
        "timestamp": "2026-07-05T20:00:00+00:00",
    }
    ev = adapter.from_bookmark(bookmark)
    assert isinstance(ev, WakeEvidence)
    assert ev.kind == "web_page"
    assert ev.raw_text == "Official documentation site."
    assert ev.source == "https://example.com/docs"
    assert ev.privacy_level == "can_embed"
    assert ev.captured_at == "2026-07-05T20:00:00+00:00"


def test_web_adapter_from_bookmark_minimal():
    """from_bookmark works with only a URL (no title/description/timestamp)."""
    adapter = WebAdapter()
    bookmark = {"url": "https://example.com"}
    ev = adapter.from_bookmark(bookmark)
    assert isinstance(ev, WakeEvidence)
    assert ev.kind == "web_page"
    assert ev.source == "https://example.com"
    assert ev.privacy_level == "can_embed"
    assert ev.captured_at != ""
