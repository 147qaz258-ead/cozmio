#!/usr/bin/env python3
"""Audit canonical agent thread/run replay files.

Checks the Stage 1 RP-3 contract under:

  <data-root>/sessions/<thread_id>/session.json
  <data-root>/sessions/<thread_id>/runs/<run_id>.jsonl
"""

from __future__ import annotations

import argparse
import json
import hashlib
import sys
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any


TERMINAL_KIND = "run_end"
ERROR_KINDS = {"error"}
OK_TERMINAL_STATUSES = {"complete"}
LEGACY_MODEL_TOOL_NAMES = {
    "grep_screen",
    "read_screen",
    "grep_memory",
    "read_memory",
    "read_world",
    "write_memory",
    "supersede_memory",
    "session_search",
    "skill_search",
}


@dataclass
class Finding:
    severity: str
    code: str
    message: str
    path: str | None = None


@dataclass
class RunAudit:
    thread_id: str
    run_id: str
    path: str
    event_count: int = 0
    terminal_statuses: list[str] = field(default_factory=list)
    findings: list[Finding] = field(default_factory=list)

    @property
    def status(self) -> str:
        return "FAIL" if any(f.severity == "red" for f in self.findings) else "PASS"


def default_data_root() -> Path:
    import os

    local = os.environ.get("LOCALAPPDATA")
    if local:
        return Path(local) / "cozmio"
    return Path.home() / ".cozmio"


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--data-root", type=Path, default=default_data_root())
    parser.add_argument("--latest", action="store_true", help="audit only latest run JSONL")
    parser.add_argument("--out", type=Path, help="write JSON report")
    parser.add_argument(
        "--stale-started-minutes",
        type=float,
        default=30.0,
        help="red if started run has no terminal event after this age",
    )
    return parser.parse_args()


def load_json(path: Path) -> tuple[Any | None, str | None]:
    try:
        return json.loads(path.read_text(encoding="utf-8")), None
    except Exception as exc:  # noqa: BLE001 - audit should report any parse failure
        return None, str(exc)


def iter_run_paths(data_root: Path, latest: bool) -> list[Path]:
    sessions_dir = data_root / "sessions"
    paths = sorted(sessions_dir.glob("*/runs/*.jsonl"))
    if latest and paths:
        return [max(paths, key=lambda p: p.stat().st_mtime)]
    return paths


def read_jsonl(path: Path) -> tuple[list[dict[str, Any]], list[Finding]]:
    events: list[dict[str, Any]] = []
    findings: list[Finding] = []
    try:
        lines = path.read_text(encoding="utf-8").splitlines()
    except Exception as exc:  # noqa: BLE001
        findings.append(Finding("red", "run_read_failed", str(exc), str(path)))
        return events, findings

    for idx, line in enumerate(lines, start=1):
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except Exception as exc:  # noqa: BLE001
            findings.append(
                Finding("red", "run_jsonl_malformed", f"line {idx}: {exc}", str(path))
            )
            continue
        if not isinstance(value, dict):
            findings.append(
                Finding("red", "run_jsonl_non_object", f"line {idx} is not an object", str(path))
            )
            continue
        events.append(value)
    return events, findings


def event_kind(event: dict[str, Any]) -> str:
    return str(event.get("kind") or event.get("event") or "")


def event_status(event: dict[str, Any]) -> str:
    return str(event.get("status") or "")


def event_timestamp_ms(event: dict[str, Any]) -> int | None:
    value = event.get("timestamp_ms")
    if isinstance(value, int):
        return value
    if isinstance(value, float):
        return int(value)
    return None


