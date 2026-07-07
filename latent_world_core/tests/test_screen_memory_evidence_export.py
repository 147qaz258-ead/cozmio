from __future__ import annotations

import json
import sqlite3
import sys
from pathlib import Path

_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.scripts.export_screen_memory_evidence import (  # noqa: E402
    export_screen_memory_evidence,
    read_screen_memory_evidence,
)
from latent_world_core.wake_evidence import validate_schema_dict  # noqa: E402


def test_export_screen_memory_evidence_writes_canonical_jsonl(tmp_path: Path) -> None:
    db_path = _make_screen_memory_db(tmp_path)
    output_path = tmp_path / "raw_ocr_export.jsonl"

    result = export_screen_memory_evidence(
        db_path=db_path,
        output_path=output_path,
        limit=10,
        min_text_chars=1,
    )

    rows = [json.loads(line) for line in output_path.read_text(encoding="utf-8").splitlines()]
    assert result["records"] == 2
    assert len(rows) == 2
    first = rows[0]
    assert validate_schema_dict(first).is_valid
    assert first["id"] == "screen:frame-1"
    assert first["kind"] == "ocr_span"
    assert first["source"] == "screen_memory"
    assert first["privacy_level"] == "local_only"
    assert first["raw_text"] == "top text\nbottom text"
    assert first["captured_at"] == "2026-01-01T00:00:00Z"
    assert first["location"]["frame_id"] == "frame-1"
    assert first["location"]["effective_ocr_frame_id"] == "frame-1"
    assert first["location"]["process_name"] == "Code.exe"
    assert first["location"]["window_title"] == "Editor"
    assert first["location"]["line_count"] == 2
    assert first["location"]["line_bbox_bounds"] == [5, 10, 110, 60]
    assert "confidence" not in first
    assert "confidence" not in first["location"]

    manifest = json.loads((tmp_path / "raw_ocr_export.jsonl.manifest.json").read_text(encoding="utf-8"))
    assert manifest["source_kind"] == "screen_memory_db"
    assert manifest["output_records"] == 2


def test_export_uses_inherited_ocr_frame_without_exporting_semantic_fields(tmp_path: Path) -> None:
    db_path = _make_screen_memory_db(tmp_path)

    records = read_screen_memory_evidence(
        db_path=db_path,
        limit=10,
        min_text_chars=1,
        newest_first=False,
    )

    inherited = records[1]
    assert inherited["id"] == "screen:frame-2"
    assert inherited["raw_text"] == "top text\nbottom text"
    assert inherited["location"]["frame_id"] == "frame-2"
    assert inherited["location"]["effective_ocr_frame_id"] == "frame-1"
    forbidden = {
        "importance",
        "urgency",
        "user_intent",
        "task_stage",
        "workspace_hint",
        "is_focused",
        "stuck",
        "confidence",
    }
    assert forbidden.isdisjoint(inherited.keys())
    assert forbidden.isdisjoint(inherited["location"].keys())


def _make_screen_memory_db(tmp_path: Path) -> Path:
    db_path = tmp_path / "screen_memory.db"
    connection = sqlite3.connect(db_path)
    try:
        connection.executescript(
            """
            CREATE TABLE frames (
                frame_id TEXT PRIMARY KEY,
                timestamp_ms INTEGER NOT NULL,
                video_path TEXT NOT NULL,
                offset_ms INTEGER NOT NULL,
                segment_id TEXT NOT NULL,
                window_event_id TEXT,
                ocr_status TEXT NOT NULL DEFAULT 'pending',
                storage_kind TEXT NOT NULL DEFAULT 'mp4',
                ocr_inherited_from_frame_id TEXT,
                ocr_rect_x INTEGER,
                ocr_rect_y INTEGER,
                ocr_rect_w INTEGER,
                ocr_rect_h INTEGER,
                ocr_rect_reason TEXT
            );
            CREATE TABLE ocr_lines (
                source_rowid INTEGER PRIMARY KEY,
                frame_id TEXT NOT NULL,
                text TEXT NOT NULL,
                bbox_x1 INTEGER,
                bbox_y1 INTEGER,
                bbox_x2 INTEGER,
                bbox_y2 INTEGER,
                confidence REAL,
                source TEXT NOT NULL DEFAULT 'paddle'
            );
            CREATE TABLE window_events (
                event_id TEXT PRIMARY KEY,
                timestamp_ms INTEGER NOT NULL,
                trigger_reason TEXT NOT NULL,
                window_title TEXT,
                process_name TEXT,
                pid INTEGER,
                cwd TEXT,
                nearest_frame_id TEXT,
                screen_rect_x INTEGER,
                screen_rect_y INTEGER,
                screen_rect_w INTEGER,
                screen_rect_h INTEGER
            );
            """
        )
        connection.execute(
            """
            INSERT INTO window_events (
                event_id, timestamp_ms, trigger_reason, window_title, process_name,
                pid, cwd, nearest_frame_id, screen_rect_x, screen_rect_y, screen_rect_w, screen_rect_h
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            ("win-1", 1767225600000, "Test", "Editor", "Code.exe", 123, None, "frame-1", 1, 2, 800, 600),
        )
        connection.execute(
            """
            INSERT INTO frames (
                frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id,
                ocr_status, storage_kind, ocr_inherited_from_frame_id,
                ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            ("frame-1", 1767225600000, "video.mp4", 0, "segment-1", "win-1", "complete", "mp4", None, 10, 20, 300, 200, "test"),
        )
        connection.execute(
            """
            INSERT INTO frames (
                frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id,
                ocr_status, storage_kind, ocr_inherited_from_frame_id,
                ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            ("frame-2", 1767225601000, "video.mp4", 1000, "segment-1", "win-1", "inherited", "mp4", "frame-1", 10, 20, 300, 200, "test"),
        )
        connection.executemany(
            """
            INSERT INTO ocr_lines (
                source_rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence, source
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            [
                (2, "frame-1", "bottom text", 5, 40, 110, 60, 0.4, "paddle"),
                (1, "frame-1", "top text", 5, 10, 90, 30, 0.9, "paddle"),
            ],
        )
        connection.commit()
    finally:
        connection.close()
    return db_path
