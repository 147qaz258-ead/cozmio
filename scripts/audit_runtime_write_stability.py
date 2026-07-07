"""Audit Cozmio runtime write stability with mechanical data checks.

Exit codes:
  0 = pass
  1 = missing or blocking input
  2 = stability violations
"""

import argparse
import json
import os
import sqlite3
import sys
import time
from datetime import datetime, timezone
from pathlib import Path


MIN_RECT_W = 80
MIN_RECT_H = 80
MIN_ACTIVE_ROI_W = 160
MIN_ACTIVE_ROI_H = 120
WINDOW_LINK_MAX_DELTA_MS = 60_000
VIDEO_MAX_SPAN_MS = 10 * 60 * 1000


def parse_args():
    default_root = Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"
    p = argparse.ArgumentParser(description="Audit Cozmio runtime write stability")
    p.add_argument("--data-root", type=Path, default=default_root)
    p.add_argument("--fresh-only-minutes", type=int, default=15)
    p.add_argument("--out", type=Path, default=None, help="Optional JSON output path")
    p.add_argument("--sample", type=int, default=120)
    return p.parse_args()


def now_ms():
    return int(time.time() * 1000)


def iso_now():
    return datetime.now(timezone.utc).isoformat()


def ms_to_iso(value):
    if value is None:
        return None
    try:
        return datetime.fromtimestamp(int(value) / 1000, tz=timezone.utc).isoformat()
    except (OSError, ValueError, TypeError):
        return None


def file_mtime_ms(path):
    try:
        return int(path.stat().st_mtime * 1000)
    except OSError:
        return None


def parse_time_ms(value):
    if value is None:
        return None
    if isinstance(value, (int, float)):
        return int(value * 1000) if value < 10_000_000_000 else int(value)
    text = str(value).strip()
    if not text:
        return None
    if text.isdigit():
        raw = int(text)
        return raw * 1000 if raw < 10_000_000_000 else raw
    try:
        dt = datetime.fromisoformat(text.replace("Z", "+00:00"))
        return int(dt.timestamp() * 1000)
    except ValueError:
        return None


def connect(db_path):
    conn = sqlite3.connect(str(db_path), timeout=10)
    conn.row_factory = sqlite3.Row
    return conn


def table_exists(conn, name):
    row = conn.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (name,)
    ).fetchone()
    return row is not None


def columns(conn, table):
    return {r["name"] for r in conn.execute(f"PRAGMA table_info({table})")}


def scalar(conn, sql, params=()):
    row = conn.execute(sql, params).fetchone()
    return row[0] if row else None


def add_failure(result, code, detail=None):
    result["failures"].append({"code": code, "detail": detail})


def add_warning(result, code, detail=None):
    result["warnings"].append({"code": code, "detail": detail})


def rect_valid(x, y, w, h):
    if None in (x, y, w, h):
        return False
    return int(x) > -10_000 and int(y) > -10_000 and int(w) >= MIN_RECT_W and int(h) >= MIN_RECT_H


def resolve_video(data_root, video_path):
    if not video_path:
        return None
    raw = Path(video_path)
    candidates = [
        data_root / "screen_memory" / "videos" / video_path,
        data_root / "data" / "screen" / "videos" / video_path,
    ]
    if raw.is_absolute():
        candidates.append(raw)
    for path in candidates:
        if path.exists():
            return path
        tmp = Path(str(path) + ".tmp")
        if tmp.exists():
            return tmp
    return None