def audit_payload_ref(data_root: Path, event: dict[str, Any], idx: int, path: Path) -> list[Finding]:
    payload_ref = event.get("payload_ref")
    kind = event_kind(event)
    findings: list[Finding] = []
    if kind not in {"tool_call", "tool_result", "write_result"}:
        return findings
    if not isinstance(payload_ref, dict):
        return [
            Finding(
                "red",
                "missing_durable_payload_ref",
                f"line {idx} {kind} lacks durable payload_ref object",
                str(path),
            )
        ]
    if payload_ref.get("kind") != "json_file":
        findings.append(
            Finding(
                "red",
                "payload_ref_not_json_file",
                f"line {idx} {kind} payload_ref.kind={payload_ref.get('kind')!r}",
                str(path),
            )
        )
        return findings
    rel = payload_ref.get("path")
    if not isinstance(rel, str) or not rel:
        findings.append(
            Finding("red", "payload_ref_missing_path", f"line {idx} {kind} missing path", str(path))
        )
        return findings
    ref_path = (data_root / rel).resolve()
    try:
        ref_path.relative_to(data_root.resolve())
    except ValueError:
        findings.append(
            Finding(
                "red",
                "payload_ref_outside_data_root",
                f"line {idx} {kind} path escapes data root: {rel}",
                str(path),
            )
        )
        return findings
    if not ref_path.exists():
        findings.append(
            Finding(
                "red",
                "payload_ref_missing_file",
                f"line {idx} {kind} payload file missing: {rel}",
                str(path),
            )
        )
        return findings
    data = ref_path.read_bytes()
    expected_sha = payload_ref.get("sha256")
    if isinstance(expected_sha, str) and expected_sha:
        actual_sha = hashlib.sha256(data).hexdigest()
        if actual_sha != expected_sha:
            findings.append(
                Finding(
                    "red",
                    "payload_ref_hash_mismatch",
                    f"line {idx} {kind} sha256 mismatch for {rel}",
                    str(path),
                )
            )
    expected_bytes = payload_ref.get("bytes")
    if isinstance(expected_bytes, int) and expected_bytes != len(data):
        findings.append(
            Finding(
                "red",
                "payload_ref_bytes_mismatch",
                f"line {idx} {kind} bytes={expected_bytes} actual={len(data)}",
                str(path),
            )
        )
    try:
        json.loads(data.decode("utf-8"))
    except Exception as exc:  # noqa: BLE001
        findings.append(
            Finding(
                "red",
                "payload_ref_json_malformed",
                f"line {idx} {kind} payload JSON malformed: {exc}",
                str(path),
            )
        )
    return findings


def load_payload_ref_json(data_root: Path, event: dict[str, Any]) -> dict[str, Any]:
    payload_ref = event.get("payload_ref")
    if not isinstance(payload_ref, dict):
        return {}
    if payload_ref.get("kind") != "json_file":
        return {}
    rel = payload_ref.get("path")
    if not isinstance(rel, str) or not rel:
        return {}
    ref_path = (data_root / rel).resolve()
    try:
        ref_path.relative_to(data_root.resolve())
    except ValueError:
        return {}
    payload, err = load_json(ref_path)
    if err or not isinstance(payload, dict):
        return {}
    return payload


def audit_session_file(thread_dir: Path, thread_id: str) -> list[Finding]:
    session_json = thread_dir / "session.json"
    if not session_json.exists():
        return [
            Finding(
                "red",
                "missing_session_json",
                f"missing session.json for thread {thread_id}",
                str(session_json),
            )
        ]

    payload, err = load_json(session_json)
    if err:
        return [Finding("red", "session_json_malformed", err, str(session_json))]
    if not isinstance(payload, dict):
        return [Finding("red", "session_json_non_object", "session.json is not an object", str(session_json))]

    findings: list[Finding] = []
    if payload.get("thread_id") != thread_id:
        findings.append(
            Finding(
                "red",
                "session_thread_mismatch",
                f"session.json thread_id={payload.get('thread_id')!r} dir={thread_id!r}",
                str(session_json),
            )
        )
    if "created_at" not in payload:
        findings.append(
            Finding("amber", "session_missing_created_at", "session.json lacks created_at", str(session_json))
        )
    return findings


