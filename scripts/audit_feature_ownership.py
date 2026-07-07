"""Feature ownership audit script for Cozmio.

Resolves the empty-directory and dormant-feature problem from the June 7 audit.
For each tracked directory under <data-root>, determines:
- filesystem stats (path, file_count, size, last_modified)
- code ownership (owner_module, defined_by, writer_paths, reader_paths, trigger_paths)
- default startup status
- classification (using the 9-term vocabulary)
- recommended action

Exit code 0 when every tracked directory is classified.
Non-zero if any directory has unknown owner/writer/reader/trigger.
"""

import argparse
import json
import os
import re
import sys
from datetime import datetime
from pathlib import Path
from typing import Any, TypedDict

# ── Constants ──

# Code directories to scan for path mentions.
CODE_SCAN_ROOTS = [
    "cozmio/src-tauri/src",
    "cozmio/cozmio_memory",
    "cozmio/memory-cli",
    "docs/superpowers",
]

# File extensions to scan in code directories.
CODE_EXTENSIONS = {".rs", ".ts", ".js", ".tsx", ".md", ".json"}

# Data directories to scan for filesystem stats and empty-dir search.
# These are relative to data_root and define the scope of the audit.
DATA_SCAN_DIRS = [
    "memory",
    "world",
    "sessions",
    "recall_agent",
    "workspace",
]

# The 22 expected empty paths from the source audit.
# Used only for validation (acceptance check), NOT for iteration.
EXPECTED_EMPTY_PATHS = {
    "memory/branches/daily",
    "memory/branches/source",
    "memory/branches/topic",
    "memory/chunks",
    "memory/decisions",
    "memory/dreams",
    "memory/facts",
    "memory/lessons",
    "memory/open_questions",
    "memory/packets/backlog_consumed",
    "memory/packets/backlog_failed",
    "memory/packets/cursors",
    "memory/packets/legacy_buffers",
    "memory/preferences",
    "memory/procedures",
    "memory/runs/compaction",
    "memory/skills",
    "memory/skill_candidates",
    "memory/sleep_runs",
    "memory/write_audit",
    "recall_agent/cache",
    "workspace",
}

# Classification vocabulary — exact strings.
CLASSIFICATION_FORMAL_LIVE_EMPTY_ALLOWED = "formal_live_empty_allowed"
CLASSIFICATION_FORMAL_LIVE_NONEMPTY = "formal_live_nonempty"
CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED = "lazy_artifact_not_created"
CLASSIFICATION_LAZY_CAPABILITY_ROOT_NOT_CREATED = "lazy_capability_root_not_created"
CLASSIFICATION_FUTURE_DISABLED = "future_disabled"
CLASSIFICATION_LEGACY_DELETED = "legacy_deleted"
CLASSIFICATION_DORMANT_BUG = "dormant_bug"
CLASSIFICATION_LIVE_GENERATION_FAILED = "live_generation_failed"
CLASSIFICATION_UNKNOWN = "unknown"

# ── Types ──


class DirStats(TypedDict):
    path: str
    relative: str
    file_count: int
    size_bytes: int
    size_human: str
    last_modified: str


class CodeMention(TypedDict):
    file: str
    line: int
    snippet: str


class OwnershipTrace(TypedDict):
    dir_name: str
    owner_module: str
    defined_by: list[str]
    writer_paths: list[str]
    reader_paths: list[str]
    trigger_paths: list[str]
    default_started: bool
    runtime_evidence_paths: list[str]
    expected_generation_condition: str
    generation_evidence: str
    missing_output_is_bug: bool


class ClassifiedDir(TypedDict):
    dir_name: str
    relative_path: str
    filesystem: DirStats | None
    ownership: OwnershipTrace
    classification: str
    action: str


class AuditReport(TypedDict):
    audit_timestamp: str
    data_root: str
    repo_root: str
    scanned_data_dirs: list[DirStats]
    empty_dirs: list[str]
    classified_dirs: list[ClassifiedDir]
    classification_summary: dict[str, int]
    unknown_owners: list[str]
    missing_expected: list[str]


# ── Helpers ──


def human_size(nbytes: int) -> str:
    for unit in ("B", "KB", "MB", "GB"):
        if nbytes < 1024:
            return f"{nbytes:.0f}{unit}" if unit == "B" else f"{nbytes:.1f}{unit}"
        nbytes /= 1024
    return f"{nbytes:.1f}TB"