def audit_screen_memory(data_root, result, sample, cutoff_ms):
    db_path = data_root / "screen_memory" / "screen_memory.db"
    result["paths"]["screen_memory_db"] = str(db_path)
    if not db_path.exists():
        add_failure(result, "screen_memory_db_missing", str(db_path))
        result["exit_code"] = 1
        return None

    conn = connect(db_path)
    required = ["frames", "ocr_lines", "window_events"]
    missing = [name for name in required if not table_exists(conn, name)]
    if missing:
        add_failure(result, "screen_memory_required_tables_missing", missing)
        result["exit_code"] = 1
        conn.close()
        return None

    frame_cols = columns(conn, "frames")
    event_cols = columns(conn, "window_events")
    ocr_cols = columns(conn, "ocr_lines")
    link_table = table_exists(conn, "frame_event_links")
    if not link_table and "window_event_id" not in frame_cols:
        add_failure(result, "frame_window_link_source_missing", None)
        result["exit_code"] = 1
        conn.close()
        return None
    if not link_table:
        add_warning(result, "frame_event_links_table_missing_using_frames_window_event_id", None)

    needed_frame_cols = {
        "frame_id", "timestamp_ms", "ocr_status", "window_event_id", "video_path",
        "offset_ms", "ocr_inherited_from_frame_id", "ocr_rect_x", "ocr_rect_y",
        "ocr_rect_w", "ocr_rect_h", "ocr_rect_reason",
    }
    missing_cols = sorted(c for c in needed_frame_cols if c not in frame_cols)
    if missing_cols:
        add_failure(result, "frame_columns_missing", missing_cols)

    needed_ocr_cols = {"frame_id", "bbox_x1", "bbox_y1", "bbox_x2", "bbox_y2", "text"}
    missing_ocr = sorted(c for c in needed_ocr_cols if c not in ocr_cols)
    if missing_ocr:
        add_failure(result, "ocr_line_columns_missing", missing_ocr)

    needed_event_cols = {
        "event_id", "timestamp_ms", "screen_rect_x", "screen_rect_y",
        "screen_rect_w", "screen_rect_h",
    }
    missing_event = sorted(c for c in needed_event_cols if c not in event_cols)
    if missing_event:
        add_failure(result, "window_event_columns_missing", missing_event)

    c = result["counters"]
    c["fresh_frames"] = scalar(conn, "SELECT COUNT(*) FROM frames WHERE timestamp_ms >= ?", (cutoff_ms,)) or 0
    c["fresh_done_frames"] = scalar(
        conn, "SELECT COUNT(*) FROM frames WHERE timestamp_ms >= ? AND ocr_status='done'", (cutoff_ms,)
    ) or 0
    c["fresh_ocr_lines"] = scalar(
        conn,
        "SELECT COUNT(*) FROM ocr_lines ol JOIN frames f ON f.frame_id=ol.frame_id WHERE f.timestamp_ms >= ?",
        (cutoff_ms,),
    ) or 0
    c["fresh_window_events"] = scalar(
        conn, "SELECT COUNT(*) FROM window_events WHERE timestamp_ms >= ?", (cutoff_ms,)
    ) or 0
    c["fresh_done_without_ocr_lines"] = scalar(
        conn,
        """SELECT COUNT(*) FROM frames f
           WHERE f.timestamp_ms >= ? AND f.ocr_status='done'
           AND NOT EXISTS (SELECT 1 FROM ocr_lines ol WHERE ol.frame_id=f.frame_id)
           AND COALESCE(f.ocr_rect_reason,'') NOT IN ('no_text','empty_text','ocr_no_text')""",
        (cutoff_ms,),
    ) or 0
    c["fresh_skipped_duplicate"] = scalar(
        conn, "SELECT COUNT(*) FROM frames WHERE timestamp_ms >= ? AND ocr_status='skipped_duplicate'", (cutoff_ms,)
    ) or 0
    c["fresh_skipped_duplicate_without_inherited_ocr_from"] = scalar(
        conn,
        """SELECT COUNT(*) FROM frames
           WHERE timestamp_ms >= ? AND ocr_status='skipped_duplicate'
           AND (ocr_inherited_from_frame_id IS NULL OR ocr_inherited_from_frame_id='')""",
        (cutoff_ms,),
    ) or 0

    if c["fresh_frames"] == 0:
        add_failure(result, "no_fresh_frames", {"fresh_only_minutes": result["fresh_only_minutes"]})
    if c["fresh_done_without_ocr_lines"]:
        add_failure(result, "fresh_done_ocr_frames_without_lines_or_no_text", c["fresh_done_without_ocr_lines"])
    if c["fresh_skipped_duplicate_without_inherited_ocr_from"]:
        add_failure(result, "skipped_duplicate_without_inherited_ocr_from", c["fresh_skipped_duplicate_without_inherited_ocr_from"])

    rows = conn.execute(
        """SELECT f.frame_id, f.timestamp_ms, f.window_event_id, f.ocr_status,
                  f.ocr_rect_x, f.ocr_rect_y, f.ocr_rect_w, f.ocr_rect_h, f.ocr_rect_reason,
                  f.video_path, f.offset_ms,
                  we.timestamp_ms AS event_ts, we.screen_rect_x, we.screen_rect_y,
                  we.screen_rect_w, we.screen_rect_h
           FROM frames f LEFT JOIN window_events we ON we.event_id=f.window_event_id
           WHERE f.timestamp_ms >= ?
           ORDER BY f.timestamp_ms DESC LIMIT ?""",
        (cutoff_ms, sample),
    ).fetchall()
    result["sample_ids"]["fresh_frames"] = [r["frame_id"] for r in rows[: min(20, len(rows))]]

    link_bad = rect_bad = roi_tiny = video_missing = 0
    for r in rows:
        if r["window_event_id"]:
            if r["event_ts"] is None or abs(int(r["timestamp_ms"]) - int(r["event_ts"])) > WINDOW_LINK_MAX_DELTA_MS:
                link_bad += 1
            if not rect_valid(r["screen_rect_x"], r["screen_rect_y"], r["screen_rect_w"], r["screen_rect_h"]):
                rect_bad += 1
        reason = r["ocr_rect_reason"] or ""
        if reason.startswith("active_window"):
            if not rect_valid(r["ocr_rect_x"], r["ocr_rect_y"], r["ocr_rect_w"], r["ocr_rect_h"]):
                roi_tiny += 1
            elif int(r["ocr_rect_w"]) < MIN_ACTIVE_ROI_W or int(r["ocr_rect_h"]) < MIN_ACTIVE_ROI_H:
                roi_tiny += 1
        if r["video_path"] and resolve_video(data_root, r["video_path"]) is None:
            video_missing += 1

    c["sampled_fresh_frames"] = len(rows)
    c["sample_bad_window_link_delta"] = link_bad
    c["sample_bad_window_rect"] = rect_bad
    c["sample_tiny_active_window_roi"] = roi_tiny
    c["sample_missing_video_files"] = video_missing
    if link_bad:
        add_failure(result, "sample_frame_window_event_not_recent", link_bad)
    if rect_bad:
        add_failure(result, "sample_window_event_rect_invalid", rect_bad)
    if roi_tiny:
        add_failure(result, "sample_active_window_roi_tiny_or_invalid", roi_tiny)
    if video_missing:
        add_failure(result, "sample_video_file_missing", video_missing)

    audit_video_offsets(data_root, conn, result, sample, cutoff_ms)
    return conn


