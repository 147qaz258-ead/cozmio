"""Audit script for world projection data.

Reads:
  <data-root>/world/current.md
  <data-root>/world/days/*.md
  <data-root>/world/sessions/*.md
  <data-root>/screen_memory/screen_memory.db
  <data-root>/fact_stream/

Reports:
  - file existence
  - mtime
  - generated timestamp (from YAML frontmatter)
  - source freshness (from projector_health.json)
  - content length
  - empty section count
  - OCR-like noise samples
  - stale world vs fresh source data
  - readable time/window/source text in world files

Exit code:
  0 = all checks pass
  1 = critical failure (stale world while fresh source data exists)
"""

import argparse
import json
import os
import re
import sqlite3
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

# Default freshness threshold: 2 hours in seconds
DEFAULT_FRESHNESS_THRESHOLD_S = 7200

# YAML frontmatter pattern
FRONTMATTER_RE = re.compile(r"^---\s*\n(.*?)\n---", re.DOTALL)

# Section header pattern: ## HH:MM:SS Type [pid=N, process=...]
SECTION_RE = re.compile(r"^## \d{2}:\d{2}:\d{2} \w+", re.MULTILINE)

# OCR block pattern
OCR_BLOCK_RE = re.compile(r"```ocr\n(.*?)\n```", re.DOTALL)

# Simple YAML value extractor (avoids yaml dependency)
YAML_VALUE_RE = re.compile(r"^(\w[\w_]*):\s*(.+)$", re.MULTILINE)