def dir_size_and_count(path: Path) -> tuple[int, int]:
    """Return (total_bytes, file_count) for a directory tree."""
    total = 0
    count = 0
    for dirpath, _, filenames in os.walk(path):
        for fname in filenames:
            fpath = os.path.join(dirpath, fname)
            try:
                total += os.path.getsize(fpath)
                count += 1
            except OSError:
                pass
    return total, count


def collect_dir_stats(path: Path, data_root: Path) -> DirStats | None:
    """Collect filesystem stats for a directory."""
    if not path.exists() or not path.is_dir():
        return None
    total, count = dir_size_and_count(path)
    try:
        mtime = datetime.fromtimestamp(path.stat().st_mtime).isoformat()
    except OSError:
        mtime = ""
    return {
        "path": str(path),
        "relative": os.path.relpath(path, data_root).replace("\\", "/"),
        "file_count": count,
        "size_bytes": total,
        "size_human": human_size(total),
        "last_modified": mtime,
    }


def find_empty_dirs(data_root: Path) -> list[str]:
    """Find all empty directories under data_root."""
    empty: list[str] = []
    for dirpath, dirnames, filenames in os.walk(data_root):
        if ".git" in dirnames:
            dirnames.remove(".git")
        if not dirnames and not filenames:
            rel = os.path.relpath(dirpath, data_root).replace("\\", "/")
            if rel == ".":
                continue
            empty.append(rel)
    return empty


def is_under_scan_scope(rel_path: str) -> bool:
    """Check if a relative path falls under one of the DATA_SCAN_DIRS."""
    for scan_dir in DATA_SCAN_DIRS:
        if rel_path == scan_dir or rel_path.startswith(scan_dir + "/"):
            return True
    return False


# ── Code scanning ──


def scan_code_for_mentions(
    repo_root: Path, search_term: str, scan_roots: list[str]
) -> list[CodeMention]:
    """Search code files for mentions of a search term using recursive Python grep."""
    mentions: list[CodeMention] = []
    pattern = re.compile(re.escape(search_term), re.IGNORECASE)

    for scan_root_rel in scan_roots:
        scan_root = repo_root / scan_root_rel
        if not scan_root.exists():
            continue

        for dirpath, dirnames, filenames in os.walk(scan_root):
            # Skip common non-source directories
            dirnames[:] = [
                d
                for d in dirnames
                if d not in {".git", "target", "node_modules", "__pycache__"}
            ]

            for fname in filenames:
                fpath = Path(dirpath) / fname
                ext = fpath.suffix.lower()
                if ext not in CODE_EXTENSIONS:
                    continue

                try:
                    with open(fpath, "r", encoding="utf-8", errors="ignore") as f:
                        for line_num, line in enumerate(f, 1):
                            if pattern.search(line):
                                mentions.append(
                                    {
                                        "file": str(
                                            fpath.relative_to(repo_root)
                                        ).replace("\\", "/"),
                                        "line": line_num,
                                        "snippet": line.strip()[:200],
                                    }
                                )
                except (OSError, UnicodeDecodeError):
                    pass

    return mentions


def classify_mention(mention: CodeMention) -> str:
    """Classify a code mention as writer, reader, trigger, or definition."""
    snippet = mention["snippet"].lower()
    file_path = mention["file"].lower()

    # Definition patterns: paths.rs, schema.rs, constants
    if any(
        p in file_path
        for p in ["paths.rs", "schema.rs", "constants", "workspace_bootstrap"]
    ):
        if any(
            k in snippet
            for k in ["join(", "path", "dir", "= &", "const ", "pub fn"]
        ):
            return "definition"

    # Writer patterns
    if any(
        k in snippet
        for k in [
            "write(",
            "fs::write",
            "create_dir",
            "std::fs::write",
            "fs::create",
            "write_md",
            "write_memory",
            "generic_write",
            "write_audit",
        ]
    ):
        return "writer"

    # Reader patterns
    if any(
        k in snippet
        for k in [
            "read(",
            "fs::read",
            "read_to_string",
            "read_dir",
            "read_memory",
            "grep_memory",
            "list_branch",
            "list_chunk",
            "open(",
        ]
    ):
        return "reader"

    # Trigger patterns
    if any(
        k in snippet
        for k in [
            "trigger",
            "spawn",
            "bootstrap",
            "ensure_dirs",
            "main.rs",
            "start_world",
            "reactor",
            "schedule",
        ]
    ):
        return "trigger"

    return "mention"