def audit_run(path: Path, data_root: Path, stale_ms: int) -> RunAudit:
    thread_id = path.parent.parent.name
    run_id = path.stem
    audit = RunAudit(thread_id=thread_id, run_id=run_id, path=str(path))
    audit.findings.extend(audit_session_file(path.parent.parent, thread_id))

    events, findings = read_jsonl(path)
    audit.findings.extend(findings)
    audit.event_count = len(events)
    if not events:
        audit.findings.append(Finding("red", "run_empty", "run JSONL has no events", str(path)))
        return audit

    required_fields = {
        "thread_id",
        "run_id",
        "turn_id",
        "seq",
        "actor",
        "kind",
        "status",
        "payload_ref",
        "source_ref",
    }
    for idx, event in enumerate(events, start=1):
        missing = sorted(required_fields - set(event.keys()))
        if missing:
            audit.findings.append(
                Finding(
                    "red",
                    "event_missing_envelope_fields",
                    f"line {idx} missing fields: {', '.join(missing)}",
                    str(path),
                )
            )
        if event.get("thread_id") != thread_id:
            audit.findings.append(
                Finding(
                    "red",
                    "event_thread_mismatch",
                    f"line {idx} thread_id={event.get('thread_id')!r} dir={thread_id!r}",
                    str(path),
                )
            )
        if event.get("run_id") != run_id:
            audit.findings.append(
                Finding(
                    "red",
                    "event_run_mismatch",
                    f"line {idx} run_id={event.get('run_id')!r} file={run_id!r}",
                    str(path),
                )
            )
        audit.findings.extend(audit_payload_ref(data_root, event, idx, path))
        tool_name = event.get("tool_name")
        if isinstance(tool_name, str) and tool_name in LEGACY_MODEL_TOOL_NAMES:
            audit.findings.append(
                Finding(
                    "red",
                    "legacy_model_tool_used",
                    f"line {idx} uses legacy source-specific tool {tool_name}",
                    str(path),
                )
            )

    if event_kind(events[0]) != "run_start":
        audit.findings.append(
            Finding("red", "missing_run_start", "first event is not run_start", str(path))
        )

    terminal_events = [event for event in events if event_kind(event) == TERMINAL_KIND]
    audit.terminal_statuses = [event_status(event) for event in terminal_events]
    if not terminal_events:
        audit.findings.append(
            Finding("red", "missing_terminal", "run has no run_end terminal event", str(path))
        )
        start_ms = event_timestamp_ms(events[0])
        if start_ms is not None and int(time.time() * 1000) - start_ms > stale_ms:
            audit.findings.append(
                Finding(
                    "red",
                    "stale_started",
                    "run_start is stale and no terminal event exists",
                    str(path),
                )
            )
        return audit

    distinct_terminal_statuses = sorted({status for status in audit.terminal_statuses if status})
    if len(distinct_terminal_statuses) > 1:
        audit.findings.append(
            Finding(
                "red",
                "terminal_conflict",
                f"multiple run_end statuses: {distinct_terminal_statuses}",
                str(path),
            )
        )

    final_outputs = [event for event in events if event_kind(event) == "final_output"]
    context_refs = [event for event in events if event_kind(event) == "context_ref"]
    tool_calls = [event for event in events if event_kind(event) == "tool_call"]
    tool_results = [event for event in events if event_kind(event) == "tool_result"]
    write_results = [event for event in events if event_kind(event) == "write_result"]
    errors = [event for event in events if event_kind(event) in ERROR_KINDS]
    last_terminal_status = event_status(terminal_events[-1])
    if last_terminal_status in OK_TERMINAL_STATUSES:
        if not context_refs:
            audit.findings.append(
                Finding("red", "missing_context_ref", "complete run has no context_ref event", str(path))
            )
        if not final_outputs:
            audit.findings.append(
                Finding("red", "missing_final_output", "complete run has no final_output event", str(path))
            )
        if not tool_calls or not tool_results:
            audit.findings.append(
                Finding(
                    "red",
                    "missing_tool_replay_events",
                    "complete Recall run must include at least one tool_call and one tool_result",
                    str(path),
                )
            )
        else:
            called_steps = {(event.get("step"), event.get("tool_name")) for event in tool_calls}
            result_steps = {(event.get("step"), event.get("tool_name")) for event in tool_results}
            missing_results = sorted(called_steps - result_steps)
            if missing_results:
                audit.findings.append(
                    Finding(
                        "red",
                        "tool_call_without_result",
                        f"tool calls without matching result: {missing_results}",
                        str(path),
                    )
                )

    for idx, event in enumerate(write_results, start=1):
        payload = load_payload_ref_json(data_root, event)
        payload_write_result = payload.get("write_result")
        if not isinstance(payload_write_result, dict):
            payload_write_result = payload
        merged = {**payload_write_result, **event}
        missing = [
            key
            for key in ["mode", "path", "old_hash", "new_hash", "audit_path"]
            if key not in merged or merged.get(key) is None
        ]
        if missing:
            audit.findings.append(
                Finding(
                    "red",
                    "write_result_missing_audit_fields",
                    f"write_result #{idx} missing fields: {', '.join(missing)}",
                    str(path),
                )
            )
        audit_path = merged.get("audit_path")
        if isinstance(audit_path, str) and audit_path:
            candidate_paths = [Path(audit_path)]
            if not Path(audit_path).is_absolute():
                candidate_paths.insert(0, data_root / audit_path)
            if not any(candidate.exists() for candidate in candidate_paths):
                audit.findings.append(
                    Finding(
                        "red",
                        "write_audit_missing_file",
                        f"write audit file does not exist: {audit_path}",
                        str(path),
                    )
                )
        elif audit_path:
            audit.findings.append(
                Finding(
                    "red",
                    "write_audit_missing_file",
                    f"write audit file does not exist: {audit_path}",
                    str(path),
                )
            )
    if final_outputs and last_terminal_status not in OK_TERMINAL_STATUSES:
        audit.findings.append(
            Finding(
                "red",
                "terminal_conflict",
                f"final_output exists but run_end status is {last_terminal_status!r}",
                str(path),
            )
        )
    if errors and last_terminal_status in OK_TERMINAL_STATUSES:
        audit.findings.append(
            Finding(
                "red",
                "terminal_conflict",
                "error event exists but run_end status is complete",
                str(path),
            )
        )

    return audit


