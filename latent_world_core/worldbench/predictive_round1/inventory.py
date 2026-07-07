from __future__ import annotations

import argparse
import json
import sqlite3
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .canonical import file_sha256, normalize_path_ref, safe_int, sha256_json
from .schema import write_json


INVENTORY_VERSION = "cozmio_predictive_round1_source_inventory_v1"


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def mtime_iso(path: Path) -> str:
    return datetime.fromtimestamp(path.stat().st_mtime, tz=timezone.utc).isoformat()


def count_files(root: Path, suffixes: set[str] | None = None) -> tuple[int, int, list[str], int | None, int | None]:
    count = 0
    bytes_total = 0
    samples: list[str] = []
    min_mtime: int | None = None
    max_mtime: int | None = None
    if not root.exists():
        return 0, 0, [], None, None
    for path in root.rglob("*"):
        if not path.is_file():
            continue
        if suffixes and path.suffix.lower() not in suffixes:
            continue
        try:
            stat = path.stat()
        except OSError:
            continue
        count += 1
        bytes_total += stat.st_size
        ts_ms = int(stat.st_mtime * 1000)
        min_mtime = ts_ms if min_mtime is None else min(min_mtime, ts_ms)
        max_mtime = ts_ms if max_mtime is None else max(max_mtime, ts_ms)
        if len(samples) < 8:
            samples.append(normalize_path_ref(path, root.parent.parent if root.name == "videos" else root.parent))
    return count, bytes_total, samples, min_mtime, max_mtime


def sqlite_table_info(db_path: Path, table: str) -> dict[str, Any]:
    if not db_path.exists():
        return {
            "path": str(db_path),
            "exists": False,
            "row_count": 0,
            "schema_columns": [],
            "sample_refs": [],
        }
    conn = sqlite3.connect(db_path)
    conn.row_factory = sqlite3.Row
    try:
        columns = [dict(row) for row in conn.execute(f"PRAGMA table_info({table})")]
        row_count = safe_int(conn.execute(f"SELECT COUNT(*) AS count FROM {table}").fetchone()["count"])
        sample_refs: list[str] = []
        key_column = {
            "frames": "frame_id",
            "ocr_lines": "source_rowid",
            "segments": "segment_id",
            "window_events": "event_id",
        }.get(table)
        if key_column:
            for row in conn.execute(f"SELECT {key_column} AS ref FROM {table} LIMIT 8"):
                sample_refs.append(str(row["ref"]))
        min_timestamp_ms: int | None = None
        max_timestamp_ms: int | None = None
        if table in {"frames", "window_events"}:
            row = conn.execute(f"SELECT MIN(timestamp_ms) AS min_ts, MAX(timestamp_ms) AS max_ts FROM {table}").fetchone()
            min_timestamp_ms = row["min_ts"]
            max_timestamp_ms = row["max_ts"]
        elif table == "segments":
            row = conn.execute("SELECT MIN(started_at_ms) AS min_ts, MAX(ended_at_ms) AS max_ts FROM segments").fetchone()
            min_timestamp_ms = row["min_ts"]
            max_timestamp_ms = row["max_ts"]
        return {
            "path": normalize_path_ref(db_path, db_path.parents[2]),
            "exists": True,
            "size_bytes": db_path.stat().st_size,
            "row_count": row_count,
            "mtime_utc": mtime_iso(db_path),
            "min_timestamp_ms": min_timestamp_ms,
            "max_timestamp_ms": max_timestamp_ms,
            "schema_columns": columns,
            "sample_refs": sample_refs,
            "freshness_status": "source_table",
        }
    finally:
        conn.close()


def count_jsonl_rows(root: Path) -> tuple[int, int, list[str], int | None, int | None]:
    rows = 0
    files = 0
    samples: list[str] = []
    min_mtime: int | None = None
    max_mtime: int | None = None
    if not root.exists():
        return 0, 0, [], None, None
    for path in root.rglob("*.jsonl"):
        if not path.is_file():
            continue
        files += 1
        try:
            stat = path.stat()
            ts_ms = int(stat.st_mtime * 1000)
            min_mtime = ts_ms if min_mtime is None else min(min_mtime, ts_ms)
            max_mtime = ts_ms if max_mtime is None else max(max_mtime, ts_ms)
            with path.open("r", encoding="utf-8", errors="replace") as handle:
                for line in handle:
                    if line.strip():
                        rows += 1
        except OSError:
            continue
        if len(samples) < 8:
            samples.append(normalize_path_ref(path, root.parent))
    return files, rows, samples, min_mtime, max_mtime