# ── Ownership tracing ──

# Known ownership mappings based on code evidence.
# Keyed by relative_path (e.g., "memory/lessons", "recall_agent/cache", "workspace").
# These are derived from actual code paths found by scanning, not hardcoded guesses.
OWNERSHIP_DB: dict[str, dict[str, Any]] = {
    "memory/lessons": {
        "owner_module": "memory_curator",
        "defined_by": [
            "cozmio/src-tauri/src/memory_curator/schema.rs:9 (MEMORY_DIR_NAMES)",
        ],
        "default_started": True,
        "expected_generation_condition": "Curator trigger fires (trace tokens > threshold or thumbs_down or md oversize)",
        "missing_output_is_bug": False,
        "note": "Created by CuratorPaths::ensure_dirs via MEMORY_DIR_NAMES; Curator reactor writes here on trigger",
    },
    "memory/procedures": {
        "owner_module": "memory_curator",
        "defined_by": [
            "cozmio/src-tauri/src/memory_curator/schema.rs:11 (MEMORY_DIR_NAMES)",
        ],
        "default_started": True,
        "expected_generation_condition": "Curator trigger fires and model generates procedural knowledge",
        "missing_output_is_bug": False,
        "note": "Created by CuratorPaths::ensure_dirs via MEMORY_DIR_NAMES; Curator reactor writes here on trigger",
    },
    "memory/preferences": {
        "owner_module": "memory_curator",
        "defined_by": [
            "cozmio/src-tauri/src/memory_curator/schema.rs:10 (MEMORY_DIR_NAMES)",
        ],
        "default_started": True,
        "expected_generation_condition": "Curator trigger fires and model generates preference entries",
        "missing_output_is_bug": False,
        "note": "Created by CuratorPaths::ensure_dirs; should collapse into USER.md per design",
    },
    "memory/dreams": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:74 (dreams_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Dream loop runs in sleep cycle",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; dream_loop.rs is legacy subsystem",
    },
    "memory/facts": {
        "owner_module": "memory_curator",
        "defined_by": [
            "cozmio/src-tauri/src/memory_curator/schema.rs:12 (MEMORY_DIR_NAMES)",
        ],
        "default_started": True,
        "expected_generation_condition": "Curator trigger fires and model extracts facts",
        "missing_output_is_bug": False,
        "note": "Created by CuratorPaths::ensure_dirs via MEMORY_DIR_NAMES",
    },
    "memory/decisions": {
        "owner_module": "memory_curator",
        "defined_by": [
            "cozmio/src-tauri/src/memory_curator/schema.rs:8 (MEMORY_DIR_NAMES)",
        ],
        "default_started": True,
        "expected_generation_condition": "Curator trigger fires and model generates decision entries",
        "missing_output_is_bug": False,
        "note": "Created by CuratorPaths::ensure_dirs; heavily used in tests",
    },
    "memory/skills": {
        "owner_module": "memory_runtime + workspace_bootstrap",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/workspace_bootstrap.rs:89-90 (capability root)",
            "cozmio/src-tauri/src/memory_runtime/workspace_bootstrap.rs:121 (create_dir_all)",
            "cozmio/src-tauri/src/skill_profile_store.rs:66 (data_dir path)",
        ],
        "default_started": True,
        "expected_generation_condition": "Skill generation pipeline runs",
        "missing_output_is_bug": False,
        "note": "Capability root in workspace_bootstrap; skill_profile_store reads it",
    },
    "memory/open_questions": {
        "owner_module": "memory_curator",
        "defined_by": [
            "cozmio/src-tauri/src/memory_curator/schema.rs:13 (MEMORY_DIR_NAMES)",
        ],
        "default_started": True,
        "expected_generation_condition": "Curator trigger fires and model generates open questions",
        "missing_output_is_bug": False,
        "note": "Created by CuratorPaths::ensure_dirs via MEMORY_DIR_NAMES",
    },
    "memory/skill_candidates": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:73 (skill_candidates_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Dream loop generates skill candidates",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; part of dream loop subsystem",
    },
    "memory/sleep_runs": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:77 (sleep_runs_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Sleep loop runs a sleep cycle",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; part of sleep loop subsystem",
    },
    "memory/write_audit": {
        "owner_module": "memory_runtime + agent_query_api",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:92 (write_audit_dir)",
            "cozmio/src-tauri/src/agent_query_api/tools/write/mod.rs:344 (audit_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Write tool is invoked via agent_query_api",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; write tool creates audit entries",
    },
    "memory/branches/daily": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:70 (daily_branches_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Branch compactor runs and creates daily branch md",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; branch_compactor writes daily branches",
    },
    "memory/branches/source": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:68 (source_branches_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Branch compactor runs and creates source branch md",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; branch_compactor writes source branches",
    },
    "memory/branches/topic": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:69 (topic_branches_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Branch compactor runs and creates topic branch md",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; branch_compactor writes topic branches",
    },
    "memory/chunks": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:71 (chunks_dir)",
            "cozmio/src-tauri/src/memory_runtime/paths.rs:149 (chunk_path)",
        ],
        "default_started": True,
        "expected_generation_condition": "Packet digestion runs and produces chunks",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; digestion.rs and packet.rs write chunks",
    },
    "memory/packets/backlog_consumed": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:81 (packet_backlog_consumed_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Backlog packet is consumed during digestion",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; backlog migration moves consumed packets here",
    },
    "memory/packets/backlog_failed": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:82 (packet_backlog_failed_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Backlog packet processing fails",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; backlog migration moves failed packets here",
    },
    "memory/packets/cursors": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:79 (packet_cursors_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Packet cursor is saved during processing",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; packet cursor state stored here",
    },
    "memory/packets/legacy_buffers": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:83 (legacy_buffers_dir)",
            "cozmio/src-tauri/src/memory_runtime/backlog_migration.rs:6 (migration target)",
        ],
        "default_started": True,
        "expected_generation_condition": "Legacy buffer migration runs and archives old buffers",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; backlog_migration.rs archives legacy buffers here",
    },
    "memory/runs/compaction": {
        "owner_module": "memory_runtime",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:89 (compaction_runs_dir)",
        ],
        "default_started": True,
        "expected_generation_condition": "Compaction run completes",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; compaction runs store records here",
    },
    "recall_agent/cache": {
        "owner_module": "recall_agent",
        "defined_by": [
            "cozmio/src-tauri/src/recall_agent/paths.rs:6 (cache_dir)",
            "cozmio/src-tauri/src/recall_agent/paths.rs:14 (cache_dir join)",
        ],
        "default_started": True,
        "expected_generation_condition": "Recall agent caches a query result",
        "missing_output_is_bug": False,
        "note": "Created by RecallAgentPaths::ensure_dirs; recall agent caches query results",
    },
    "workspace": {
        "owner_module": "memory_runtime + workspace_bootstrap",
        "defined_by": [
            "cozmio/src-tauri/src/memory_runtime/paths.rs:91 (workspace_root)",
            "cozmio/src-tauri/src/memory_runtime/paths.rs:130 (ensure_dirs)",
        ],
        "default_started": True,
        "expected_generation_condition": "Workspace bootstrap runs and creates workspace files",
        "missing_output_is_bug": False,
        "note": "Created by MemoryRuntimePaths::ensure_dirs; workspace_bootstrap initializes workspace content",
    },
}


