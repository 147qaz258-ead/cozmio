#!/usr/bin/env python3
"""Audit session run logs for completeness."""

import argparse
import json
import os
import sys
from pathlib import Path

TERMINAL_STATUSES = {
    "complete",
    "empty_completion",
    "provider_error",
    "tool_error",
    "max_steps",
    "aborted",
    "length_limit",
}

def audit_sessions(data_root: str) -> int:
    sessions_dir = Path(data_root) / "sessions"
    if not sessions_dir.exists():
        print(f"No sessions directory found at {sessions_dir}")
        return 1

    session_dirs = sorted([d for d in sessions_dir.iterdir() if d.is_dir()])
    print(f"Sessions found: {len(session_dirs)}")

    if not session_dirs:
        return 1

    latest_session = session_dirs[-1].name
    print(f"Latest session: {latest_session}")

    failures = 0
    for session_dir in session_dirs:
        failures += audit_session(session_dir)

    return 1 if failures else 0


def audit_session(session_dir: Path) -> int:
    session_id = session_dir.name
    runs_dir = session_dir / "runs"
    if not runs_dir.exists():
        print(f"\nSession: {session_id}\n  No runs directory")
        return 1

    run_files = sorted(runs_dir.glob("*.jsonl"))
    print(f"\nSession: {session_id}")
    print(f"  Runs: {len(run_files)}")

    if not run_files:
        print("  [FAIL] No run log files")
        return 1

    latest_run = run_files[-1]
    print(f"  Latest run: {latest_run.name}")

    missing_context = []
    missing_run_end = []
    runs_with_errors = []
    unreadable_runs = []
    latest_terminal_truth_missing = False
    latest_status = "unknown"

    for run_file in run_files:
        events = set()
        has_error = False
        run_status = "unknown"
        saw_run_end = False
        parse_failed = False

        try:
            with open(run_file, "r", encoding="utf-8") as f:
                for line in f:
                    line = line.strip()
                    if not line:
                        continue
                    try:
                        ev = json.loads(line)
                        events.add(ev.get("event", ""))
                        if ev.get("event") == "error":
                            has_error = True
                        if ev.get("event") == "run_end":
                            saw_run_end = True
                            run_status = ev.get("status", "unknown")
                    except json.JSONDecodeError:
                        parse_failed = True
        except Exception as e:
            print(f"  Error reading {run_file.name}: {e}")
            unreadable_runs.append(run_file.stem)
            continue

        run_id = run_file.stem
        if parse_failed:
            unreadable_runs.append(run_id)
        if "context_built" not in events:
            missing_context.append(run_id)
        if "run_end" not in events or not saw_run_end:
            missing_run_end.append(run_id)
        if has_error:
            runs_with_errors.append(run_id)

        if run_file == latest_run:
            latest_status = run_status
            latest_terminal_truth_missing = run_status not in TERMINAL_STATUSES

    print(
        f"  Missing context_built: {', '.join(missing_context) if missing_context else 'none'}"
    )
    print(
        f"  Missing run_end: {', '.join(missing_run_end) if missing_run_end else 'none'}"
    )
    print(
        f"  Unreadable runs: {', '.join(unreadable_runs) if unreadable_runs else 'none'}"
    )
    print(
        f"  Runs with errors: {', '.join(runs_with_errors) if runs_with_errors else 'none'}"
    )
    print(f"  Latest run status: {latest_status}")

    session_failures = 0
    if missing_context:
        print("  [FAIL] Missing context_built breaks replay completeness")
        session_failures += 1
    if missing_run_end:
        print("  [FAIL] Missing run_end leaves replay chain open")
        session_failures += 1
    if unreadable_runs:
        print("  [FAIL] Some run logs could not be read")
        session_failures += 1
    if latest_terminal_truth_missing:
        print("  [FAIL] Latest run does not end in a terminal status")
        session_failures += 1

    return session_failures


def main():
    parser = argparse.ArgumentParser(description="Audit session run logs")
    parser.add_argument(
        "--data-root",
        default=os.environ.get("LOCALAPPDATA", "") + "/cozmio",
        help="Data root directory",
    )
    args = parser.parse_args()

    print("=== Session Audit ===")
    print(f"Data root: {args.data_root}")
    exit_code = audit_sessions(args.data_root)
    print(f"Result: {'PASS' if exit_code == 0 else 'FAIL'}")
    print("\n=== Audit Complete ===")
    sys.exit(exit_code)


if __name__ == "__main__":
    main()