def root_entry(data_root: Path, relative: str, suffixes: set[str] | None = None) -> dict[str, Any]:
    path = data_root / relative
    if path.is_file():
        stat = path.stat()
        return {
            "path": relative,
            "exists": True,
            "size_bytes": stat.st_size,
            "row_count": None,
            "mtime_utc": mtime_iso(path),
            "min_timestamp_ms": int(stat.st_mtime * 1000),
            "max_timestamp_ms": int(stat.st_mtime * 1000),
            "schema_columns": [],
            "sample_refs": [relative],
            "freshness_status": "file_present",
        }
    count, bytes_total, samples, min_ts, max_ts = count_files(path, suffixes)
    return {
        "path": relative,
        "exists": path.exists(),
        "size_bytes": bytes_total,
        "row_count": count,
        "mtime_utc": mtime_iso(path) if path.exists() else "",
        "min_timestamp_ms": min_ts,
        "max_timestamp_ms": max_ts,
        "schema_columns": [],
        "sample_refs": samples,
        "freshness_status": "directory_present" if path.exists() else "missing",
    }


def projection_freshness(data_root: Path, source_max_timestamp_ms: int | None) -> dict[str, Any]:
    current = data_root / "world" / "current.md"
    if not current.exists():
        return {
            "schema_version": "cozmio_predictive_round1_projection_freshness_v1",
            "world_current_ref": "world/current.md",
            "freshness_status": "missing",
            "source_range": {"max_timestamp_ms": source_max_timestamp_ms},
            "projection_hash": sha256_json({"missing": "world/current.md"}),
            "checks": {"exists": False},
        }
    stat = current.stat()
    projection_mtime_ms = int(stat.st_mtime * 1000)
    if source_max_timestamp_ms is None:
        status = "unknown"
    elif projection_mtime_ms + 1_000 < source_max_timestamp_ms:
        status = "stale"
    else:
        status = "fresh"
    return {
        "schema_version": "cozmio_predictive_round1_projection_freshness_v1",
        "world_current_ref": "world/current.md",
        "freshness_status": status,
        "source_range": {
            "max_timestamp_ms": source_max_timestamp_ms,
            "projection_mtime_ms": projection_mtime_ms,
        },
        "projection_hash": file_sha256(current),
        "checks": {
            "exists": True,
            "projection_mtime_not_older_than_source": status == "fresh",
            "referenced_source_path_check": "not_claimed",
        },
    }