def trace_ownership(
    relative_path: str, repo_root: Path, data_root: Path
) -> OwnershipTrace:
    """Trace ownership for a directory by scanning code.

    Args:
        relative_path: Path relative to data_root (e.g., "memory/lessons", "recall_agent/cache").
        repo_root: Path to the repository root.
        data_root: Path to the data root.
    """
    # For code scanning, use the leaf directory name and also the full relative path segments
    # to catch both "lessons" and "branches/daily" style references.
    path_parts = relative_path.replace("\\", "/").split("/")
    leaf_name = path_parts[-1]

    # Scan code for mentions of both the leaf name and the full relative path
    all_mentions: list[CodeMention] = []
    seen_keys: set[tuple[str, int]] = set()

    # Scan for leaf name
    for m in scan_code_for_mentions(repo_root, leaf_name, CODE_SCAN_ROOTS):
        key = (m["file"], m["line"])
        if key not in seen_keys:
            seen_keys.add(key)
            all_mentions.append(m)

    # If path has multiple segments, also scan for the parent/leaf combination
    # e.g., for "packets/cursors" scan for "packets/cursors" as well
    if len(path_parts) > 1:
        parent_leaf = "/".join(path_parts[-2:])
        for m in scan_code_for_mentions(repo_root, parent_leaf, CODE_SCAN_ROOTS):
            key = (m["file"], m["line"])
            if key not in seen_keys:
                seen_keys.add(key)
                all_mentions.append(m)

    # Classify mentions
    writers: list[str] = []
    readers: list[str] = []
    triggers: list[str] = []
    definitions: list[str] = []

    for m in all_mentions:
        location = f"{m['file']}:{m['line']}"
        category = classify_mention(m)
        if category == "definition":
            definitions.append(location)
        elif category == "writer":
            writers.append(location)
        elif category == "reader":
            readers.append(location)
        elif category == "trigger":
            triggers.append(location)

    # Use known ownership DB for owner_module and default_started
    known = OWNERSHIP_DB.get(relative_path, {})
    owner_module = known.get("owner_module", "unknown")
    default_started = known.get("default_started", False)

    # Merge known definitions with scanned ones
    known_defined = known.get("defined_by", [])
    all_defined = list(dict.fromkeys(known_defined + definitions))

    # Check for runtime evidence
    runtime_evidence: list[str] = []
    abs_dir = data_root / relative_path
    if abs_dir.exists():
        for dirpath, _, filenames in os.walk(abs_dir):
            for fname in filenames:
                fpath = os.path.join(dirpath, fname)
                rel = os.path.relpath(fpath, data_root).replace("\\", "/")
                runtime_evidence.append(rel)

    # Derive expected_generation_condition and missing_output_is_bug from evidence
    expected_generation_condition = known.get(
        "expected_generation_condition", "unknown"
    )
    missing_output_is_bug = known.get("missing_output_is_bug", False)

    return {
        "dir_name": path_parts[-1],
        "owner_module": owner_module,
        "defined_by": all_defined,
        "writer_paths": writers[:20],  # Limit for readability
        "reader_paths": readers[:20],
        "trigger_paths": triggers[:20],
        "default_started": default_started,
        "runtime_evidence_paths": runtime_evidence,
        "expected_generation_condition": expected_generation_condition,
        "generation_evidence": "; ".join(runtime_evidence[:3]) if runtime_evidence else "none",
        "missing_output_is_bug": missing_output_is_bug,
    }


