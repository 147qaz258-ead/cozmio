#!/usr/bin/env python3
"""Audit the Claude Code style memory lifecycle file contract.

This script is mechanical: it checks index shape, formal memory entry files,
and inbox source artifacts. Semantic field scanning remains owned by the
Stage-1 Gate-0 script.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import sys
from pathlib import Path


FORMAL_MEMORY_FILES = ["USER.md", "workflow.md", "project.md", "world.md"]
INDEX_LINE_LIMIT = 150
VALID_INBOX_KINDS = {
    "user_explicit_memory_request",
    "user_correction_or_approval",
    "recall_run_completed",
    "tool_failure",
    "verification_result",
    "world_slice_available",
}


def default_data_root() -> Path:
    local = os.environ.get("LOCALAPPDATA")
    if local:
        return Path(local) / "cozmio"
    return Path.home() / ".cozmio"


def init_fixture(data_root: Path) -> None:
    memory = data_root / "memory"
    inbox = memory / "inbox"
    inbox.mkdir(parents=True, exist_ok=True)
    memory.mkdir(parents=True, exist_ok=True)
    index_lines = ["# MEMORY", ""]
    topics = {
        "USER.md": "user profile, stable preferences, and explicit rejected directions",
        "workflow.md": "confirmed collaboration patterns and repeated procedures",
        "project.md": "project background not recoverable from code or git",
        "world.md": "long-lived world notes maintained by the model",
    }
    for name in FORMAL_MEMORY_FILES:
        (memory / name).write_text("", encoding="utf-8")
        index_lines.append(f"- [{name}]({name}) - {topics[name]}")
    index_lines.append("")
    (memory / "MEMORY.md").write_text("\n".join(index_lines), encoding="utf-8")
    item = {
        "timestamp": "2026-06-09T00:00:00Z",
        "source_kind": "user_explicit_memory_request",
        "raw_text": "Remember that Cozmio is an environment layer.",
        "session_id": "fixture-session",
        "run_id": None,
        "source_display_path": None,
        "related_audit_path": None,
    }
    (inbox / "20260609T000000Z-fixture-user_explicit_memory_request.json").write_text(
        json.dumps(item, indent=2),
        encoding="utf-8",
    )


def parse_index_links(index_text: str) -> list[str]:
    links: list[str] = []
    for line in index_text.splitlines():
        if not line.startswith("- "):
            continue
        match = re.search(r"\[[^\]]+\]\(([^)]+)\)", line)
        if match:
            links.append(match.group(1))
    return links


def audit_memory_index(memory_root: Path) -> list[str]:
    errors: list[str] = []
    index_path = memory_root / "MEMORY.md"
    if not index_path.exists():
        return ["missing memory/MEMORY.md"]

    index_text = index_path.read_text(encoding="utf-8")
    lines = index_text.splitlines()
    if not lines or lines[0].strip() != "# MEMORY":
        errors.append("memory/MEMORY.md must start with '# MEMORY'")

    for line_no, line in enumerate(lines, start=1):
        if line.startswith("- "):
            if len(line) > INDEX_LINE_LIMIT:
                errors.append(f"memory/MEMORY.md line {line_no} exceeds {INDEX_LINE_LIMIT} chars")
            if "](" not in line:
                errors.append(f"memory/MEMORY.md line {line_no} is not a markdown pointer")
        elif line.strip() and line_no != 1:
            errors.append(f"memory/MEMORY.md line {line_no} contains prose outside pointer lines")

    links = parse_index_links(index_text)
    for name in FORMAL_MEMORY_FILES:
        if name not in links:
            errors.append(f"memory/MEMORY.md missing pointer to {name}")
        if not (memory_root / name).exists():
            errors.append(f"missing memory/{name}")

    for link in links:
        if link.startswith("/") or "\\" in link or ".." in Path(link).parts:
            errors.append(f"invalid index path form: {link}")
            continue
        if not (memory_root / link).exists():
            errors.append(f"index pointer target missing: {link}")

    return errors


def audit_inbox(memory_root: Path) -> list[str]:
    errors: list[str] = []
    inbox = memory_root / "inbox"
    if not inbox.exists():
        return errors
    for path in sorted(inbox.glob("*.json")):
        try:
            item = json.loads(path.read_text(encoding="utf-8"))
        except Exception as exc:  # noqa: BLE001
            errors.append(f"{path.name}: invalid json: {exc}")
            continue
        for key in ["timestamp", "source_kind", "raw_text"]:
            if key not in item:
                errors.append(f"{path.name}: missing {key}")
        if item.get("source_kind") not in VALID_INBOX_KINDS:
            errors.append(f"{path.name}: invalid source_kind {item.get('source_kind')!r}")
        if not isinstance(item.get("raw_text"), str):
            errors.append(f"{path.name}: raw_text must be string")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--data-root", type=Path, default=default_data_root())
    parser.add_argument("--init-fixture", action="store_true")
    args = parser.parse_args()

    if args.init_fixture:
        init_fixture(args.data_root)

    memory_root = args.data_root / "memory"
    errors: list[str] = []
    if not memory_root.exists():
        errors.append(f"missing memory root: {memory_root}")
    else:
        errors.extend(audit_memory_index(memory_root))
        errors.extend(audit_inbox(memory_root))

    report = {
        "data_root": str(args.data_root),
        "memory_root": str(memory_root),
        "errors": errors,
        "result": "PASS" if not errors else "FAIL",
    }
    print(json.dumps(report, indent=2, ensure_ascii=False))
    return 0 if not errors else 1


if __name__ == "__main__":
    sys.exit(main())
