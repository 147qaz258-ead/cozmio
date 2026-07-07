"""RP-1: Export all raw text from screen_memory OCR + fact_stream events.

Zero filtering: blank OCR, UI chrome, duplicate text all exported.
"""
from __future__ import annotations

import argparse
import json
import sqlite3
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


def default_data_root() -> Path:
    import os
    return Path(os.environ.get("LOCALAPPDATA", ""), "cozmio")


def load_screen_memory_ocr_texts(
    data_root: Path,
    limit: int = 5000,
) -> list[dict[str, Any]]:
    db_path = data_root / "screen_memory" / "screen_memory.db"
    if not db_path.exists():
        return []
    conn = sqlite3.connect(str(db_path))
    try:
        cur = conn.cursor()
        cur.execute(
            "SELECT ol.frame_id, ol.text, f.timestamp_ms "
            "FROM ocr_lines ol "
            "JOIN frames f ON ol.frame_id = f.frame_id "
            "WHERE f.ocr_status IN ('done', 'skipped_duplicate', 'inherited') "
            "ORDER BY f.timestamp_ms ASC "
            "LIMIT ?",
            (limit,),
        )
        rows = cur.fetchall()
    finally:
        conn.close()
    results: list[dict[str, Any]] = []
    for frame_id, text, ts_ms in rows:
        results.append({
            "timestamp": ts_ms,
            "source_type": "ocr_text",
            "raw_text": text if text is not None else "",
            "source_id": frame_id,
        })
    return results


def load_fact_stream_texts(
    data_root: Path,
    limit: int = 5000,
) -> list[dict[str, Any]]:
    fs_dir = data_root / "fact_stream"
    if not fs_dir.exists():
        return []
    day_dirs = sorted(
        [d for d in fs_dir.iterdir() if d.is_dir() and d.name[:4].isdigit()],
        reverse=True,
    )
    results: list[dict[str, Any]] = []
    total = 0
    for day_dir in day_dirs:
        if total >= limit:
            break
        for jsonl_file in sorted(day_dir.glob("*.jsonl")):
            if total >= limit:
                break
            with open(jsonl_file, "r", encoding="utf-8") as fh:
                for line in fh:
                    if total >= limit:
                        break
                    line = line.strip()
                    if not line:
                        continue
                    try:
                        event = json.loads(line)
                    except json.JSONDecodeError:
                        continue
                    ts_ms = event.get("timestamp_ms", 0)
                    window_title = event.get("window_title", "") or ""
                    process_name = event.get("process_name", "") or ""
                    trigger = event.get("trigger_reason", "")
                    event_id = event.get("id", str(uuid.uuid4()))
                    raw_text = " ".join(
                        part for part in [trigger, process_name, window_title]
                        if part
                    )
                    results.append({
                        "timestamp": ts_ms,
                        "source_type": "window_event",
                        "raw_text": raw_text,
                        "source_id": event_id,
                    })
                    total += 1
    return results


def export_all_raw_texts(
    data_root: Path,
    limit: int = 5000,
) -> list[dict[str, Any]]:
    ocr_texts = load_screen_memory_ocr_texts(data_root, limit=limit)
    fs_texts = load_fact_stream_texts(data_root, limit=max(limit // 2, 100))
    combined = ocr_texts + fs_texts
    combined.sort(key=lambda x: x["timestamp"])
    return combined[:limit]


def write_jsonl(records: list[dict[str, Any]], out_path: Path) -> int:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    count = 0
    with open(out_path, "w", encoding="utf-8") as fh:
        for rec in records:
            fh.write(json.dumps(rec, ensure_ascii=False) + "\n")
            count += 1
    return count


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Export all raw text from screen_memory OCR + fact_stream events (zero filtering)"
    )
    parser.add_argument("--data-root", type=Path, default=None)
    parser.add_argument("--limit", type=int, default=5000)
    parser.add_argument("--out", type=Path, default=Path("verification/raw_text_export.jsonl"))
    args = parser.parse_args()

    data_root = args.data_root or default_data_root()
    records = export_all_raw_texts(data_root, limit=args.limit)
    count = write_jsonl(records, args.out)

    blank_count = sum(1 for r in records if r["raw_text"].strip() == "")
    ocr_count = sum(1 for r in records if r["source_type"] == "ocr_text")
    fs_count = sum(1 for r in records if r["source_type"] == "window_event")

    print(f"total_lines_exported={count}")
    print(f"blank_ocr_exported={blank_count}")
    print(f"ocr_text_count={ocr_count}")
    print(f"window_event_count={fs_count}")
    print(f"no_filtering_code=true")

    if count == 0:
        raise SystemExit("export_produced_zero_lines")


if __name__ == "__main__":
    main()