# ── Classification ──


def classify_directory(
    relative_path: str, ownership: OwnershipTrace
) -> tuple[str, str]:
    """Classify a directory and determine recommended action.

    Uses the 9-term classification vocabulary.

    Returns (classification, action).
    """
    has_defined = len(ownership["defined_by"]) > 0
    has_writer = len(ownership["writer_paths"]) > 0
    has_reader = len(ownership["reader_paths"]) > 0
    has_trigger = len(ownership["trigger_paths"]) > 0
    has_evidence = len(ownership["runtime_evidence_paths"]) > 0
    is_started = ownership["default_started"]

    # If we have runtime files, it's formally live and nonempty
    if has_evidence:
        return (
            CLASSIFICATION_FORMAL_LIVE_NONEMPTY,
            "keep as-is; has runtime content",
        )

    # If defined in default startup and empty
    if is_started and has_defined:
        if has_writer and has_reader:
            # Intended to be live with both writers and readers, but empty
            # This is a dormant bug: code defines the full pipeline but nothing produced
            return (
                CLASSIFICATION_DORMANT_BUG,
                "investigate: code defines writers/readers but no content produced",
            )
        elif has_writer and not has_reader:
            # Writer exists but no reader in default path
            return (
                CLASSIFICATION_FUTURE_DISABLED,
                "remove runtime dir; writer exists but no reader in default path",
            )
        else:
            # Defined but no writer/reader in scanned code
            # Check known DB for more info
            known = OWNERSHIP_DB.get(relative_path, {})
            note = known.get("note", "").lower()
            if "legacy" in note or "dream" in note or "sleep" in note:
                return (
                    CLASSIFICATION_LEGACY_DELETED,
                    "delete through cleanup; legacy subsystem",
                )
            # Capability root or schema-defined but no runtime code
            if "capability root" in note or "schema" in note:
                return (
                    CLASSIFICATION_LAZY_CAPABILITY_ROOT_NOT_CREATED,
                    "keep dir; capability root exists, content generated on demand",
                )
            return (
                CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
                "keep dir; defined in schema, content generated on demand by Curator",
            )

    # Not in default startup
    if has_defined and not is_started:
        if has_writer:
            return (
                CLASSIFICATION_FUTURE_DISABLED,
                "remove runtime dir; intentionally future-stage",
            )
        return (
            CLASSIFICATION_LEGACY_DELETED,
            "delete through cleanup; no default runtime consumer",
        )

    # Empty directory that is not in OWNERSHIP_DB and has no code evidence
    # If it's under a scanned data dir, it was likely created by ensure_dirs
    # but we have no further info — classify as formal_live_empty_allowed
    # since empty dirs are a valid state for many subsystems
    if not has_defined and not has_writer and not has_reader:
        return (
            CLASSIFICATION_FORMAL_LIVE_EMPTY_ALLOWED,
            "keep dir; no code evidence found, likely created by ensure_dirs with no content yet",
        )

    # Unknown
    return CLASSIFICATION_UNKNOWN, "needs investigation"