def report_dict(
    data_root: Path, runs: list[RunAudit], top_findings: list[Finding]
) -> dict[str, Any]:
    findings = [*top_findings, *[finding for run in runs for finding in run.findings]]
    red_count = sum(1 for finding in findings if finding.severity == "red")
    amber_count = sum(1 for finding in findings if finding.severity == "amber")
    return {
        "audit": "agent_run_replay",
        "data_root": str(data_root),
        "status": "FAIL" if red_count else "PASS",
        "run_count": len(runs),
        "red_count": red_count,
        "amber_count": amber_count,
        "findings": [finding.__dict__ for finding in top_findings],
        "runs": [
            {
                "thread_id": run.thread_id,
                "run_id": run.run_id,
                "path": run.path,
                "status": run.status,
                "event_count": run.event_count,
                "terminal_statuses": run.terminal_statuses,
                "findings": [finding.__dict__ for finding in run.findings],
            }
            for run in runs
        ],
    }


def main() -> int:
    args = parse_args()
    run_paths = iter_run_paths(args.data_root, args.latest)
    top_findings: list[Finding] = []
    if not run_paths:
        top_findings.append(
            Finding(
                "red",
                "no_runs_found",
                "no canonical run JSONL files found under sessions/*/runs",
                str(args.data_root / "sessions"),
            )
        )
    runs = [
        audit_run(path, args.data_root, int(args.stale_started_minutes * 60 * 1000))
        for path in run_paths
    ]
    report = report_dict(args.data_root, runs, top_findings)

    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, indent=2, ensure_ascii=False), encoding="utf-8")

    print(
        f"status={report['status']} run_count={report['run_count']} "
        f"red={report['red_count']} amber={report['amber_count']}"
    )
    return 0 if report["status"] == "PASS" else 1


if __name__ == "__main__":
    sys.exit(main())
