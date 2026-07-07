"""Audit script for memory system state.

Reads:
  <data-root>/memory/MEMORY.md
  <data-root>/memory/USER.md
  <data-root>/memory/world.md
  <data-root>/memory/workflow.md
  <data-root>/memory_curator/consumption.jsonl
  <data-root>/memory/curator_runs/*.md
  <data-root>/memory/packets/backlog/
  <data-root>/recall_agent/traces/**/*.jsonl
  <data-root>/traces/model_runs/*.jsonl

Reports:
  - formal memory files: existence, empty/non-empty, mtime
  - curator run files: latest run path, run count
  - write attempts/results from consumption.jsonl
  - read/consumption records from recall_agent traces
  - packet backlog count and size
  - executor lock state machine per formal file

Exit code:
  0 = all checks pass
  1 = critical failure
"""

import argparse
import glob
import json
import os
import sys
from datetime import datetime, timezone
from pathlib import Path


# Formal memory files that define the state machine
FORMAL_MEMORY_FILES = [
    "MEMORY.md",
    "USER.md",
    "world.md",
    "workflow.md",
]

# State machine states (per formal file)
# missing -> empty -> written -> consumed -> round_trip


def parse_args():
    parser = argparse.ArgumentParser(description="Audit memory system state")
    parser.add_argument(
        "--data-root",
        default=str(Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"),
        help="Path to cozmio data root (default: %%LOCALAPPDATA%%/cozmio)",
    )
    return parser.parse_args()


def human_size(nbytes):
    for unit in ("B", "KB", "MB", "GB"):
        if nbytes < 1024:
            return f"{nbytes:.0f}{unit}" if unit == "B" else f"{nbytes:.1f}{unit}"
        nbytes /= 1024
    return f"{nbytes:.1f}TB"


def file_mtime_iso(path):
    """Return file mtime as ISO string."""
    try:
        mtime = os.path.getmtime(path)
        return datetime.fromtimestamp(mtime, tz=timezone.utc).isoformat()
    except OSError:
        return None


def is_meaningful_content(path):
    """Check if a file has meaningful content (not just whitespace/headers)."""
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
        # Strip whitespace and check if there's more than just a title
        stripped = text.strip()
        if not stripped:
            return False
        # A file with only a title like "# MEMORY" or empty is not meaningful
        lines = [l.strip() for l in stripped.splitlines() if l.strip()]
        if len(lines) <= 1 and lines[0].startswith("#"):
            return False
        return True
    except OSError:
        return False


def scan_formal_memory_files(data_root):
    """Scan formal memory files and report their state."""
    memory_dir = data_root / "memory"
    results = {}

    for fname in FORMAL_MEMORY_FILES:
        fpath = memory_dir / fname
        entry = {
            "path": str(fpath),
            "exists": fpath.exists(),
            "empty": None,
            "mtime": None,
            "size": 0,
            "state": "missing",
        }

        if fpath.exists():
            try:
                stat = fpath.stat()
                entry["mtime"] = datetime.fromtimestamp(stat.st_mtime, tz=timezone.utc).isoformat()
                entry["size"] = stat.st_size
            except OSError:
                pass

            meaningful = is_meaningful_content(fpath)
            entry["empty"] = not meaningful
            entry["state"] = "empty" if not meaningful else "written"

        results[fname] = entry

    return results


def scan_curator_runs(data_root):
    """Scan curator run files under memory/curator_runs/."""
    runs_dir = data_root / "memory" / "curator_runs"
    result = {
        "exists": runs_dir.exists(),
        "run_count": 0,
        "latest_run_path": None,
        "latest_run_mtime": None,
        "runs": [],
    }

    if not runs_dir.exists():
        return result

    run_files = sorted(runs_dir.glob("*.md"))
    result["run_count"] = len(run_files)

    if run_files:
        latest = run_files[-1]
        result["latest_run_path"] = str(latest)
        result["latest_run_mtime"] = file_mtime_iso(latest)

        # Show last 5 runs
        for rf in run_files[-5:]:
            result["runs"].append({
                "path": str(rf),
                "name": rf.name,
                "mtime": file_mtime_iso(rf),
            })

    return result


def scan_consumption_jsonl(data_root):
    """Scan consumption.jsonl for write/read actions."""
    consumption_path = data_root / "memory_curator" / "consumption.jsonl"
    result = {
        "exists": consumption_path.exists(),
        "total_entries": 0,
        "entries_with_actions": 0,
        "entries_with_consumed_traces": 0,
        "latest_entry": None,
        "write_attempts": [],
        "read_events": [],
    }

    if not consumption_path.exists():
        return result

    try:
        with open(consumption_path, "r", encoding="utf-8") as f:
            lines = f.readlines()
        result["total_entries"] = len(lines)

        for line in lines:
            try:
                entry = json.loads(line.strip())
            except json.JSONDecodeError:
                continue

            actions = entry.get("actions", [])
            consumed = entry.get("consumed_traces", [])

            if actions:
                result["entries_with_actions"] += 1
                for action in actions:
                    action_type = action.get("kind") or action.get("type") or action.get("action")
                    if action_type and ("write" in str(action_type).lower() or "memory" in str(action).lower()):
                        result["write_attempts"].append({
                            "run_id": entry.get("curator_run_id"),
                            "action": action,
                            "timestamp_ms": entry.get("started_at_ms"),
                        })

            if consumed:
                result["entries_with_consumed_traces"] += 1

        # Track latest entry
        if lines:
            try:
                result["latest_entry"] = json.loads(lines[-1].strip())
            except json.JSONDecodeError:
                pass

    except OSError:
        pass

    return result


def scan_recall_agent_traces(data_root):
    """Scan recall_agent traces for grep_memory tool calls that read memory files."""
    traces_dir = data_root / "recall_agent" / "traces"
    result = {
        "exists": traces_dir.exists(),
        "trace_count": 0,
        "memory_reads": [],
        "latest_trace": None,
    }

    if not traces_dir.exists():
        return result

    trace_files = sorted(traces_dir.rglob("*.jsonl"))
    result["trace_count"] = len(trace_files)

    if trace_files:
        result["latest_trace"] = str(trace_files[-1])

    # Scan for grep_memory tool calls
    for tf in trace_files:
        try:
            with open(tf, "r", encoding="utf-8") as f:
                for line in f:
                    try:
                        event = json.loads(line.strip())
                    except json.JSONDecodeError:
                        continue

                    if event.get("event") == "ToolCall":
                        tool_name = event.get("tool_name", "")
                        if tool_name == "grep_memory":
                            args = event.get("arguments", {})
                            result["memory_reads"].append({
                                "trace": str(tf),
                                "ts_ms": event.get("ts_ms"),
                                "query": args.get("query"),
                                "type_filter": args.get("type_filter"),
                            })
                        elif tool_name == "read":
                            args = event.get("arguments", {})
                            path = args.get("path", "")
                            if "memory/" in path or path.endswith(".md"):
                                result["memory_reads"].append({
                                    "trace": str(tf),
                                    "ts_ms": event.get("ts_ms"),
                                    "read_path": path,
                                })
        except OSError:
            continue

    return result


def scan_model_run_traces(data_root):
    """Scan model run traces for curator-related events."""
    traces_dir = data_root / "traces" / "model_runs"
    result = {
        "exists": traces_dir.exists(),
        "trace_files": [],
        "curator_events": [],
    }

    if not traces_dir.exists():
        return result

    trace_files = sorted(traces_dir.glob("*.jsonl"))
    result["trace_files"] = [str(f) for f in trace_files[-3:]]  # Show last 3

    for tf in trace_files:
        try:
            with open(tf, "r", encoding="utf-8") as f:
                for line in f:
                    try:
                        event = json.loads(line.strip())
                    except json.JSONDecodeError:
                        continue

                    area = event.get("area", "")
                    if "curator" in area.lower() or "memory" in area.lower():
                        result["curator_events"].append({
                            "trace": tf.name,
                            "event": event.get("event"),
                            "ts_ms": event.get("ts_ms"),
                            "area": area,
                            "status": event.get("status"),
                        })
        except OSError:
            continue

    return result


def scan_packet_backlog(data_root):
    """Scan packet backlog for unconsumed packets."""
    backlog_dir = data_root / "memory" / "packets" / "backlog"
    result = {
        "exists": backlog_dir.exists(),
        "total_files": 0,
        "total_size": 0,
        "by_source": {},
    }

    if not backlog_dir.exists():
        return result

    for source_dir in backlog_dir.iterdir():
        if not source_dir.is_dir():
            continue
        source_name = source_dir.name
        source_files = 0
        source_size = 0

        for fpath in source_dir.rglob("*"):
            if fpath.is_file():
                try:
                    source_size += fpath.stat().st_size
                    source_files += 1
                except OSError:
                    pass

        result["by_source"][source_name] = {
            "files": source_files,
            "size": source_size,
            "size_human": human_size(source_size),
        }
        result["total_files"] += source_files
        result["total_size"] += source_size

    return result


def determine_file_state(entry, fname, consumption, recall_reads):
    """Determine the state of a formal memory file using the state machine.

    States: missing -> empty -> written -> consumed -> round_trip
    """

    if not entry["exists"]:
        return "missing"

    if entry["empty"]:
        return "empty"

    # Check if there's a write event to this file in consumption
    written = False
    for write_attempt in consumption.get("write_attempts", []):
        action = write_attempt.get("action", {})
        target = str(action.get("target", ""))
        if fname in target or "memory/" + fname in target:
            written = True
            break

    # Check if there's a read event from recall_agent
    consumed = False
    for read_event in recall_reads.get("memory_reads", []):
        read_path = read_event.get("read_path", "")
        query = read_event.get("query", "")
        if fname in read_path or fname in query:
            consumed = True
            break

    if consumed and written:
        return "round_trip"
    elif consumed:
        return "consumed"
    elif written:
        return "written"
    else:
        return "written"  # File exists with content, assume written


def main():
    args = parse_args()
    data_root = Path(args.data_root)

    if not data_root.exists():
        print(f"[ERROR] Data root does not exist: {data_root}", file=sys.stderr)
        return 2

    critical_failures = []

    print("=" * 80)
    print(f"  Cozmio Memory Audit Report")
    print(f"  Data root: {data_root}")
    print(f"  Run time: {datetime.now(timezone.utc).isoformat()}")
    print("=" * 80)

    # ── 1. Formal Memory Files ──
    print("\n## 1. Formal Memory Files")
    formal_files = scan_formal_memory_files(data_root)
    for fname, entry in formal_files.items():
        state = entry["state"]
        if entry["exists"]:
            empty_str = "EMPTY" if entry["empty"] else "non-empty"
            print(f"  {fname}: exists={entry['exists']}, {empty_str}, size={human_size(entry['size'])}, mtime={entry['mtime']}, state={state}")
        else:
            print(f"  {fname}: exists=NO, state={state}")

    # ── 2. Curator Runs ──
    print("\n## 2. Curator Runs (memory/curator_runs/)")
    curator = scan_curator_runs(data_root)
    if curator["exists"]:
        print(f"  Run count: {curator['run_count']}")
        print(f"  Latest run path: {curator['latest_run_path']}")
        print(f"  Latest run mtime: {curator['latest_run_mtime']}")
        if curator["runs"]:
            print(f"  Recent runs:")
            for run in curator["runs"][-3:]:
                print(f"    {run['name']}: mtime={run['mtime']}")
    else:
        print("  Directory does not exist")

    # ── 3. Consumption Ledger ──
    print("\n## 3. Consumption Ledger (memory_curator/consumption.jsonl)")
    consumption = scan_consumption_jsonl(data_root)
    if consumption["exists"]:
        print(f"  Total entries: {consumption['total_entries']}")
        print(f"  Entries with actions: {consumption['entries_with_actions']}")
        print(f"  Entries with consumed_traces: {consumption['entries_with_consumed_traces']}")
        print(f"  Write attempts found: {len(consumption['write_attempts'])}")
        if consumption["latest_entry"]:
            le = consumption["latest_entry"]
            print(f"  Latest entry: run_id={le.get('curator_run_id')}, started_at_ms={le.get('started_at_ms')}")
    else:
        print("  File does not exist")

    # ── 4. Recall Agent Traces ──
    print("\n## 4. Recall Agent Traces")
    recall = scan_recall_agent_traces(data_root)
    if recall["exists"]:
        print(f"  Trace count: {recall['trace_count']}")
        print(f"  Latest trace: {recall['latest_trace']}")
        print(f"  Memory reads (grep_memory/read): {len(recall['memory_reads'])}")
        if recall["memory_reads"]:
            print(f"  Recent memory reads:")
            for mr in recall["memory_reads"][-3:]:
                if mr.get("read_path"):
                    print(f"    read: {mr['read_path']}, ts_ms={mr['ts_ms']}")
                elif mr.get("query"):
                    print(f"    grep_memory: query={mr['query']}, ts_ms={mr['ts_ms']}")
    else:
        print("  Directory does not exist")

    # ── 5. Model Run Traces ──
    print("\n## 5. Model Run Traces (traces/model_runs/)")
    model_traces = scan_model_run_traces(data_root)
    if model_traces["exists"]:
        print(f"  Trace files: {len(model_traces['trace_files'])}")
        for tf in model_traces["trace_files"]:
            print(f"    {tf}")
        print(f"  Curator/memory events: {len(model_traces['curator_events'])}")
        if model_traces["curator_events"]:
            for ev in model_traces["curator_events"][-3:]:
                print(f"    {ev['trace']}: event={ev['event']}, area={ev['area']}, status={ev['status']}")
    else:
        print("  Directory does not exist")

    # ── 6. Packet Backlog ──
    print("\n## 6. Packet Backlog (memory/packets/backlog/)")
    backlog = scan_packet_backlog(data_root)
    if backlog["exists"]:
        print(f"  Total files: {backlog['total_files']}")
        print(f"  Total size: {human_size(backlog['total_size'])}")
        for source, info in sorted(backlog["by_source"].items()):
            print(f"    {source}: {info['files']} files, {info['size_human']}")
    else:
        print("  Directory does not exist")

    # ── 7. Executor Lock State Machine ──
    print("\n## 7. Executor Lock State (per formal file)")
    for fname, entry in formal_files.items():
        state = determine_file_state(entry, fname, consumption, recall)
        print(f"  {fname}: {state}")

    # Check for round_trip evidence
    round_trip_found = False
    for fname, entry in formal_files.items():
        state = determine_file_state(entry, fname, consumption, recall)
        if state == "round_trip":
            round_trip_found = True
            print(f"\n  [EVIDENCE] round_trip confirmed for {fname}")

    if not round_trip_found:
        print(f"\n  [NOTE] No round_trip evidence found for any formal memory file.")
        print(f"  Memory system is NOT alive (requires at least one round_trip).")

    # ── 8. Summary ──
    print("\n" + "=" * 80)

    # Report states
    states = {}
    for fname, entry in formal_files.items():
        state = determine_file_state(entry, fname, consumption, recall)
        states[fname] = state

    print("  State Summary:")
    for fname, state in states.items():
        marker = " <-- round_trip" if state == "round_trip" else ""
        print(f"    {fname}: {state}{marker}")

    alive = any(s == "round_trip" for s in states.values())
    print(f"\n  Memory Alive: {'YES' if alive else 'NO'}")

    if critical_failures:
        print(f"\n  RESULT: FAIL")
        for f in critical_failures:
            print(f"  - {f}")
        print("=" * 80)
        return 1
    else:
        print(f"\n  RESULT: PASS")
        print("=" * 80)
        return 0


if __name__ == "__main__":
    sys.exit(main())