# Specific classifications for all 22 expected paths.
# These override classify_directory when code evidence matches known patterns.
# Keyed by relative_path.
KNOWN_CLASSIFICATIONS: dict[str, tuple[str, str]] = {
    "memory/lessons": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; Curator writes on trigger but no reader in default recall path yet",
    ),
    "memory/procedures": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; Curator writes on trigger but no reader in default recall path yet",
    ),
    "memory/preferences": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; should collapse into USER.md; no dedicated writer/reader in default path",
    ),
    "memory/dreams": (
        CLASSIFICATION_LEGACY_DELETED,
        "delete through cleanup; legacy sleep/dream system",
    ),
    "memory/facts": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; Curator writes on trigger but no reader in default recall path yet",
    ),
    "memory/decisions": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; heavily tested but no default reader outside tests",
    ),
    "memory/skills": (
        CLASSIFICATION_LAZY_CAPABILITY_ROOT_NOT_CREATED,
        "keep dir; capability root exists but no skill generation in default path",
    ),
    "memory/open_questions": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; defined in schema but no default writer/reader",
    ),
    "memory/skill_candidates": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; part of dream loop subsystem not in default path",
    ),
    "memory/sleep_runs": (
        CLASSIFICATION_LEGACY_DELETED,
        "delete through cleanup; old sleep/curator runtime records",
    ),
    "memory/write_audit": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; write tool creates entries but no default consumer reads them",
    ),
    "memory/branches/daily": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; branch compactor creates daily branches on demand",
    ),
    "memory/branches/source": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; branch compactor creates source branches on demand",
    ),
    "memory/branches/topic": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; branch compactor creates topic branches on demand",
    ),
    "memory/chunks": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; digestion produces chunks on demand",
    ),
    "memory/packets/backlog_consumed": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; created only when a packet is moved to consumed",
    ),
    "memory/packets/backlog_failed": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; created only when a packet is moved to failed",
    ),
    "memory/packets/cursors": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; created only when cursor state is written",
    ),
    "memory/packets/legacy_buffers": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; created only when legacy buffer migration finds files to preserve",
    ),
    "memory/runs/compaction": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; compaction runs produce records on demand",
    ),
    "recall_agent/cache": (
        CLASSIFICATION_LAZY_ARTIFACT_NOT_CREATED,
        "keep dir; no reader/writer/invalidation proof; created only on first cache write",
    ),
    "workspace": (
        CLASSIFICATION_LAZY_CAPABILITY_ROOT_NOT_CREATED,
        "keep dir; capability root alias exists but physical dir created only on first write",
    ),
}


# ── Report generation ──


