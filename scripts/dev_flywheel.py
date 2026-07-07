#!/usr/bin/env python3
"""Collect and review Cozmio development flywheel evidence.

This script creates reviewable artifacts only. It never edits AGENTS.md,
CLAUDE.md, skills, eval cases, or handoff files.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
from dataclasses import dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


SOURCE_VERSION = 1
DRAFT_VERSION = 1
DEFAULT_OUT_ROOT = "dev_flywheel"
MAX_SNIPPET_CHARS = 12_000
MAX_DIFF_CHARS = 24_000


STATE_FILES = [
    "verification/last_result.json",
    "claude-progress.txt",
    "feature_list.json",
    "AGENTS.md",
    "CLAUDE.md",
    "docs/superpowers/evals/experience_completion_contract.md",
    "scripts/audit_experience_completion_claim.py",
]

EXPERIENCE_COMPLETION_CLAIM_ROOT = "verification/experience_completion"


@dataclass
class CommandResult:
    command: list[str]
    returncode: int
    stdout: str
    stderr: str

    def to_json(self) -> dict[str, Any]:
        return {
            "command": self.command,
            "returncode": self.returncode,
            "stdout": self.stdout,
            "stderr": self.stderr,
        }


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat(timespec="seconds").replace("+00:00", "Z")


def sha256_text(text: str) -> str:
    return "sha256:" + hashlib.sha256(text.encode("utf-8", errors="replace")).hexdigest()


def sha256_bytes(data: bytes) -> str:
    return "sha256:" + hashlib.sha256(data).hexdigest()


def repo_path(repo: Path, value: str | Path) -> Path:
    return (repo / value).resolve()


def rel_path(repo: Path, path: Path) -> str:
    try:
        return path.resolve().relative_to(repo.resolve()).as_posix()
    except ValueError:
        return path.resolve().as_posix()


def bounded_text(text: str, max_chars: int) -> tuple[str, bool]:
    if len(text) <= max_chars:
        return text, False
    half = max_chars // 2
    return (
        text[:half]
        + "\n\n[dev_flywheel omitted middle content]\n\n"
        + text[-half:],
        True,
    )


def read_file_record(repo: Path, relative: str, max_chars: int = MAX_SNIPPET_CHARS) -> dict[str, Any]:
    path = repo_path(repo, relative)
    record: dict[str, Any] = {
        "path": relative,
        "exists": path.exists(),
    }
    if not path.exists() or not path.is_file():
        return record

    data = path.read_bytes()
    text = data.decode("utf-8", errors="replace")
    snippet, truncated = bounded_text(text, max_chars)
    stat = path.stat()
    record.update(
        {
            "bytes": len(data),
            "mtime_utc": datetime.fromtimestamp(stat.st_mtime, timezone.utc)
            .isoformat(timespec="seconds")
            .replace("+00:00", "Z"),
            "hash": sha256_bytes(data),
            "snippet": snippet,
            "truncated": truncated,
        }
    )
    return record


def run_command(repo: Path, command: list[str], timeout: int = 30, max_chars: int = MAX_SNIPPET_CHARS) -> CommandResult:
    try:
        completed = subprocess.run(
            command,
            cwd=repo,
            text=True,
            encoding="utf-8",
            errors="replace",
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=timeout,
            shell=False,
        )
        stdout, _ = bounded_text(completed.stdout, max_chars)
        stderr, _ = bounded_text(completed.stderr, max_chars)
        return CommandResult(command, completed.returncode, stdout, stderr)
    except Exception as exc:  # noqa: BLE001 - command failure is source evidence.
        return CommandResult(command, 127, "", f"{type(exc).__name__}: {exc}")


def ensure_dirs(out_root: Path) -> None:
    (out_root / "sources").mkdir(parents=True, exist_ok=True)
    (out_root / "drafts").mkdir(parents=True, exist_ok=True)


def write_json(path: Path, value: dict[str, Any]) -> None:
    path.write_text(json.dumps(value, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def append_audit(out_root: Path, event: dict[str, Any]) -> None:
    audit_path = out_root / "audit.jsonl"
    with audit_path.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps(event, ensure_ascii=False, sort_keys=True) + "\n")


def update_index(out_root: Path) -> None:
    ensure_dirs(out_root)
    sources = sorted(p.name for p in (out_root / "sources").glob("*.json"))
    drafts = sorted(p.name for p in (out_root / "drafts").glob("*.json"))
    write_json(
        out_root / "index.json",
        {
            "updated_at": utc_now(),
            "sources": sources,
            "drafts": drafts,
        },
    )


def parse_status_lines(status: str) -> list[dict[str, str]]:
    entries = []
    for line in status.splitlines():
        if not line.strip():
            continue
        entries.append(
            {
                "code": line[:2].strip(),
                "path": line[3:].strip() if len(line) > 3 else line.strip(),
                "raw": line,
            }
        )
    return entries


def recent_docs(repo: Path, limit: int) -> list[dict[str, Any]]:
    roots = [repo / "docs" / "superpowers" / "specs", repo / "docs" / "superpowers" / "plans"]
    files: list[Path] = []
    for root in roots:
        if root.exists():
            files.extend(root.glob("*.md"))
    files.sort(key=lambda p: p.stat().st_mtime, reverse=True)
    out = []
    for path in files[:limit]:
        stat = path.stat()
        out.append(
            {
                "path": rel_path(repo, path),
                "bytes": stat.st_size,
                "mtime_utc": datetime.fromtimestamp(stat.st_mtime, timezone.utc)
                .isoformat(timespec="seconds")
                .replace("+00:00", "Z"),
                "hash": sha256_bytes(path.read_bytes()),
            }
        )
    return out


def collect_experience_completion_gate(repo: Path) -> dict[str, Any]:
    contract = read_file_record(repo, "docs/superpowers/evals/experience_completion_contract.md")
    audit_script = read_file_record(repo, "scripts/audit_experience_completion_claim.py")
    claim_root = repo_path(repo, EXPERIENCE_COMPLETION_CLAIM_ROOT)
    claim_paths = sorted(claim_root.glob("*.json")) if claim_root.exists() else []
    claims = []

    for claim_path in claim_paths:
        relative = rel_path(repo, claim_path)
        expected_pass = not claim_path.name.startswith("bad_")
        result = run_command(
            repo,
            [sys.executable, "scripts/audit_experience_completion_claim.py", "--claim", relative],
            timeout=15,
            max_chars=4_000,
        )
        passed = result.returncode == 0
        expectation_met = passed if expected_pass else not passed
        claims.append(
            {
                "path": relative,
                "hash": sha256_bytes(claim_path.read_bytes()),
                "expected": "pass" if expected_pass else "fail",
                "actual": "pass" if passed else "fail",
                "expectation_met": expectation_met,
                "audit": result.to_json(),
            }
        )

    gate_ready = bool(contract.get("exists")) and bool(audit_script.get("exists"))
    expectations_ok = all(claim.get("expectation_met") for claim in claims)
    status = "pass" if gate_ready and expectations_ok else "needs_review"
    if not gate_ready:
        status = "missing"

    return {
        "status": status,
        "contract": contract,
        "audit_script": audit_script,
        "claim_root": EXPERIENCE_COMPLETION_CLAIM_ROOT,
        "claims": claims,
    }


def collect(args: argparse.Namespace) -> Path:
    repo = Path(args.repo).resolve()
    out_root = repo_path(repo, args.out_root)
    ensure_dirs(out_root)

    created_at = utc_now()
    run_seed = f"{created_at}\n{repo}\n{os.getpid()}"
    run_id = hashlib.sha256(run_seed.encode("utf-8")).hexdigest()[:12]

    branch = run_command(repo, ["git", "branch", "--show-current"])
    head = run_command(repo, ["git", "rev-parse", "HEAD"])
    status = run_command(repo, ["git", "status", "--short"], max_chars=40_000)
    log = run_command(repo, ["git", "log", "--oneline", "-5"])
    diff_stat = run_command(repo, ["git", "diff", "--stat"], max_chars=MAX_DIFF_CHARS)
    if args.include_raw_diff:
        diff = run_command(repo, ["git", "diff", "--"], max_chars=args.max_diff_chars)
    else:
        diff = CommandResult(
            ["git", "diff", "--"],
            0,
            "raw diff skipped; rerun with --include-raw-diff to capture a bounded raw diff",
            "",
        )

    state_records = [read_file_record(repo, name) for name in STATE_FILES]
    extra_sources = [read_file_record(repo, source) for source in args.source_file]

    status_entries = parse_status_lines(status.stdout)
    packet: dict[str, Any] = {
        "packet_version": SOURCE_VERSION,
        "packet_kind": "dev_flywheel_source",
        "run_id": run_id,
        "created_at": created_at,
        "repo_root": str(repo),
        "git": {
            "branch": branch.to_json(),
            "head": head.to_json(),
            "status": status.to_json(),
            "log": log.to_json(),
            "diff_stat": diff_stat.to_json(),
            "diff": diff.to_json(),
            "status_entries": status_entries,
        },
        "state_files": state_records,
        "recent_docs": recent_docs(repo, args.recent_docs_limit),
        "experience_completion_gate": collect_experience_completion_gate(repo),
        "extra_sources": extra_sources,
        "source_hash": "",
    }
    packet["source_hash"] = sha256_text(json.dumps(packet, sort_keys=True, ensure_ascii=False))

    source_path = out_root / "sources" / f"source_{created_at.replace(':', '').replace('-', '')}_{run_id}.json"
    write_json(source_path, packet)
    md_path = source_path.with_suffix(".md")
    md_path.write_text(render_source_markdown(packet), encoding="utf-8")
    append_audit(
        out_root,
        {
            "event": "source_collected",
            "created_at": utc_now(),
            "run_id": run_id,
            "path": rel_path(repo, source_path),
            "hash": packet["source_hash"],
        },
    )
    update_index(out_root)
    print(f"source={source_path}")
    return source_path


def render_source_markdown(packet: dict[str, Any]) -> str:
    status_entries = packet["git"].get("status_entries", [])
    state_lines = []
    for item in packet.get("state_files", []):
        marker = "present" if item.get("exists") else "missing"
        state_lines.append(f"- {item['path']}: {marker}")
    changed = "\n".join(f"- {item['raw']}" for item in status_entries[:80])
    if len(status_entries) > 80:
        changed += f"\n- ... {len(status_entries) - 80} more"
    gate = packet.get("experience_completion_gate", {})
    claims = gate.get("claims", [])
    claim_lines = []
    for claim in claims:
        mark = "ok" if claim.get("expectation_met") else "needs_review"
        claim_lines.append(
            f"- {claim.get('path')}: expected={claim.get('expected')} "
            f"actual={claim.get('actual')} {mark}"
        )
    return (
        f"# Dev Flywheel Source {packet['run_id']}\n\n"
        f"- Created: {packet['created_at']}\n"
        f"- Hash: `{packet['source_hash']}`\n"
        f"- Branch: `{packet['git']['branch']['stdout'].strip()}`\n"
        f"- Head: `{packet['git']['head']['stdout'].strip()}`\n\n"
        "## State Files\n\n"
        + "\n".join(state_lines)
        + "\n\n## Changed Files\n\n"
        + (changed if changed else "- none")
        + "\n\n## Experience Completion Gate\n\n"
        + f"- Status: {gate.get('status', 'unknown')}\n"
        + (("\n".join(claim_lines)) if claim_lines else "- no claim files found")
        + "\n"
    )


def load_json(path: Path) -> dict[str, Any]:
    with path.open("r", encoding="utf-8") as handle:
        value = json.load(handle)
    if not isinstance(value, dict):
        raise ValueError(f"JSON root must be an object: {path}")
    return value


def state_record(packet: dict[str, Any], suffix: str) -> dict[str, Any] | None:
    for item in packet.get("state_files", []):
        if item.get("path") == suffix:
            return item
    return None


def state_text(packet: dict[str, Any], suffix: str) -> str:
    item = state_record(packet, suffix)
    if not item or not item.get("exists"):
        return ""
    return str(item.get("snippet", ""))


def has_claude_bridge(packet: dict[str, Any]) -> bool:
    return "@AGENTS.md" in state_text(packet, "CLAUDE.md")


def make_candidate(
    kind: str,
    title: str,
    reason: str,
    evidence_refs: list[str],
    review_action: str,
    destination: str,
) -> dict[str, Any]:
    return {
        "kind": kind,
        "title": title,
        "reason": reason,
        "evidence_refs": evidence_refs,
        "review_action": review_action,
        "destination": destination,
    }


def build_candidates(packet: dict[str, Any]) -> list[dict[str, Any]]:
    candidates: list[dict[str, Any]] = []
    status_entries = packet.get("git", {}).get("status_entries", [])
    status_paths = [entry.get("path", "") for entry in status_entries]
    last_result = state_text(packet, "verification/last_result.json")
    progress = state_text(packet, "claude-progress.txt")
    completion_gate = packet.get("experience_completion_gate", {})

    if not has_claude_bridge(packet):
        candidates.append(
            make_candidate(
                "claude_bridge",
                "Bridge Claude Code guidance to AGENTS.md",
                "CLAUDE.md does not contain @AGENTS.md, so Claude Code can drift from the repository guidance used by Codex.",
                ["CLAUDE.md"],
                "accept_for_claude_patch",
                "CLAUDE.md",
            )
        )

    if len(status_entries) >= 25:
        candidates.append(
            make_candidate(
                "handoff_patch",
                "Record dirty-worktree boundaries for the next agent",
                f"Git status has {len(status_entries)} entries, so the next agent needs explicit ownership and caveats.",
                ["git.status"],
                "accept_for_handoff",
                "claude-progress.txt",
            )
        )

    if "runtime_pending" in last_result or "pending_live_restart" in last_result:
        candidates.append(
            make_candidate(
                "verification_case",
                "Separate static pass from fresh runtime proof",
                "The latest verification record contains pending runtime proof, which is a recurring false-green risk in this repo.",
                ["verification/last_result.json"],
                "accept_for_eval",
                "verification or docs/superpowers/evals",
            )
        )

    if "fixture" in last_result.lower() or any("fixture" in path.lower() for path in status_paths):
        candidates.append(
            make_candidate(
                "verification_case",
                "Guard against treating fixture proof as product proof",
                "Current evidence mentions fixtures; Cozmio rules require runtime or read-back proof before product completion claims.",
                ["verification/last_result.json", "git.status"],
                "accept_for_eval",
                "verification or docs/superpowers/evals",
            )
        )

    if completion_gate.get("status") != "pass":
        candidates.append(
            make_candidate(
                "experience_completion_gate",
                "Repair the agent-facing experience completion gate",
                "The experience completion contract, audit script, or sample claim expectations are missing or failing.",
                ["experience_completion_gate"],
                "accept_for_eval",
                "docs/superpowers/evals or verification/experience_completion",
            )
        )

    if needs_experience_completion_claim(last_result, status_paths):
        candidates.append(
            make_candidate(
                "experience_completion_claim",
                "Require an experience completion claim before agent-facing completion",
                "Current evidence touches agent-facing capability work; completion claims need live_input_ref, agent_trace_ref, user_visible_output_ref, fresh_runtime_artifact, negative_case_report, and not_fixture_only=true.",
                [
                    "docs/superpowers/evals/experience_completion_contract.md",
                    "scripts/audit_experience_completion_claim.py",
                ],
                "defer_until_runtime_proof",
                "verification/experience_completion/<capability>_claim.json",
            )
        )

    if any("skill_review" in path for path in status_paths) or "skill" in progress.lower():
        candidates.append(
            make_candidate(
                "skill_patch",
                "Review whether repeated workflow evidence belongs in a project skill",
                "The source packet references skill review work or skill-related handoff text.",
                ["git.status", "claude-progress.txt"],
                "accept_for_skill",
                ".agents/skills",
            )
        )

    if not candidates:
        candidates.append(
            make_candidate(
                "manual_review",
                "No automatic candidate detected",
                "The packet still gives the next agent a bounded evidence bundle for manual review.",
                ["source_packet"],
                "reject_or_defer",
                "none",
            )
        )

    return candidates


def needs_experience_completion_claim(last_result: str, status_paths: list[str]) -> bool:
    text = last_result.lower()
    agent_markers = [
        "agent-facing",
        "recall",
        "curator",
        "memory",
        "retrieval_fusion",
        "tool call",
        "agent_trace",
        "assistant",
    ]
    path_markers = [
        "recall_agent",
        "memory_curator",
        "agent_query_api",
        "verification/recall",
        "experience_completion",
    ]
    completion_words = ["complete", "completion", "pass", "done", "finished"]
    has_agent_marker = any(marker in text for marker in agent_markers) or any(
        any(marker in path.replace("\\", "/") for marker in path_markers)
        for path in status_paths
    )
    has_completion_claim = any(word in text for word in completion_words)
    return has_agent_marker and has_completion_claim


def review(args: argparse.Namespace) -> Path:
    repo = Path(args.repo).resolve()
    out_root = repo_path(repo, args.out_root)
    ensure_dirs(out_root)
    source_path = Path(args.source).resolve()
    packet = load_json(source_path)
    require_source_packet(packet, source_path)

    created_at = utc_now()
    draft_seed = f"{created_at}\n{packet['source_hash']}"
    draft_id = hashlib.sha256(draft_seed.encode("utf-8")).hexdigest()[:12]
    draft = {
        "draft_version": DRAFT_VERSION,
        "draft_kind": "dev_flywheel_review",
        "draft_id": draft_id,
        "created_at": created_at,
        "source_path": rel_path(repo, source_path),
        "source_hash": packet["source_hash"],
        "status": "draft",
        "candidates": build_candidates(packet),
        "review_actions": [
            "accept_for_skill",
            "accept_for_eval",
            "accept_for_agents_patch",
            "accept_for_claude_patch",
            "accept_for_handoff",
            "reject",
            "defer_until_runtime_proof",
        ],
        "non_goals": [
            "no automatic durable guidance edit",
            "no automatic skill installation",
            "no product memory write",
            "no runtime wiring claim",
        ],
        "checks": [
            "source refs and hashes are attached",
            "candidate has a destination surface",
            "candidate has a review action",
            "accepted changes get focused verification",
            "agent-facing completion claims run scripts/audit_experience_completion_claim.py",
        ],
        "experience_completion_gate": packet.get("experience_completion_gate", {}),
    }
    draft["draft_hash"] = sha256_text(json.dumps(draft, sort_keys=True, ensure_ascii=False))
    draft_path = out_root / "drafts" / f"draft_{created_at.replace(':', '').replace('-', '')}_{draft_id}.json"
    write_json(draft_path, draft)
    draft_path.with_suffix(".md").write_text(render_draft_markdown(draft), encoding="utf-8")
    append_audit(
        out_root,
        {
            "event": "draft_created",
            "created_at": utc_now(),
            "draft_id": draft_id,
            "path": rel_path(repo, draft_path),
            "hash": draft["draft_hash"],
            "source_hash": packet["source_hash"],
        },
    )
    update_index(out_root)
    print(f"draft={draft_path}")
    return draft_path


def render_draft_markdown(draft: dict[str, Any]) -> str:
    lines = [
        f"# Dev Flywheel Draft {draft['draft_id']}",
        "",
        f"- Created: {draft['created_at']}",
        f"- Status: {draft['status']}",
        f"- Source: `{draft['source_path']}`",
        f"- Source hash: `{draft['source_hash']}`",
        f"- Draft hash: `{draft['draft_hash']}`",
        "",
        "## Candidates",
        "",
    ]
    for idx, candidate in enumerate(draft.get("candidates", []), start=1):
        lines.extend(
            [
                f"### {idx}. {candidate['title']}",
                "",
                f"- Kind: `{candidate['kind']}`",
                f"- Review action: `{candidate['review_action']}`",
                f"- Destination: `{candidate['destination']}`",
                f"- Reason: {candidate['reason']}",
                "- Evidence refs:",
            ]
        )
        lines.extend(f"  - `{ref}`" for ref in candidate.get("evidence_refs", []))
        lines.append("")
    lines.extend(
        [
            "## Review Actions",
            "",
            *[f"- `{action}`" for action in draft.get("review_actions", [])],
            "",
            "## Non-Goals",
            "",
            *[f"- {item}" for item in draft.get("non_goals", [])],
            "",
            "## Checks",
            "",
            *[f"- {item}" for item in draft.get("checks", [])],
            "",
        ]
    )
    return "\n".join(lines)


def bootstrap(args: argparse.Namespace) -> None:
    source_path = collect(args)
    review_args = argparse.Namespace(repo=args.repo, out_root=args.out_root, source=str(source_path))
    review(review_args)


def require_source_packet(packet: dict[str, Any], path: Path) -> None:
    required = ["packet_version", "packet_kind", "run_id", "created_at", "git", "source_hash"]
    missing = [name for name in required if name not in packet]
    if missing:
        raise ValueError(f"{path}: missing source fields: {', '.join(missing)}")
    if packet["packet_kind"] != "dev_flywheel_source":
        raise ValueError(f"{path}: packet_kind must be dev_flywheel_source")


def require_draft(draft: dict[str, Any], path: Path) -> None:
    required = [
        "draft_version",
        "draft_kind",
        "draft_id",
        "created_at",
        "source_path",
        "source_hash",
        "status",
        "candidates",
        "review_actions",
        "non_goals",
        "checks",
    ]
    missing = [name for name in required if name not in draft]
    if missing:
        raise ValueError(f"{path}: missing draft fields: {', '.join(missing)}")
    if draft["draft_kind"] != "dev_flywheel_review":
        raise ValueError(f"{path}: draft_kind must be dev_flywheel_review")
    if not isinstance(draft["candidates"], list):
        raise ValueError(f"{path}: candidates must be a list")
    for idx, candidate in enumerate(draft["candidates"]):
        if not isinstance(candidate, dict):
            raise ValueError(f"{path}: candidate {idx} must be an object")
        for field in ["kind", "title", "reason", "evidence_refs", "review_action", "destination"]:
            if field not in candidate:
                raise ValueError(f"{path}: candidate {idx} missing {field}")


def validate(args: argparse.Namespace) -> None:
    repo = Path(args.repo).resolve()
    out_root = repo_path(repo, args.out_root)
    source_paths = sorted((out_root / "sources").glob("*.json"))
    draft_paths = sorted((out_root / "drafts").glob("*.json"))
    if not source_paths:
        raise ValueError(f"no source JSON files found under {out_root / 'sources'}")
    if not draft_paths:
        raise ValueError(f"no draft JSON files found under {out_root / 'drafts'}")
    for path in source_paths:
        require_source_packet(load_json(path), path)
    for path in draft_paths:
        require_draft(load_json(path), path)
    print(f"validated sources={len(source_paths)} drafts={len(draft_paths)}")


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Cozmio developer flywheel workbench")
    sub = parser.add_subparsers(dest="command", required=True)

    def add_common(command: argparse.ArgumentParser) -> None:
        command.add_argument("--repo", default=".", help="repository root")
        command.add_argument("--out-root", default=DEFAULT_OUT_ROOT, help="artifact root")

    collect_parser = sub.add_parser("collect", help="collect a source packet")
    add_common(collect_parser)
    collect_parser.add_argument("--source-file", action="append", default=[], help="extra repository-relative source file")
    collect_parser.add_argument("--recent-docs-limit", type=int, default=12)
    collect_parser.add_argument("--max-diff-chars", type=int, default=MAX_DIFF_CHARS)
    collect_parser.add_argument("--include-raw-diff", action="store_true")
    collect_parser.set_defaults(func=collect)

    review_parser = sub.add_parser("review", help="create a review draft from a source packet")
    add_common(review_parser)
    review_parser.add_argument("--source", required=True, help="source packet JSON")
    review_parser.set_defaults(func=review)

    bootstrap_parser = sub.add_parser("bootstrap", help="collect and review")
    add_common(bootstrap_parser)
    bootstrap_parser.add_argument("--source-file", action="append", default=[], help="extra repository-relative source file")
    bootstrap_parser.add_argument("--recent-docs-limit", type=int, default=12)
    bootstrap_parser.add_argument("--max-diff-chars", type=int, default=MAX_DIFF_CHARS)
    bootstrap_parser.add_argument("--include-raw-diff", action="store_true")
    bootstrap_parser.set_defaults(func=bootstrap)

    validate_parser = sub.add_parser("validate", help="validate generated artifacts")
    add_common(validate_parser)
    validate_parser.set_defaults(func=validate)
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        args.func(args)
        return 0
    except Exception as exc:  # noqa: BLE001 - CLI reports actionable errors.
        print(f"error: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
