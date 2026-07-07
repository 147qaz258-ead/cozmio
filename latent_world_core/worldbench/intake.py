from __future__ import annotations

import argparse
import json
import os
import sqlite3
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def load_manifest(path: Path) -> dict[str, Any]:
    with path.open("r", encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, dict):
        raise ValueError("manifest must be a JSON object")
    return data


def raw_text_from_payload(payload: Any) -> str:
    if isinstance(payload, dict):
        for key in ("raw_text", "text", "window_title", "line_text"):
            value = payload.get(key)
            if value is not None:
                return str(value)
        return json.dumps(payload, ensure_ascii=False, sort_keys=True)
    if payload is None:
        return ""
    return str(payload)


def make_record(
    *,
    source_ref: str,
    source_type: str,
    raw_payload: Any,
    arrival_order: int,
    ingest_sequence: int,
    timestamp: str = "",
    capture_metadata: dict[str, Any] | None = None,
) -> dict[str, Any]:
    return {
        "record_id": f"raw-{ingest_sequence:08d}-{uuid.uuid4().hex[:8]}",
        "source_ref": source_ref,
        "timestamp": str(timestamp),
        "source_type": source_type,
        "raw_payload": raw_payload,
        "raw_text_or_event_payload": raw_text_from_payload(raw_payload),
        "arrival_order": arrival_order,
        "capture_metadata": capture_metadata or {},
        "ingest_sequence": ingest_sequence,
    }


def iter_jsonl_source(repo_root: Path, rel_path: str, start_sequence: int) -> Iterable[dict[str, Any]]:
    path = repo_root / rel_path
    sequence = start_sequence
    with path.open("r", encoding="utf-8") as handle:
        for line_no, line in enumerate(handle, start=1):
            line_text = line.rstrip("\n")
            try:
                payload: Any = json.loads(line_text) if line_text else {"line_text": ""}
            except json.JSONDecodeError as exc:
                payload = {"line_text": line_text, "parse_error": str(exc)}
            yield make_record(
                source_ref=f"{rel_path}:{line_no}",
                source_type=str(payload.get("source_type", "jsonl_record"))
                if isinstance(payload, dict)
                else "jsonl_record",
                raw_payload=payload,
                timestamp=str(payload.get("timestamp", ""))
                if isinstance(payload, dict)
                else "",
                arrival_order=line_no,
                ingest_sequence=sequence,
                capture_metadata={"source_file": rel_path, "line": line_no},
            )
            sequence += 1


def iter_file_source(repo_root: Path, rel_path: str, sequence: int) -> Iterable[dict[str, Any]]:
    path = repo_root / rel_path
    suffix = path.suffix.lower()
    if suffix == ".jsonl":
        yield from iter_jsonl_source(repo_root, rel_path, sequence)
        return
    if suffix in {".png", ".jpg", ".jpeg", ".webp"}:
        payload = {"file_path": rel_path, "media_type": suffix.lstrip(".")}
        text = ""
    else:
        text = path.read_text(encoding="utf-8", errors="replace")
        payload = {"file_path": rel_path, "text": text}
    yield make_record(
        source_ref=rel_path,
        source_type="artifact_file",
        raw_payload=payload,
        timestamp="",
        arrival_order=1,
        ingest_sequence=sequence,
        capture_metadata={"source_file": rel_path, "bytes": path.stat().st_size, "text_chars": len(text)},
    )


def replay_records(manifest_path: Path) -> list[dict[str, Any]]:
    manifest = load_manifest(manifest_path)
    repo_root = Path(str(manifest.get("repo_root", "."))).resolve()
    sources = [item for item in manifest.get("source_files", []) if item.get("exists")]
    sources.sort(key=lambda item: 0 if item.get("artifact_type") == "raw_input" else 1)
    records: list[dict[str, Any]] = []
    sequence = 0
    for source in sources:
        rel_path = str(source.get("path", ""))
        if not rel_path:
            continue
        before = len(records)
        records.extend(iter_file_source(repo_root, rel_path, sequence))
        sequence += len(records) - before
    return records


def live_records(limit: int) -> list[dict[str, Any]]:
    root = Path(os.environ.get("LOCALAPPDATA", ""), "cozmio")
    db_path = root / "screen_memory" / "screen_memory.db"
    records: list[dict[str, Any]] = []
    if db_path.exists():
        conn = sqlite3.connect(str(db_path))
        try:
            cur = conn.cursor()
            cur.execute(
                "SELECT frame_id, text, timestamp_ms FROM ocr_lines "
                "JOIN frames USING(frame_id) ORDER BY timestamp_ms DESC LIMIT ?",
                (limit,),
            )
            rows = list(reversed(cur.fetchall()))
        finally:
            conn.close()
        for idx, (frame_id, text, ts_ms) in enumerate(rows):
            records.append(
                make_record(
                    source_ref=f"{db_path}:{frame_id}",
                    source_type="live_ocr_text",
                    raw_payload={"raw_text": text if text is not None else "", "frame_id": frame_id},
                    timestamp=str(ts_ms),
                    arrival_order=idx,
                    ingest_sequence=idx,
                    capture_metadata={"data_root": str(root)},
                )
            )
    if not records:
        records.append(
            make_record(
                source_ref=str(root),
                source_type="live_probe_empty",
                raw_payload={"message": "no_new_data"},
                timestamp=now_iso(),
                arrival_order=0,
                ingest_sequence=0,
                capture_metadata={"data_root": str(root)},
            )
        )
    return records[:limit]


def write_jsonl(path: Path, records: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            json.dump(record, handle, sort_keys=True, ensure_ascii=False)
            handle.write("\n")


def load_raw_activity_log(path: Path) -> list[dict[str, Any]]:
    records = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            records.append(json.loads(line))
    return records


def main() -> None:
    parser = argparse.ArgumentParser(description="Worldbench unfiltered intake")
    parser.add_argument("--mode", choices=["replay", "live"], default="replay")
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--limit", type=int, default=100)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if args.mode == "replay":
        if args.manifest is None:
            raise SystemExit("--mode replay requires --manifest")
        records = replay_records(args.manifest)
    else:
        records = live_records(args.limit)
    write_jsonl(args.out, records)
    print(f"raw_activity_log={args.out}")
    print(f"raw_activity_count={len(records)}")


if __name__ == "__main__":
    main()