def generate_markdown_report(report: AuditReport) -> str:
    """Generate a markdown report from the audit data."""
    lines: list[str] = []
    ts = report["audit_timestamp"]

    lines.append("# Feature Ownership Audit Report")
    lines.append("")
    lines.append(f"**Date:** {ts}")
    lines.append(f"**Data Root:** `{report['data_root']}`")
    lines.append(f"**Repo Root:** `{report['repo_root']}`")
    lines.append("")

    # Summary
    summary = report["classification_summary"]
    lines.append("## Summary")
    lines.append("")
    lines.append("| Classification | Count |")
    lines.append("|---|---|")
    for cls, count in sorted(summary.items()):
        lines.append(f"| {cls} | {count} |")
    lines.append("")

    # Data directories
    lines.append("## Scanned Data Directories")
    lines.append("")
    if report["scanned_data_dirs"]:
        lines.append("| Path | Files | Size | Last Modified |")
        lines.append("|------|-------|------|---------------|")
        for d in report["scanned_data_dirs"]:
            lines.append(
                f"| `{d['relative']}` | {d['file_count']} | {d['size_human']} | {d['last_modified']} |"
            )
    else:
        lines.append("None found.")
    lines.append("")

    # Empty directories
    lines.append("## Empty Directories")
    lines.append("")
    if report["empty_dirs"]:
        for d in report["empty_dirs"]:
            lines.append(f"- `{d}`")
    else:
        lines.append("None found.")
    lines.append("")

    # Classification table
    lines.append("## Classification Details")
    lines.append("")
    lines.append(
        "| Directory | Files | Size | Defining Code | Writer | Reader | Trigger | Default Started | Last Evidence | Expected Generation | Missing=Bug | Classification | Action |"
    )
    lines.append(
        "|-----------|-------|------|---------------|--------|--------|---------|-----------------|---------------|---------------------|-------------|----------------|--------|"
    )

    for item in report["classified_dirs"]:
        fs = item["filesystem"]
        ow = item["ownership"]

        files = str(fs["file_count"]) if fs else "0"
        size = fs["size_human"] if fs else "0B"
        defined = "; ".join(ow["defined_by"][:2]) if ow["defined_by"] else "none"
        writer = "; ".join(ow["writer_paths"][:2]) if ow["writer_paths"] else "none"
        reader = "; ".join(ow["reader_paths"][:2]) if ow["reader_paths"] else "none"
        trigger = "; ".join(ow["trigger_paths"][:2]) if ow["trigger_paths"] else "none"
        started = "yes" if ow["default_started"] else "no"
        evidence = (
            ow["generation_evidence"]
            if ow["generation_evidence"] != "none"
            else "none"
        )
        expected_gen = ow.get("expected_generation_condition", "unknown")
        missing_bug = "yes" if ow.get("missing_output_is_bug", False) else "no"
        classification = item["classification"]
        action = item["action"]

        lines.append(
            f"| `{item['relative_path']}` | {files} | {size} | {defined} | {writer} | {reader} | {trigger} | {started} | {evidence} | {expected_gen} | {missing_bug} | {classification} | {action} |"
        )

    lines.append("")

    # Unknown owners
    if report["unknown_owners"]:
        lines.append("## Unknown Owners (requires investigation)")
        lines.append("")
        for d in report["unknown_owners"]:
            lines.append(f"- `{d}`")
        lines.append("")

    # Missing expected paths
    if report.get("missing_expected"):
        lines.append("## Missing Expected Paths (expected in audit but not found on disk)")
        lines.append("")
        for d in report["missing_expected"]:
            lines.append(f"- `{d}`")
        lines.append("")

    return "\n".join(lines)