def parse_args():
    parser = argparse.ArgumentParser(description="Audit world projection data")
    parser.add_argument(
        "--data-root",
        default=str(Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"),
        help="Path to cozmio data root (default: %%LOCALAPPDATA%%/cozmio)",
    )
    parser.add_argument(
        "--freshness-threshold",
        type=int,
        default=DEFAULT_FRESHNESS_THRESHOLD_S,
        help=f"Freshness threshold in seconds (default: {DEFAULT_FRESHNESS_THRESHOLD_S})",
    )
    return parser.parse_args()


def human_size(nbytes):
    for unit in ("B", "KB", "MB", "GB"):
        if nbytes < 1024:
            return f"{nbytes:.0f}{unit}" if unit == "B" else f"{nbytes:.1f}{unit}"
        nbytes /= 1024
    return f"{nbytes:.1f}TB"


def parse_frontmatter(text):
    """Extract YAML frontmatter as dict (simple key-value only)."""
    m = FRONTMATTER_RE.match(text)
    if not m:
        return {}
    result = {}
    for line in m.group(1).splitlines():
        # Skip indented lines (provenance sub-keys)
        if line.startswith("  "):
            continue
        vm = YAML_VALUE_RE.match(line.strip())
        if vm:
            result[vm.group(1)] = vm.group(2).strip()
    return result


def file_mtime_iso(path):
    """Return file mtime as ISO string."""
    try:
        mtime = os.path.getmtime(path)
        return datetime.fromtimestamp(mtime, tz=timezone.utc).isoformat()
    except OSError:
        return None


def file_age_s(path):
    """Return file age in seconds, or None if file missing."""
    try:
        return time.time() - os.path.getmtime(path)
    except OSError:
        return None


def count_empty_sections(text):
    """Count sections that have no meaningful content after the header."""
    sections = SECTION_RE.split(text)
    headers = SECTION_RE.findall(text)
    empty_count = 0
    # Skip preamble (before first header)
    for i, header in enumerate(headers):
        section_idx = i + 1
        if section_idx < len(sections):
            body = sections[section_idx].strip()
            # A section is "empty" if it has no body or only whitespace/empty ocr block
            if not body:
                empty_count += 1
            elif body.startswith("```ocr\n\n```"):
                empty_count += 1
    return empty_count


def extract_ocr_samples(text, max_samples=5):
    """Extract OCR text samples, flagging likely noise."""
    samples = []
    for m in OCR_BLOCK_RE.finditer(text):
        ocr_text = m.group(1).strip()
        if ocr_text:
            samples.append(ocr_text)
        if len(samples) >= max_samples:
            break
    return samples


def is_ocr_noise(ocr_text):
    """Heuristic: OCR text is likely noise (single chars, symbols, no real words)."""
    lines = [l.strip() for l in ocr_text.splitlines() if l.strip()]
    if not lines:
        return True
    # If most lines are 1-2 characters, likely noise
    short_lines = sum(1 for l in lines if len(l) <= 2)
    if short_lines > len(lines) * 0.6:
        return True
    # If no line contains 3+ consecutive word chars, likely noise
    word_pattern = re.compile(r"\w{3,}")
    has_words = any(word_pattern.search(l) for l in lines)
    return not has_words


def scan_world_file(path):
    """Audit a single world .md file. Returns dict of findings."""
    findings = {
        "path": str(path),
        "exists": path.exists(),
        "mtime": None,
        "size": 0,
        "generated_at": None,
        "event_count": None,
        "source_range": None,
        "trust_level": None,
        "section_count": 0,
        "empty_section_count": 0,
        "ocr_samples": [],
        "ocr_noise_count": 0,
        "readable_time_window_source": False,
    }

    if not path.exists():
        return findings

    try:
        stat = path.stat()
        findings["mtime"] = datetime.fromtimestamp(stat.st_mtime, tz=timezone.utc).isoformat()
        findings["size"] = stat.st_size
    except OSError:
        pass

    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return findings

    fm = parse_frontmatter(text)
    findings["generated_at"] = fm.get("generated_at")
    findings["event_count"] = fm.get("event_count")
    findings["source_range"] = fm.get("source_range")
    findings["trust_level"] = fm.get("trust_level")

    # Count sections
    sections = SECTION_RE.findall(text)
    findings["section_count"] = len(sections)
    findings["empty_section_count"] = count_empty_sections(text)

    # OCR samples
    ocr_samples = extract_ocr_samples(text, max_samples=5)
    findings["ocr_samples"] = ocr_samples
    findings["ocr_noise_count"] = sum(1 for s in ocr_samples if is_ocr_noise(s))

    # Check for readable time/window/source text
    # Look for HH:MM:SS + process/window patterns
    has_time = bool(re.search(r"\d{2}:\d{2}:\d{2}", text))
    has_process = bool(re.search(r"process=\w+", text))
    has_window = bool(re.search(r"window_title:\s*.+", text))
    findings["readable_time_window_source"] = has_time and has_process and has_window

    return findings


def scan_fact_stream(data_root):
    """Scan fact_stream directory for freshness info."""
    fact_dir = data_root / "fact_stream"
    result = {
        "exists": fact_dir.exists(),
        "latest_mtime": None,
        "latest_mtime_iso": None,
        "file_count": 0,
        "total_size": 0,
    }

    if not fact_dir.exists():
        return result

    latest_mtime = 0
    for dirpath, _, filenames in os.walk(fact_dir):
        for fname in filenames:
            fpath = os.path.join(dirpath, fname)
            try:
                st = os.stat(fpath)
                result["file_count"] += 1
                result["total_size"] += st.st_size
                if st.st_mtime > latest_mtime:
                    latest_mtime = st.st_mtime
            except OSError:
                pass

    if latest_mtime > 0:
        result["latest_mtime"] = latest_mtime
        result["latest_mtime_iso"] = datetime.fromtimestamp(latest_mtime, tz=timezone.utc).isoformat()

    return result


def scan_screen_memory(data_root):
    """Scan screen_memory.db for freshness info."""
    db_path = data_root / "screen_memory" / "screen_memory.db"
    result = {
        "exists": db_path.exists(),
        "mtime": None,
        "mtime_iso": None,
        "latest_frame_ts_ms": None,
        "frame_count": None,
        "size": 0,
    }

    if not db_path.exists():
        return result

    try:
        stat = db_path.stat()
        result["mtime"] = stat.st_mtime
        result["mtime_iso"] = datetime.fromtimestamp(stat.st_mtime, tz=timezone.utc).isoformat()
        result["size"] = stat.st_size
    except OSError:
        pass

    # Query latest frame
    try:
        conn = sqlite3.connect(str(db_path), timeout=5)
        conn.row_factory = sqlite3.Row
        cur = conn.execute("SELECT MAX(timestamp_ms) as max_ts, COUNT(*) as cnt FROM frames")
        row = cur.fetchone()
        if row:
            result["latest_frame_ts_ms"] = row["max_ts"]
            result["frame_count"] = row["cnt"]
        conn.close()
    except (sqlite3.Error, OSError):
        pass

    return result


def scan_projector_health(data_root):
    """Read projector_health.json."""
    health_path = data_root / "world" / "projector_health.json"
    result = {
        "exists": health_path.exists(),
        "data": None,
        "last_tick_ms": None,
        "last_successful_write_ms": None,
        "last_error": None,
        "source_fact_stream_mtime": None,
        "source_screen_memory_mtime": None,
    }

    if not health_path.exists():
        return result

    try:
        with open(health_path, "r", encoding="utf-8") as f:
            data = json.load(f)
        result["data"] = data
        result["last_tick_ms"] = data.get("last_tick_ms")
        result["last_successful_write_ms"] = data.get("last_successful_write_ms")
        result["last_error"] = data.get("last_error")
        result["source_fact_stream_mtime"] = data.get("source_fact_stream_mtime")
        result["source_screen_memory_mtime"] = data.get("source_screen_memory_mtime")
    except (json.JSONDecodeError, OSError):
        pass

    return result


def ms_to_iso(ms):
    """Convert milliseconds epoch to ISO string."""
    if ms is None:
        return None
    try:
        return datetime.fromtimestamp(ms / 1000, tz=timezone.utc).isoformat()
    except (OSError, ValueError):
        return None


def main():
    args = parse_args()
    data_root = Path(args.data_root)
    threshold_s = args.freshness_threshold

    if not data_root.exists():
        print(f"[ERROR] Data root does not exist: {data_root}", file=sys.stderr)
        return 2

    critical_failures = []

    print("=" * 80)
    print(f"  Cozmio World Audit Report")
    print(f"  Data root: {data_root}")
    print(f"  Freshness threshold: {threshold_s}s")
    print(f"  Run time: {datetime.now(timezone.utc).isoformat()}")
    print("=" * 80)

    # ── 1. current.md ──
    print("\n## 1. world/current.md")
    current_findings = scan_world_file(data_root / "world" / "current.md")
    current_path = data_root / "world" / "current.md"
    if current_findings["exists"]:
        current_age = file_age_s(current_path)
        print(f"  Exists: YES")
        print(f"  Size: {human_size(current_findings['size'])}")
        print(f"  Mtime: {current_findings['mtime']}")
        print(f"  Generated at: {current_findings['generated_at']}")
        print(f"  Event count: {current_findings['event_count']}")
        print(f"  Source range: {current_findings.get('source_range', 'N/A')}")
        print(f"  Trust level: {current_findings['trust_level']}")
        print(f"  Sections: {current_findings['section_count']}")
        print(f"  Empty sections: {current_findings['empty_section_count']}")
        print(f"  OCR samples: {len(current_findings['ocr_samples'])}")
        print(f"  OCR noise count: {current_findings['ocr_noise_count']}")
        print(f"  Readable (time/process/window): {current_findings['readable_time_window_source']}")
        if current_age is not None:
            print(f"  Age: {current_age:.0f}s ({current_age/60:.1f}min)")
    else:
        print(f"  Exists: NO")
        critical_failures.append("world/current.md does not exist")

    # ── 2. Day files ──
    print("\n## 2. world/days/*.md")
    days_dir = data_root / "world" / "days"
    if days_dir.exists():
        day_files = sorted(days_dir.glob("*.md"))
        print(f"  File count: {len(day_files)}")
        for df in day_files[-5:]:  # Show last 5
            findings = scan_world_file(df)
            age = file_age_s(df)
            age_str = f"{age/3600:.1f}h" if age is not None else "N/A"
            print(f"  {df.name}: size={human_size(findings['size'])}, "
                  f"generated={findings.get('generated_at', 'N/A')}, "
                  f"events={findings.get('event_count', 'N/A')}, "
                  f"sections={findings['section_count']}, "
                  f"empty={findings['empty_section_count']}, "
                  f"ocr_noise={findings['ocr_noise_count']}, "
                  f"age={age_str}")
        if len(day_files) > 5:
            print(f"  ... and {len(day_files) - 5} more")
    else:
        print("  Directory does not exist")

    # ── 3. Session files ──
    print("\n## 3. world/sessions/*.md")
    sessions_dir = data_root / "world" / "sessions"
    if sessions_dir.exists():
        session_md_files = sorted(sessions_dir.glob("*.md"))
        session_jsonl_files = sorted(sessions_dir.glob("*.jsonl"))
        print(f"  .md count: {len(session_md_files)}")
        print(f"  .jsonl count: {len(session_jsonl_files)}")
        for sf in session_md_files[-3:]:  # Show last 3
            findings = scan_world_file(sf)
            print(f"  {sf.name}: size={human_size(findings['size'])}, "
                  f"generated={findings.get('generated_at', 'N/A')}, "
                  f"sections={findings['section_count']}, "
                  f"readable={findings['readable_time_window_source']}")
    else:
        print("  Directory does not exist")

    # ── 4. Source freshness: screen_memory.db ──
    print("\n## 4. Source: screen_memory/screen_memory.db")
    sm = scan_screen_memory(data_root)
    if sm["exists"]:
        print(f"  Exists: YES")
        print(f"  Size: {human_size(sm['size'])}")
        print(f"  Mtime: {sm['mtime_iso']}")
        print(f"  Frame count: {sm['frame_count']}")
        print(f"  Latest frame ts_ms: {sm['latest_frame_ts_ms']}")
        if sm["latest_frame_ts_ms"]:
            print(f"  Latest frame time: {ms_to_iso(sm['latest_frame_ts_ms'])}")
    else:
        print("  Exists: NO")

    # ── 5. Source freshness: fact_stream ──
    print("\n## 5. Source: fact_stream/")
    fs = scan_fact_stream(data_root)
    if fs["exists"]:
        print(f"  Exists: YES")
        print(f"  File count: {fs['file_count']}")
        print(f"  Total size: {human_size(fs['total_size'])}")
        print(f"  Latest mtime: {fs['latest_mtime_iso']}")
        if fs["latest_mtime"]:
            age = time.time() - fs["latest_mtime"]
            print(f"  Latest age: {age:.0f}s ({age/3600:.1f}h)")
    else:
        print("  Exists: NO")

    # ── 6. Projector health ──
    print("\n## 6. Projector health")
    ph = scan_projector_health(data_root)
    if ph["exists"]:
        print(f"  Exists: YES")
        print(f"  Last tick: {ms_to_iso(ph['last_tick_ms'])}")
        print(f"  Last successful write: {ms_to_iso(ph['last_successful_write_ms'])}")
        print(f"  Last error: {ph['last_error']}")
        print(f"  Source fact_stream mtime: {ph['source_fact_stream_mtime']}")
        print(f"  Source screen_memory mtime: {ph['source_screen_memory_mtime']}")
    else:
        print("  Exists: NO")

    # ── 7. OCR cleaning policy ──
    print("\n## 7. OCR cleaning policy")
    print("  World files pass through OCR text as-is (bronze_passthrough trust_level).")
    print("  No code-level filtering or cleaning is applied to OCR content.")
    print("  Noise detection is heuristic-only for this audit (not production logic).")
    if current_findings["exists"] and current_findings["ocr_samples"]:
        print(f"\n  Sample OCR blocks from current.md ({len(current_findings['ocr_samples'])} shown):")
        for i, sample in enumerate(current_findings["ocr_samples"]):
            is_noise = is_ocr_noise(sample)
            label = "[NOISE]" if is_noise else "[OK]"
            preview = sample[:80].replace("\n", "\\n")
            print(f"    {i+1}. {label} \"{preview}\"")

    # ── 8. Vector status ──
    print("\n## 8. Vector status")
    vector_dir = os.path.join(data_root, "memory", "vector")
    vector_index_path = os.path.join(vector_dir, "index.sqlite")
    vector_status_path = os.path.join(vector_dir, "model_status.json")

    if os.path.exists(vector_status_path):
        try:
            with open(vector_status_path, "r", encoding="utf-8") as f:
                vs = json.load(f)
            print(f"  Model: {vs.get('model', 'unknown')}")
            print(f"  Available: {vs.get('available', False)}")
            print(f"  Compiled: {vs.get('compiled', False)}")
            print(f"  Dimension: {vs.get('dimension', 'unknown')}")
        except Exception as e:
            print(f"  [WARN] Could not read model_status.json: {e}")
    else:
        print("  model_status.json: NOT FOUND")

    if os.path.exists(vector_index_path):
        try:
            conn = sqlite3.connect(vector_index_path)
            cursor = conn.cursor()
            cursor.execute("SELECT name FROM sqlite_master WHERE type='table'")
            tables = [row[0] for row in cursor.fetchall()]
            print(f"  Tables: {', '.join(tables)}")
            for table in tables:
                if table.startswith("sqlite_"):
                    continue
                cursor.execute(f"SELECT COUNT(*) FROM [{table}]")
                count = cursor.fetchone()[0]
                print(f"  {table}: {count} rows")
            conn.close()
        except Exception as e:
            print(f"  [WARN] Could not read vector index: {e}")
    else:
        print("  index.sqlite: NOT FOUND")

    # ── 9. Staleness check (critical) ──
    print("\n## 9. Staleness check (critical)")

    world_fresh = current_findings["exists"]
    world_age = file_age_s(current_path) if current_findings["exists"] else None
    projector_error = ph["last_error"] if ph["exists"] else None

    # Check if fresh source data exists while world is stale
    source_fresh = False
    source_details = []

    if sm["exists"] and sm["mtime"]:
        sm_age = time.time() - sm["mtime"]
        if sm_age < threshold_s:
            source_fresh = True
            source_details.append(f"screen_memory.db age: {sm_age:.0f}s")

    if fs["exists"] and fs["latest_mtime"]:
        fs_age = time.time() - fs["latest_mtime"]
        if fs_age < threshold_s:
            source_fresh = True
            source_details.append(f"fact_stream latest age: {fs_age:.0f}s")

    if source_fresh and world_age is not None and world_age > threshold_s:
        if projector_error:
            print(f"  WARNING: Fresh source data exists but world is stale.")
            print(f"  Projector error explains gap: {projector_error}")
            print(f"  Source freshness: {'; '.join(source_details)}")
            print(f"  World current.md age: {world_age:.0f}s (threshold: {threshold_s}s)")
        else:
            msg = (
                f"CRITICAL: Fresh source data exists but world/current.md is stale "
                f"(age: {world_age:.0f}s, threshold: {threshold_s}s) "
                f"and no projector error explains the gap. "
                f"Source: {'; '.join(source_details)}"
            )
            print(f"  [FAIL] {msg}")
            critical_failures.append(msg)
    elif not current_findings["exists"]:
        print(f"  [FAIL] world/current.md does not exist")
        critical_failures.append("world/current.md does not exist")
    else:
        print(f"  [PASS] No critical staleness detected")
        if world_age is not None:
            print(f"  World age: {world_age:.0f}s (threshold: {threshold_s}s)")
        if source_details:
            print(f"  Source freshness: {'; '.join(source_details)}")

    # ── 10. Summary ──
    print("\n" + "=" * 80)
    if critical_failures:
        print("  RESULT: FAIL")
        for f in critical_failures:
            print(f"  - {f}")
        print("=" * 80)
        return 1
    else:
        print("  RESULT: PASS")
        print("=" * 80)
        return 0


if __name__ == "__main__":
    sys.exit(main())