def build_inventory(data_root: Path) -> dict[str, Any]:
    db_path = data_root / "screen_memory" / "screen_memory.db"
    tables = {
        table: sqlite_table_info(db_path, table)
        for table in ("frames", "ocr_lines", "segments", "window_events")
    }
    jpg_count, jpg_bytes, jpg_samples, jpg_min_ts, jpg_max_ts = count_files(
        data_root / "screen_memory" / "videos",
        {".jpg", ".jpeg", ".png"},
    )
    mp4_count, mp4_bytes, mp4_samples, mp4_min_ts, mp4_max_ts = count_files(
        data_root / "screen_memory" / "videos",
        {".mp4"},
    )
    fact_files, fact_rows, fact_samples, fact_min_ts, fact_max_ts = count_jsonl_rows(data_root / "fact_stream")
    session_files, session_rows, session_samples, session_min_ts, session_max_ts = count_jsonl_rows(data_root / "sessions")
    trace_files, trace_rows, trace_samples, trace_min_ts, trace_max_ts = count_jsonl_rows(data_root / "traces")
    world_entry = root_entry(data_root, "world")
    frames_max = tables["frames"].get("max_timestamp_ms")
    projection = projection_freshness(data_root, safe_int(frames_max) if frames_max is not None else None)
    resources = {
        "screen_memory_db": root_entry(data_root, "screen_memory/screen_memory.db"),
        "frames": tables["frames"],
        "ocr_lines": tables["ocr_lines"],
        "segments": tables["segments"],
        "window_events": tables["window_events"],
        "visual_images": {
            "path": "screen_memory/videos",
            "exists": (data_root / "screen_memory" / "videos").exists(),
            "size_bytes": jpg_bytes,
            "row_count": jpg_count,
            "mtime_utc": "",
            "min_timestamp_ms": jpg_min_ts,
            "max_timestamp_ms": jpg_max_ts,
            "schema_columns": [],
            "sample_refs": jpg_samples,
            "freshness_status": "directory_present",
        },
        "visual_mp4": {
            "path": "screen_memory/videos",
            "exists": (data_root / "screen_memory" / "videos").exists(),
            "size_bytes": mp4_bytes,
            "row_count": mp4_count,
            "mtime_utc": "",
            "min_timestamp_ms": mp4_min_ts,
            "max_timestamp_ms": mp4_max_ts,
            "schema_columns": [],
            "sample_refs": mp4_samples,
            "freshness_status": "directory_present",
        },
        "fact_stream": {
            "path": "fact_stream",
            "exists": (data_root / "fact_stream").exists(),
            "size_bytes": None,
            "row_count": fact_rows,
            "file_count": fact_files,
            "mtime_utc": "",
            "min_timestamp_ms": fact_min_ts,
            "max_timestamp_ms": fact_max_ts,
            "schema_columns": [],
            "sample_refs": fact_samples,
            "freshness_status": "directory_present" if (data_root / "fact_stream").exists() else "missing",
        },
        "sessions": {
            "path": "sessions",
            "exists": (data_root / "sessions").exists(),
            "size_bytes": None,
            "row_count": session_rows,
            "file_count": session_files,
            "mtime_utc": "",
            "min_timestamp_ms": session_min_ts,
            "max_timestamp_ms": session_max_ts,
            "schema_columns": [],
            "sample_refs": session_samples,
            "freshness_status": "directory_present" if (data_root / "sessions").exists() else "missing",
        },
        "traces": {
            "path": "traces",
            "exists": (data_root / "traces").exists(),
            "size_bytes": None,
            "row_count": trace_rows,
            "file_count": trace_files,
            "mtime_utc": "",
            "min_timestamp_ms": trace_min_ts,
            "max_timestamp_ms": trace_max_ts,
            "schema_columns": [],
            "sample_refs": trace_samples,
            "freshness_status": "directory_present" if (data_root / "traces").exists() else "missing",
        },
        "world": world_entry,
        "runtime_state": root_entry(data_root, "runtime_state.json"),
    }
    coverage = {
        "schema_version": "cozmio_predictive_round1_coverage_report_v1",
        "screen_frames": tables["frames"].get("row_count", 0),
        "ocr_lines": tables["ocr_lines"].get("row_count", 0),
        "window_events": tables["window_events"].get("row_count", 0),
        "segments": tables["segments"].get("row_count", 0),
        "visual_files": jpg_count,
        "mp4_files": mp4_count,
        "fact_stream_rows": fact_rows,
        "session_rows": session_rows,
        "trace_rows": trace_rows,
        "world_projection_rows": 1 if (data_root / "world" / "current.md").exists() else 0,
        "freshness_failures": [
            {"source": "world/current.md", "freshness_status": projection["freshness_status"]}
        ]
        if projection["freshness_status"] == "stale"
        else [],
    }
    return {
        "schema_version": INVENTORY_VERSION,
        "generated_at": now_iso(),
        "data_root": str(data_root),
        "resources": resources,
        "coverage_report": coverage,
        "projection_freshness": projection,
    }


def write_inventory_outputs(data_root: Path, out_dir: Path) -> dict[str, Any]:
    inventory = build_inventory(data_root)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_json(out_dir / "source_inventory.json", inventory)
    write_json(out_dir / "coverage_report.json", inventory["coverage_report"])
    write_json(out_dir / "projection_freshness.json", inventory["projection_freshness"])
    return inventory


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Predictive Round 1 local source inventory")
    parser.add_argument("--data-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    inventory = write_inventory_outputs(args.data_root, args.out)
    coverage = inventory["coverage_report"]
    print(f"source_inventory={args.out / 'source_inventory.json'}")
    print(f"screen_frames={coverage['screen_frames']}")
    print(f"ocr_lines={coverage['ocr_lines']}")
    print(f"window_events={coverage['window_events']}")
    print(f"visual_files={coverage['visual_files']}")
    print(f"projection_freshness={inventory['projection_freshness']['freshness_status']}")


if __name__ == "__main__":
    main()