def audit_video_offsets(data_root, conn, result, sample, cutoff_ms):
    c = result["counters"]
    videos = conn.execute(
        """SELECT video_path, COUNT(*) AS cnt, MIN(offset_ms) AS min_offset,
                  MAX(offset_ms) AS max_offset, MIN(timestamp_ms) AS min_ts, MAX(timestamp_ms) AS max_ts
           FROM frames WHERE timestamp_ms >= ? AND video_path IS NOT NULL
           GROUP BY video_path ORDER BY max_ts DESC LIMIT ?""",
        (cutoff_ms, sample),
    ).fetchall()
    result["sample_ids"]["video_paths"] = [v["video_path"] for v in videos[:20]]
    tmp_count = finalized_count = missing = span_bad = nonmono = 0
    for v in videos:
        path = resolve_video(data_root, v["video_path"])
        if path is None:
            missing += 1
        elif str(path).endswith(".tmp"):
            tmp_count += 1
        else:
            finalized_count += 1
        if v["max_offset"] is not None and v["min_offset"] is not None:
            if int(v["max_offset"]) - int(v["min_offset"]) > VIDEO_MAX_SPAN_MS:
                span_bad += 1
        prev = None
        for r in conn.execute(
            "SELECT offset_ms FROM frames WHERE video_path=? ORDER BY timestamp_ms ASC LIMIT ?",
            (v["video_path"], sample),
        ):
            off = int(r["offset_ms"])
            if prev is not None and off < prev:
                nonmono += 1
                break
            prev = off
    c["sample_video_paths"] = len(videos)
    c["sample_video_tmp_paths"] = tmp_count
    c["sample_video_finalized_paths"] = finalized_count
    c["sample_video_missing_paths"] = missing
    c["sample_video_offset_span_too_large"] = span_bad
    c["sample_video_offset_nonmonotonic"] = nonmono
    if missing:
        add_failure(result, "video_paths_missing", missing)
    if span_bad:
        add_failure(result, "video_offset_span_too_large", span_bad)
    if nonmono:
        add_failure(result, "video_offset_nonmonotonic", nonmono)
    if tmp_count:
        add_warning(result, "video_tmp_paths_present", tmp_count)


