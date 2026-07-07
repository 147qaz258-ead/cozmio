#!/usr/bin/env python3
"""Export Cozmio screen-memory OCR frames as Wake Evidence JSONL."""
from __future__ import annotations

import argparse
import json
import os
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

_REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(_REPO_ROOT))

from latent_world_core.wake_evidence import Evidence, validate_schema_dict  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser(description="Export screen_memory.db OCR frames to Wake Evidence JSONL")
    parser.add_argument("--db-path", default=str(default_screen_memory_db()))
    parser.add_argument("--output-path", default=str(Path(__file__).resolve().parents[1] / "data" / "raw_ocr_export.jsonl"))
    parser.add_argument("--manifest-path", default=None)
    parser.add_argument("--limit", type=int, default=100)
    parser.add_argument("--min-text-chars", type=int, default=1)
    parser.add_argument("--newest-first", action="store_true")
    args = parser.parse_args()

    result = export_screen_memory_evidence(
        db_path=Path(args.db_path),
        output_path=Path(args.output_path),
        manifest_path=Path(args.manifest_path) if args.manifest_path else None,
        limit=args.limit,
        min_text_chars=args.min_text_chars,
        newest_first=args.newest_first,
    )
    print(json.dumps(result, ensure_ascii=False))
    return 0


def default_screen_memory_db() -> Path:
    local_app_data = os.environ.get("LOCALAPPDATA")
    if not local_app_data:
        return Path("screen_memory.db")
    return Path(local_app_data) / "cozmio" / "perception" / "screen" / "db" / "screen_memory.db"


def export_screen_memory_evidence(
    *,
    db_path: Path,
    output_path: Path,
    manifest_path: Path | None = None,
    limit: int = 100,
    min_text_chars: int = 1,
    newest_first: bool = False,
) -> dict[str, Any]:
    if limit < 1:
        raise ValueError("limit must be >= 1")
    if min_text_chars < 0:
        raise ValueError("min_text_chars must be >= 0")
    if not db_path.exists():
        raise FileNotFoundError(f"screen memory db not found: {db_path}")

    records = read_screen_memory_evidence(
        db_path=db_path,
        limit=limit,
        min_text_chars=min_text_chars,
        newest_first=newest_first,
    )
    output_path.parent.mkdir(parents=True, exist_ok=True)
    with output_path.open("w", encoding="utf-8") as fh:
        for record in records:
            validation = validate_schema_dict(record)
            if not validation.is_valid:
                raise ValueError(f"invalid evidence record {record.get('id')}: {validation.message}")
            Evidence.from_dict(record)
            fh.write(json.dumps(record, ensure_ascii=False) + "\n")

    manifest = {
        "schema_version": "1",
        "source_kind": "screen_memory_db",
        "created_at": datetime.now(timezone.utc).isoformat(),
        "db_path": str(db_path),
        "db_exists": db_path.exists(),
        "db_size_bytes": db_path.stat().st_size if db_path.exists() else 0,
        "output_path": str(output_path),
        "output_records": len(records),
        "limit": limit,
        "min_text_chars": min_text_chars,
        "newest_first": newest_first,
        "first_event_id": records[0]["id"] if records else None,
        "last_event_id": records[-1]["id"] if records else None,
    }
    target_manifest = manifest_path or output_path.with_suffix(output_path.suffix + ".manifest.json")
    target_manifest.parent.mkdir(parents=True, exist_ok=True)
    target_manifest.write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return {
        "output_path": str(output_path),
        "manifest_path": str(target_manifest),
        "records": len(records),
        "source_kind": "screen_memory_db",
    }


def read_screen_memory_evidence(
    *,
    db_path: Path,
    limit: int,
    min_text_chars: int,
    newest_first: bool,
) -> list[dict[str, Any]]:
    connection = sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)
    connection.row_factory = sqlite3.Row
    try:
        frames = _candidate_frames(connection, limit=limit, newest_first=newest_first)
        records: list[dict[str, Any]] = []
        for frame in frames:
            effective_frame_id = str(frame["effective_ocr_frame_id"] or frame["frame_id"])
            lines = _ocr_lines(connection, effective_frame_id)
            raw_text = _raw_text(lines)
            if len(raw_text.strip()) < min_text_chars:
                continue
            records.append(_record_from_frame(frame, effective_frame_id, lines, raw_text))
        return records
    finally:
        connection.close()