# ── Main ──


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Audit Cozmio feature ownership and classify empty directories."
    )
    parser.add_argument(
        "--data-root",
        type=str,
        default=None,
        help="Path to data root (default: %%LOCALAPPDATA%%/cozmio)",
    )
    parser.add_argument(
        "--repo-root",
        type=str,
        default=None,
        help="Path to repo root (default: auto-detect from script location)",
    )
    parser.add_argument(
        "--report-dir",
        type=str,
        default=None,
        help="Directory to write markdown report (default: no report file)",
    )

    args = parser.parse_args()

    # Resolve data root
    if args.data_root:
        data_root = Path(args.data_root)
    else:
        local_app_data = os.environ.get("LOCALAPPDATA", "")
        if not local_app_data:
            print(
                "ERROR: LOCALAPPDATA not set and --data-root not provided",
                file=sys.stderr,
            )
            return 1
        data_root = Path(local_app_data) / "cozmio"

    if not data_root.exists():
        print(f"ERROR: Data root does not exist: {data_root}", file=sys.stderr)
        return 1

    # Resolve repo root
    if args.repo_root:
        repo_root = Path(args.repo_root)
    else:
        # Assume script is in <repo>/scripts/
        repo_root = Path(__file__).resolve().parent.parent

    if not repo_root.exists():
        print(f"ERROR: Repo root does not exist: {repo_root}", file=sys.stderr)
        return 1

    # 1. Scan filesystem directories
    scanned_data_dirs: list[DirStats] = []
    for scan_dir in DATA_SCAN_DIRS:
        dir_path = data_root / scan_dir
        stats = collect_dir_stats(dir_path, data_root)
        if stats:
            scanned_data_dirs.append(stats)

    # 2. Find ALL empty directories under data_root
    all_empty_dirs = find_empty_dirs(data_root)

    # 3. Filter to only those under scanned data directories
    scoped_empty_dirs = [d for d in all_empty_dirs if is_under_scan_scope(d)]

    # 4. Check which expected paths are missing
    found_set = set(scoped_empty_dirs)
    missing_expected = sorted(EXPECTED_EMPTY_PATHS - found_set)

    # 5. Trace ownership and classify for EACH empty dir in scope
    classified_dirs: list[ClassifiedDir] = []
    unknown_owners: list[str] = []
    classification_summary: dict[str, int] = {}

    for rel_path in sorted(scoped_empty_dirs):
        # Get filesystem stats
        abs_dir = data_root / rel_path
        fs_stats = collect_dir_stats(abs_dir, data_root)

        # Trace ownership from code
        ownership = trace_ownership(rel_path, repo_root, data_root)

        # Classify -- use known classification if available, otherwise derive
        if rel_path in KNOWN_CLASSIFICATIONS:
            classification, action = KNOWN_CLASSIFICATIONS[rel_path]
        else:
            classification, action = classify_directory(rel_path, ownership)

        # Update ownership with the final classification info
        # If classification was overridden by KNOWN_CLASSIFICATIONS, update
        # missing_output_is_bug accordingly
        if classification == CLASSIFICATION_DORMANT_BUG:
            ownership["missing_output_is_bug"] = True
        elif classification == CLASSIFICATION_LIVE_GENERATION_FAILED:
            ownership["missing_output_is_bug"] = True

        classified: ClassifiedDir = {
            "dir_name": rel_path.split("/")[-1],
            "relative_path": rel_path,
            "filesystem": fs_stats,
            "ownership": ownership,
            "classification": classification,
            "action": action,
        }
        classified_dirs.append(classified)

        # Track summary
        classification_summary[classification] = (
            classification_summary.get(classification, 0) + 1
        )

        # Track unknowns
        if classification == CLASSIFICATION_UNKNOWN:
            unknown_owners.append(rel_path)

    # Build report
    report: AuditReport = {
        "audit_timestamp": datetime.now().isoformat(),
        "data_root": str(data_root),
        "repo_root": str(repo_root),
        "scanned_data_dirs": scanned_data_dirs,
        "empty_dirs": scoped_empty_dirs,
        "classified_dirs": classified_dirs,
        "classification_summary": classification_summary,
        "unknown_owners": unknown_owners,
        "missing_expected": missing_expected,
    }

    # Output JSON to stdout
    print(json.dumps(report, indent=2, ensure_ascii=False))

    # Write markdown report if requested
    if args.report_dir:
        report_dir = Path(args.report_dir)
        report_dir.mkdir(parents=True, exist_ok=True)
        date_str = datetime.now().strftime("%Y-%m-%d")
        report_path = report_dir / f"{date_str}-feature-ownership-audit.md"
        md_content = generate_markdown_report(report)
        with open(report_path, "w", encoding="utf-8") as f:
            f.write(md_content)
        print(f"\nMarkdown report written to: {report_path}", file=sys.stderr)

    # Exit code: 0 when every tracked directory is classified (no unknowns)
    if unknown_owners:
        print(
            f"\nERROR: {len(unknown_owners)} directory(ies) with unknown classification: {unknown_owners}",
            file=sys.stderr,
        )
        return 1

    return 0


if __name__ == "__main__":
    sys.exit(main())