def audit_world_and_vectors(data_root, result, cutoff_ms):
    current = data_root / "world" / "current.md"
    result["paths"]["world_current_md"] = str(current)
    world_mtime = file_mtime_ms(current)
    if world_mtime is None:
        add_warning(result, "world_current_md_missing", str(current))
    else:
        result["counters"]["world_current_age_ms"] = max(0, now_ms() - world_mtime)
        result["counters"]["world_current_fresh"] = int(world_mtime >= cutoff_ms)

    screen_db_mtime = file_mtime_ms(data_root / "screen_memory" / "screen_memory.db")
    fact_mtime = newest_mtime_ms(data_root / "fact_stream")
    result["counters"]["screen_memory_db_fresh_by_mtime"] = int((screen_db_mtime or 0) >= cutoff_ms)
    result["counters"]["fact_stream_fresh_by_mtime"] = int((fact_mtime or 0) >= cutoff_ms)
    if (screen_db_mtime or 0) >= cutoff_ms and world_mtime is not None and world_mtime < cutoff_ms:
        add_failure(result, "world_current_stale_while_screen_memory_fresh", None)
    if (fact_mtime or 0) >= cutoff_ms and world_mtime is not None and world_mtime < cutoff_ms:
        add_failure(result, "world_current_stale_while_fact_stream_fresh", None)

    vector_db = data_root / "memory" / "vector" / "index.sqlite"
    result["paths"]["vector_db"] = str(vector_db)
    if not vector_db.exists():
        add_warning(result, "vector_db_missing", str(vector_db))
        return
    try:
        conn = connect(vector_db)
        for table in ("raw_world_vectors", "memory_vectors"):
            if not table_exists(conn, table):
                add_warning(result, f"{table}_missing", None)
                continue
            cols = columns(conn, table)
            count = scalar(conn, f"SELECT COUNT(*) FROM {table}") or 0
            fresh = fresh_vector_count(conn, table, cols, cutoff_ms)
            result["counters"][f"{table}_rows"] = count
            result["counters"][f"{table}_fresh_rows"] = fresh
            if count > 0 and fresh == 0:
                add_warning(result, f"{table}_has_no_fresh_rows", {"rows": count})
        conn.close()
    except sqlite3.Error as exc:
        add_warning(result, "vector_db_read_error", str(exc))


def fresh_vector_count(conn, table, cols, cutoff_ms):
    candidates = [c for c in ("created_at", "source_mtime", "embedded_at") if c in cols]
    if not candidates:
        return 0
    total = 0
    for row in conn.execute(f"SELECT {', '.join(candidates)} FROM {table}"):
        values = [parse_time_ms(row[c]) for c in candidates]
        if any(v is not None and v >= cutoff_ms for v in values):
            total += 1
    return total


def newest_mtime_ms(root):
    if not root.exists():
        return None
    newest = None
    for path in root.rglob("*"):
        if not path.is_file():
            continue
        mt = file_mtime_ms(path)
        if mt is not None and (newest is None or mt > newest):
            newest = mt
    return newest


def main():
    args = parse_args()
    cutoff_ms = now_ms() - args.fresh_only_minutes * 60 * 1000
    result = {
        "status": "pass",
        "generated_at": iso_now(),
        "data_root": str(args.data_root),
        "fresh_only_minutes": args.fresh_only_minutes,
        "cutoff_ms": cutoff_ms,
        "cutoff_iso": ms_to_iso(cutoff_ms),
        "counters": {},
        "failures": [],
        "warnings": [],
        "sample_ids": {},
        "paths": {},
        "exit_code": 0,
    }

    data_root = args.data_root
    if not data_root.exists():
        add_failure(result, "data_root_missing", str(data_root))
        result["exit_code"] = 1
    else:
        conn = audit_screen_memory(data_root, result, args.sample, cutoff_ms)
        if conn is not None:
            conn.close()
        audit_world_and_vectors(data_root, result, cutoff_ms)

    if result["exit_code"] != 1 and result["failures"]:
        result["exit_code"] = 2
    result["status"] = "pass" if result["exit_code"] == 0 else ("blocked" if result["exit_code"] == 1 else "violation")

    text = json.dumps(result, ensure_ascii=False, indent=2)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text + "\n", encoding="utf-8")
    print(text)
    return result["exit_code"]


if __name__ == "__main__":
    sys.exit(main())