def _candidate_frames(
    connection: sqlite3.Connection,
    *,
    limit: int,
    newest_first: bool,
) -> list[sqlite3.Row]:
    order = "DESC" if newest_first else "ASC"
    rows = connection.execute(
        f"""
        SELECT
            f.frame_id,
            f.timestamp_ms,
            f.segment_id,
            f.window_event_id,
            f.ocr_status,
            f.ocr_inherited_from_frame_id,
            COALESCE(f.ocr_inherited_from_frame_id, f.frame_id) AS effective_ocr_frame_id,
            f.ocr_rect_x,
            f.ocr_rect_y,
            f.ocr_rect_w,
            f.ocr_rect_h,
            we.window_title,
            we.process_name,
            we.screen_rect_x,
            we.screen_rect_y,
            we.screen_rect_w,
            we.screen_rect_h
        FROM frames f
        LEFT JOIN window_events we ON we.event_id = f.window_event_id
        WHERE EXISTS (
            SELECT 1
            FROM ocr_lines ol
            WHERE ol.frame_id = COALESCE(f.ocr_inherited_from_frame_id, f.frame_id)
              AND TRIM(ol.text) != ''
        )
        ORDER BY f.timestamp_ms {order}
        LIMIT ?
        """,
        (limit,),
    ).fetchall()
    if newest_first:
        return list(rows)
    return list(rows)


def _ocr_lines(connection: sqlite3.Connection, frame_id: str) -> list[sqlite3.Row]:
    return connection.execute(
        """
        SELECT source_rowid, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, source
        FROM ocr_lines
        WHERE frame_id = ? AND TRIM(text) != ''
        ORDER BY COALESCE(bbox_y1, 0), COALESCE(bbox_x1, 0), source_rowid
        """,
        (frame_id,),
    ).fetchall()


def _raw_text(lines: list[sqlite3.Row]) -> str:
    return "\n".join(str(line["text"]).strip() for line in lines if str(line["text"]).strip())


def _record_from_frame(
    frame: sqlite3.Row,
    effective_frame_id: str,
    lines: list[sqlite3.Row],
    raw_text: str,
) -> dict[str, Any]:
    location: dict[str, Any] = {
        "frame_id": str(frame["frame_id"]),
        "effective_ocr_frame_id": effective_frame_id,
        "segment_id": _optional_str(frame["segment_id"]),
        "window_event_id": _optional_str(frame["window_event_id"]),
        "process_name": _optional_str(frame["process_name"]),
        "window_title": _optional_str(frame["window_title"]),
        "ocr_status": _optional_str(frame["ocr_status"]),
        "line_count": len(lines),
        "line_source_rowids": [int(line["source_rowid"]) for line in lines if line["source_rowid"] is not None],
        "ocr_rect": _rect(frame, "ocr_rect"),
        "screen_rect": _rect(frame, "screen_rect"),
        "line_bbox_bounds": _line_bbox_bounds(lines),
    }
    return {
        "id": f"screen:{frame['frame_id']}",
        "kind": "ocr_span",
        "raw_text": raw_text,
        "source": "screen_memory",
        "captured_at": _timestamp_ms_to_iso(int(frame["timestamp_ms"])),
        "privacy_level": "local_only",
        "location": location,
    }


def _timestamp_ms_to_iso(timestamp_ms: int) -> str:
    return datetime.fromtimestamp(timestamp_ms / 1000, timezone.utc).isoformat().replace("+00:00", "Z")


def _optional_str(value: Any) -> str | None:
    if value is None:
        return None
    return str(value)


def _rect(row: sqlite3.Row, prefix: str) -> list[int] | None:
    values = [row[f"{prefix}_x"], row[f"{prefix}_y"], row[f"{prefix}_w"], row[f"{prefix}_h"]]
    if any(value is None for value in values):
        return None
    return [int(value) for value in values]


def _line_bbox_bounds(lines: list[sqlite3.Row]) -> list[int] | None:
    boxes = [
        (line["bbox_x1"], line["bbox_y1"], line["bbox_x2"], line["bbox_y2"])
        for line in lines
        if None not in (line["bbox_x1"], line["bbox_y1"], line["bbox_x2"], line["bbox_y2"])
    ]
    if not boxes:
        return None
    return [
        int(min(box[0] for box in boxes)),
        int(min(box[1] for box in boxes)),
        int(max(box[2] for box in boxes)),
        int(max(box[3] for box in boxes)),
    ]


if __name__ == "__main__":
    raise SystemExit(main())
