"""Legacy runtime data cleanup script for Cozmio.

Deletes legacy directories that have no current consumer.
Supports --dry-run (default) and --apply modes.
Handles temp file cleanup and retention enforcement.

Safety:
- Never deletes core assets (screen_memory.db, world files, memory/*.md, sessions/, cozmio.json)
- Writes one deletion audit line per removed path to archive/deleted-log-audit.jsonl
- Always dry-run first unless --apply is explicitly passed
- Never deletes files modified in the last hour (active write protection)
- Integrates with audit_feature_ownership.py classifications before applying deletions

Exit code 0 on success, 1 on error.
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import time
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any, TypedDict

# ── Constants ──

LEGACY_DIRS: list[str] = [
    "event-log",
    "trace-ledger",
    "memory_compaction",
    "memory_protocol",
    "recovery",
    "shadow-mode",
    "claude-code-events",
    "memory/recall_traces",
    "memory/packets/backlog",
]

# Paths that must NEVER be deleted
CORE_PROTECTED_PATHS: list[str] = [
    "screen_memory",
    "world",
    "sessions",
    "cozmio.json",
    "memory",
]

# Within screen_memory, what is a core asset (not a temp file)
SCREEN_MEMORY_CORE: list[str] = [
    "screen_memory.db",
    "_cozmio_manifest.json",
    "ocr_dependency_report.json",
    "ocr_health.json",
]

# Paths to scan for .tmp files
TMP_SCAN_DIRS: list[str] = [
    "fact_stream",
    "screen_memory/videos",
    "world/days",
    "world/sessions",
]

# Retention defaults (days)
DEFAULT_FACT_STREAM_DAYS = 7
DEFAULT_TEMP_FILES_DAYS = 3
DEFAULT_LOGS_DAYS = 30

# Active write protection: never delete files modified within this window
ACTIVE_WRITE_PROTECTION_HOURS = 1

# Core data directories that must not be subject to log retention
RETENTION_EXCLUDE_PREFIXES: list[str] = [
    "sessions",
    "world",
    "memory",
    "screen_memory",
    "recall_agent",
    "memory_curator",
]


# ── Audit integration constants ──

# Classifications that ALLOW deletion of empty directories.
# These are safe to remove because they are either legacy or never created on demand.
AUDIT_DELETABLE_CLASSIFICATIONS: set[str] = {
    "legacy_deleted",
    "future_disabled",
    "lazy_artifact_not_created",
    "lazy_capability_root_not_created",
}

# Classifications that BLOCK cleanup entirely (pre-check).
# If any empty directory has one of these, refuse to run --apply.
AUDIT_BLOCKING_CLASSIFICATIONS: set[str] = {
    "live_generation_failed",
    "dormant_bug",
    "unknown",
}

# ── Types ──

class DeletionCandidate(TypedDict):
    path: str
    relative: str
    kind: str  # "legacy_dir" | "tmp_file" | "retention_jsonl" | "retention_screen_video" | "retention_backup" | "retention_log"
    size_bytes: int
    file_count: int
    last_modified: str
    action: str  # "delete" | "skip-protected" | "skip-not-found" | "skip-active"
    reason: str


class DeletionAuditRecord(TypedDict):
    ts: str
    path: str
    kind: str
    size_bytes: int
    last_modified: str
    reason: str
    source_audit: str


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


def dir_last_modified(path: Path) -> str:
    """Return ISO timestamp of the most recently modified file in the tree."""
    latest = 0.0
    for dirpath, _, filenames in os.walk(path):
        for fname in filenames:
            fpath = os.path.join(dirpath, fname)
            try:
                mtime = os.path.getmtime(fpath)
                if mtime > latest:
                    latest = mtime
            except OSError:
                pass
    if latest == 0.0:
        return ""
    return datetime.fromtimestamp(latest).isoformat()


def run_audit_feature_ownership(
    data_root: Path, repo_root: Path
) -> dict[str, Any] | None:
    """Run audit_feature_ownership.py as a subprocess and return parsed JSON.

    Returns None if the audit script fails to run or parse.
    """
    script_path = repo_root / "scripts" / "audit_feature_ownership.py"
    if not script_path.exists():
        print(
            f"WARNING: audit script not found at {script_path}",
            file=sys.stderr,
        )
        return None

    try:
        result = subprocess.run(
            [
                sys.executable,
                str(script_path),
                "--data-root",
                str(data_root),
                "--repo-root",
                str(repo_root),
            ],
            capture_output=True,
            text=True,
            timeout=120,
        )
    except (subprocess.TimeoutExpired, OSError) as e:
        print(f"WARNING: Failed to run audit script: {e}", file=sys.stderr)
        return None

    if result.stdout.strip():
        try:
            return json.loads(result.stdout)
        except json.JSONDecodeError:
            print(
                "WARNING: Audit script output is not valid JSON",
                file=sys.stderr,
            )
            return None

    print(
        "WARNING: Audit script produced no stdout output",
        file=sys.stderr,
    )
    return None


def collect_audit_cleanup_candidates(
    data_root: Path,
    repo_root: Path,
) -> tuple[list[DeletionCandidate], list[str]]:
    """Collect deletion candidates from audit classifications.

    Returns:
        (candidates, blocking_paths) where blocking_paths is non-empty if
        any empty directory has a blocking classification that prevents --apply.
    """
    candidates: list[DeletionCandidate] = []
    blocking_paths: list[str] = []

    report = run_audit_feature_ownership(data_root, repo_root)
    if report is None:
        print(
            "WARNING: Could not run audit; falling back to legacy cleanup only",
            file=sys.stderr,
        )
        return candidates, blocking_paths

    classified_dirs: list[dict[str, Any]] = report.get("classified_dirs", [])

    for item in classified_dirs:
        rel_path = item.get("relative_path", "")
        classification = item.get("classification", "unknown")
        filesystem = item.get("filesystem")

        # Only consider empty directories from the audit
        if filesystem and filesystem.get("file_count", 0) > 0:
            continue

        abs_path = data_root / rel_path

        # Check for blocking classifications
        if classification in AUDIT_BLOCKING_CLASSIFICATIONS:
            blocking_paths.append(rel_path)
            candidates.append({
                "path": str(abs_path),
                "relative": rel_path,
                "kind": "audit_empty_dir",
                "size_bytes": 0,
                "file_count": 0,
                "last_modified": "",
                "action": "skip-blocking-classification",
                "reason": f"Audit classification '{classification}' blocks cleanup",
            })
            continue

        # Check for deletable classifications
        if classification in AUDIT_DELETABLE_CLASSIFICATIONS:
            if not abs_path.exists():
                continue

            # For audit-classified directories, the classification is the
            # authority. The audit already considered code ownership, writer/
            # reader/trigger paths, and default startup status. We only need
            # to check that the directory is actually empty (non-empty dirs
            # are never deleted automatically, regardless of classification).
            size, count = dir_size_and_count(abs_path)
            if count > 0:
                # Safety: never delete non-empty directories automatically
                candidates.append({
                    "path": str(abs_path),
                    "relative": rel_path,
                    "kind": "audit_empty_dir",
                    "size_bytes": size,
                    "file_count": count,
                    "last_modified": dir_last_modified(abs_path),
                    "action": "skip-nonempty",
                    "reason": f"Audit classified '{classification}' but directory is non-empty",
                })
                continue

            candidates.append({
                "path": str(abs_path),
                "relative": rel_path,
                "kind": "audit_empty_dir",
                "size_bytes": size,
                "file_count": count,
                "last_modified": dir_last_modified(abs_path),
                "action": "delete",
                "reason": f"Audit classified as '{classification}'; empty directory safe to remove",
            })
        # Classifications not in deletable or blocking sets are silently skipped
        # (e.g., formal_live_empty_allowed, formal_live_nonempty)

    return candidates, blocking_paths


def is_protected(relative: str, data_root: Path) -> bool:
    """Check if a path is a core protected asset that must not be deleted."""
    # Exact top-level matches
    for protected in CORE_PROTECTED_PATHS:
        if relative == protected or relative.startswith(protected + "/"):
            # Special case: memory/ subdirs are protected only for *.md files
            # But we're deleting whole directories, so any memory/ subdirectory
            # that is NOT in the legacy list is protected
            if protected == "memory":
                # Only memory/recall_traces and memory/packets/backlog are legacy
                # All other memory/ content is protected
                for legacy in LEGACY_DIRS:
                    if relative == legacy or relative.startswith(legacy + "/"):
                        return False
                return True
            return True
    return False


def is_within_active_window(mtime: float, hours: int = ACTIVE_WRITE_PROTECTION_HOURS) -> bool:
    """Check if a file was modified within the active write protection window."""
    cutoff = time.time() - (hours * 3600)
    return mtime > cutoff


def load_retention_config(data_root: Path) -> dict[str, int]:
    """Load retention settings from cozmio.json, falling back to defaults."""
    config = {
        "fact_stream_days": DEFAULT_FACT_STREAM_DAYS,
        "temp_files_days": DEFAULT_TEMP_FILES_DAYS,
        "logs_days": DEFAULT_LOGS_DAYS,
    }
    config_path = data_root / "cozmio.json"
    if config_path.exists():
        try:
            with open(config_path, "r", encoding="utf-8") as f:
                data = json.load(f)
            retention = data.get("retention", {})
            if isinstance(retention, dict):
                for key in ("fact_stream_days", "temp_files_days", "logs_days"):
                    val = retention.get(key)
                    if isinstance(val, (int, float)) and val > 0:
                        config[key] = int(val)
        except (json.JSONDecodeError, OSError):
            pass  # Use defaults
    return config


def iso_from_mtime(mtime: float) -> str:
    """Convert file mtime to ISO string."""
    return datetime.fromtimestamp(mtime).isoformat()


# ── Collection: Legacy directories ──


def collect_legacy_candidates(data_root: Path) -> list[DeletionCandidate]:
    """Collect all deletion candidates from the legacy directory list."""
    candidates: list[DeletionCandidate] = []

    for legacy_rel in LEGACY_DIRS:
        legacy_path = data_root / legacy_rel

        if not legacy_path.exists():
            candidates.append({
                "path": str(legacy_path),
                "relative": legacy_rel,
                "kind": "legacy_dir",
                "size_bytes": 0,
                "file_count": 0,
                "last_modified": "",
                "action": "skip-not-found",
                "reason": "Directory does not exist",
            })
            continue

        if not legacy_path.is_dir():
            candidates.append({
                "path": str(legacy_path),
                "relative": legacy_rel,
                "kind": "legacy_dir",
                "size_bytes": 0,
                "file_count": 0,
                "last_modified": "",
                "action": "skip-not-found",
                "reason": "Path exists but is not a directory",
            })
            continue

        # Safety check: never delete protected paths
        if is_protected(legacy_rel, data_root):
            candidates.append({
                "path": str(legacy_path),
                "relative": legacy_rel,
                "kind": "legacy_dir",
                "size_bytes": 0,
                "file_count": 0,
                "last_modified": "",
                "action": "skip-protected",
                "reason": "Path overlaps with core protected data",
            })
            continue

        size, count = dir_size_and_count(legacy_path)
        mtime = dir_last_modified(legacy_path)

        candidates.append({
            "path": str(legacy_path),
            "relative": legacy_rel,
            "kind": "legacy_dir",
            "size_bytes": size,
            "file_count": count,
            "last_modified": mtime,
            "action": "delete",
            "reason": "Legacy directory with no current consumer",
        })

    return candidates


# ── Collection: Temp file cleanup ──


def collect_tmp_candidates(
    data_root: Path,
    grace_days: int,
) -> list[DeletionCandidate]:
    """Collect .tmp files older than the grace period.

    Scans: fact_stream/screenshots/**/*.tmp,
           screen_memory/videos/**/*.tmp,
           world/days/**/*.tmp,
           world/sessions/**/*.tmp
    """
    candidates: list[DeletionCandidate] = []
    cutoff = time.time() - (grace_days * 86400)
    now = time.time()

    for scan_dir_rel in TMP_SCAN_DIRS:
        scan_dir = data_root / scan_dir_rel
        if not scan_dir.exists():
            continue

        for dirpath, _, filenames in os.walk(scan_dir):
            for fname in filenames:
                if not fname.endswith(".tmp"):
                    continue
                fpath = os.path.join(dirpath, fname)
                try:
                    stat = os.stat(fpath)
                except OSError:
                    continue

                rel = os.path.relpath(fpath, data_root)
                size = stat.st_size
                mtime = stat.st_mtime
                iso_mtime = iso_from_mtime(mtime)

                # Active write protection
                if is_within_active_window(mtime):
                    candidates.append({
                        "path": fpath,
                        "relative": rel,
                        "kind": "tmp_file",
                        "size_bytes": size,
                        "file_count": 1,
                        "last_modified": iso_mtime,
                        "action": "skip-active",
                        "reason": "Modified within active write protection window",
                    })
                    continue

                if mtime < cutoff:
                    candidates.append({
                        "path": fpath,
                        "relative": rel,
                        "kind": "tmp_file",
                        "size_bytes": size,
                        "file_count": 1,
                        "last_modified": iso_mtime,
                        "action": "delete",
                        "reason": f".tmp file older than {grace_days}d grace period",
                    })

    return candidates


# ── Collection: Retention enforcement ──


def collect_retention_jsonl_candidates(
    data_root: Path,
    retention_days: int,
) -> list[DeletionCandidate]:
    """Collect fact_stream day directories with JSONL older than retention window.

    Deletes the entire day directory (screenshots + snapshots.jsonl) if the
    snapshots.jsonl is older than the retention window.
    """
    candidates: list[DeletionCandidate] = []
    cutoff = time.time() - (retention_days * 86400)
    fact_stream_dir = data_root / "fact_stream"
    if not fact_stream_dir.exists():
        return candidates

    for entry in fact_stream_dir.iterdir():
        if not entry.is_dir():
            continue
        # Expect date-named directories like 2026-05-22
        day_name = entry.name
        if len(day_name) != 10 or day_name[4] != "-" or day_name[7] != "-":
            continue

        # Check if the directory has a snapshots.jsonl
        jsonl_path = entry / "snapshots.jsonl"
        if not jsonl_path.exists():
            continue

        try:
            mtime = os.path.getmtime(jsonl_path)
        except OSError:
            continue

        # Active write protection
        if is_within_active_window(mtime):
            candidates.append({
                "path": str(entry),
                "relative": f"fact_stream/{day_name}",
                "kind": "retention_jsonl",
                "size_bytes": 0,
                "file_count": 0,
                "last_modified": iso_from_mtime(mtime),
                "action": "skip-active",
                "reason": "JSONL modified within active write protection window",
            })
            continue

        if mtime < cutoff:
            size, count = dir_size_and_count(entry)
            candidates.append({
                "path": str(entry),
                "relative": f"fact_stream/{day_name}",
                "kind": "retention_jsonl",
                "size_bytes": size,
                "file_count": count,
                "last_modified": iso_from_mtime(mtime),
                "action": "delete",
                "reason": f"Fact stream JSONL older than {retention_days}d retention",
            })

    return candidates


def collect_retention_screen_video_candidates(
    data_root: Path,
    retention_days: int,
) -> list[DeletionCandidate]:
    """Collect screen_memory video day directories older than retention.

    The runtime data contract classifies screen_memory as rolling_7d evidence.
    We therefore delete date buckets under screen_memory/videos older than the
    configured retention window, while preserving anything touched recently.
    """
    candidates: list[DeletionCandidate] = []
    cutoff = time.time() - (retention_days * 86400)
    videos_dir = data_root / "screen_memory" / "videos"
    if not videos_dir.exists():
        return candidates

    for entry in videos_dir.iterdir():
        if not entry.is_dir():
            continue
        day_name = entry.name
        if len(day_name) != 10 or day_name[4] != "-" or day_name[7] != "-":
            continue

        last_modified = dir_last_modified(entry)
        if not last_modified:
            continue

        try:
            latest_mtime = datetime.fromisoformat(last_modified).timestamp()
        except ValueError:
            continue

        if is_within_active_window(latest_mtime):
            candidates.append({
                "path": str(entry),
                "relative": f"screen_memory/videos/{day_name}",
                "kind": "retention_screen_video",
                "size_bytes": 0,
                "file_count": 0,
                "last_modified": last_modified,
                "action": "skip-active",
                "reason": "Video bucket modified within active write protection window",
            })
            continue

        if latest_mtime < cutoff:
            size, count = dir_size_and_count(entry)
            candidates.append({
                "path": str(entry),
                "relative": f"screen_memory/videos/{day_name}",
                "kind": "retention_screen_video",
                "size_bytes": size,
                "file_count": count,
                "last_modified": last_modified,
                "action": "delete",
                "reason": f"Screen memory video bucket older than {retention_days}d retention",
            })

    return candidates


def collect_retention_backup_candidates(
    data_root: Path,
    retention_days: int,
) -> list[DeletionCandidate]:
    """Collect stale screen_memory SQLite backup files older than retention."""
    candidates: list[DeletionCandidate] = []
    cutoff = time.time() - (retention_days * 86400)
    screen_dir = data_root / "screen_memory"
    if not screen_dir.exists():
        return candidates

    for entry in screen_dir.iterdir():
        if not entry.is_file():
            continue
        if not entry.name.startswith("screen_memory.db.bak."):
            continue

        try:
            stat = entry.stat()
        except OSError:
            continue

        iso_mtime = iso_from_mtime(stat.st_mtime)
        if is_within_active_window(stat.st_mtime):
            candidates.append({
                "path": str(entry),
                "relative": f"screen_memory/{entry.name}",
                "kind": "retention_backup",
                "size_bytes": stat.st_size,
                "file_count": 1,
                "last_modified": iso_mtime,
                "action": "skip-active",
                "reason": "Backup file modified within active write protection window",
            })
            continue

        if stat.st_mtime < cutoff:
            candidates.append({
                "path": str(entry),
                "relative": f"screen_memory/{entry.name}",
                "kind": "retention_backup",
                "size_bytes": stat.st_size,
                "file_count": 1,
                "last_modified": iso_mtime,
                "action": "delete",
                "reason": f"Screen memory backup older than {retention_days}d retention",
            })

    return candidates


def collect_retention_log_candidates(
    data_root: Path,
    retention_days: int,
) -> list[DeletionCandidate]:
    """Collect log files older than retention.

    Only targets .log files in the data root itself.
    Never touches sessions/, runs/, core data.
    """
    candidates: list[DeletionCandidate] = []
    cutoff = time.time() - (retention_days * 86400)

    # Scan only top-level .log files (not recursive into protected dirs)
    for entry in data_root.iterdir():
        if not entry.is_file():
            continue
        if not entry.name.endswith(".log"):
            continue

        rel = entry.name

        # Safety: never touch core data
        skip = False
        for prefix in RETENTION_EXCLUDE_PREFIXES:
            if rel.startswith(prefix):
                skip = True
                break
        if skip:
            continue

        try:
            stat = os.stat(entry)
        except OSError:
            continue

        # Active write protection
        if is_within_active_window(stat.st_mtime):
            candidates.append({
                "path": str(entry),
                "relative": rel,
                "kind": "retention_log",
                "size_bytes": stat.st_size,
                "file_count": 1,
                "last_modified": iso_from_mtime(stat.st_mtime),
                "action": "skip-active",
                "reason": "Log modified within active write protection window",
            })
            continue

        if stat.st_mtime < cutoff:
            candidates.append({
                "path": str(entry),
                "relative": rel,
                "kind": "retention_log",
                "size_bytes": stat.st_size,
                "file_count": 1,
                "last_modified": iso_from_mtime(stat.st_mtime),
                "action": "delete",
                "reason": f"Log file older than {retention_days}d retention",
            })

    return candidates


# ── Display ──


def print_section(title: str, candidates: list[DeletionCandidate]) -> int:
    """Print a section of candidates. Returns count of deletable items."""
    deletable = [c for c in candidates if c["action"] == "delete"]
    skipped = [c for c in candidates if c["action"] != "delete"]

    print(f"\n{'=' * 90}")
    print(f"  {title}")
    print(f"{'=' * 90}")

    if deletable:
        print(f"\n  {'RELATIVE PATH':<45} {'SIZE':>10} {'FILES':>7} {'LAST MODIFIED':<26}")
        print(f"  {'-' * 88}")
        for c in deletable:
            count_str = str(c["file_count"]) if c["file_count"] > 0 else "-"
            print(
                f"  {c['relative']:<45} "
                f"{human_size(c['size_bytes']):>10} "
                f"{count_str:>7} "
                f"{c['last_modified']:<26}"
            )
        print(f"  {'-' * 88}")
        total_size = sum(c["size_bytes"] for c in deletable)
        total_files = sum(c["file_count"] for c in deletable)
        print(f"  {'TOTAL':<45} {human_size(total_size):>10} {total_files:>7}")

    if skipped:
        print(f"\n  Skipped ({len(skipped)} items):")
        for c in skipped:
            print(f"    {c['relative']:<45} [{c['action']}] {c['reason']}")

    if not deletable and not skipped:
        print("\n  No items found.")

    return len(deletable)


def print_candidates(
    legacy: list[DeletionCandidate],
    tmp: list[DeletionCandidate],
    retention_jsonl: list[DeletionCandidate],
    retention_screen_video: list[DeletionCandidate],
    retention_backup: list[DeletionCandidate],
    retention_log: list[DeletionCandidate],
    audit: list[DeletionCandidate] | None = None,
) -> None:
    """Print all candidate sections."""
    print("=" * 90)
    print("  COZMIO RUNTIME DATA CLEANUP")
    print("=" * 90)

    total = 0
    total += print_section("LEGACY DIRECTORY CLEANUP", legacy)
    if audit is not None:
        total += print_section("AUDIT-CLASSIFIED EMPTY DIRECTORY CLEANUP", audit)
    total += print_section("TEMP FILE CLEANUP (.tmp)", tmp)
    total += print_section("RETENTION: FACT STREAM JSONL", retention_jsonl)
    total += print_section("RETENTION: SCREEN MEMORY VIDEOS", retention_screen_video)
    total += print_section("RETENTION: SCREEN MEMORY BACKUPS", retention_backup)
    total += print_section("RETENTION: LOG FILES", retention_log)

    print(f"\n{'=' * 90}")
    print(f"  Grand total deletable: {total} item(s)")
    print(f"{'=' * 90}")


# ── Deletion ──


def apply_deletions(
    candidates: list[DeletionCandidate],
    data_root: Path,
    archive_dir: Path,
    dry_run: bool,
) -> int:
    """Delete candidates and write audit log.

    Returns the number of items deleted.
    """
    all_deletable = [
        c for c in candidates if c["action"] == "delete"
    ]
    if not all_deletable:
        print("\nNothing to delete.")
        return 0

    if dry_run:
        print(f"\n[DRY-RUN] Would delete {len(all_deletable)} item(s).")
        for c in all_deletable:
            print(f"  Would delete: {c['relative']} ({human_size(c['size_bytes'])})")
        return 0

    # Ensure archive directory exists
    archive_dir.mkdir(parents=True, exist_ok=True)
    audit_path = archive_dir / "deleted-log-audit.jsonl"

    deleted_count = 0
    ts = datetime.now().isoformat()

    with open(audit_path, "a", encoding="utf-8") as audit_f:
        for c in all_deletable:
            target = Path(c["path"])
            if not target.exists():
                continue

            # Write audit record before deletion
            record: DeletionAuditRecord = {
                "ts": ts,
                "path": c["relative"],
                "kind": c["kind"],
                "size_bytes": c["size_bytes"],
                "last_modified": c["last_modified"],
                "reason": c["reason"],
                "source_audit": "audit_feature_ownership" if c["kind"] == "audit_empty_dir" else "legacy_cleanup",
            }
            audit_f.write(json.dumps(record, ensure_ascii=False) + "\n")

            # Perform deletion
            try:
                if c["kind"] == "tmp_file":
                    # Single file
                    os.remove(target)
                elif c["kind"] in ("legacy_dir", "retention_jsonl", "retention_screen_video"):
                    # Directory tree
                    shutil.rmtree(target)
                elif c["kind"] in ("retention_log", "retention_backup"):
                    # Single file
                    os.remove(target)
                else:
                    # Fallback
                    if target.is_dir():
                        shutil.rmtree(target)
                    else:
                        os.remove(target)
                print(f"  DELETED: {c['relative']} ({human_size(c['size_bytes'])})")
                deleted_count += 1
            except OSError as e:
                print(f"  FAILED:  {c['relative']} - {e}", file=sys.stderr)

    print(f"\nDeleted {deleted_count} item(s).")
    print(f"Audit log: {audit_path}")
    return deleted_count


# ── Summary for dry-run ──


def print_tmp_summary(tmp: list[DeletionCandidate]) -> None:
    """Print a focused summary of .tmp files found."""
    deletable = [c for c in tmp if c["action"] == "delete"]
    active = [c for c in tmp if c["action"] == "skip-active"]
    total_size = sum(c["size_bytes"] for c in deletable)

    print(f"\n.tmp files summary:")
    print(f"  Deletable (older than grace): {len(deletable)} files, {human_size(total_size)}")
    print(f"  Active (recently modified):   {len(active)} files (protected)")
    if deletable:
        # Group by parent directory
        by_dir: dict[str, int] = {}
        for c in deletable:
            parent = str(Path(c["relative"]).parent)
            by_dir[parent] = by_dir.get(parent, 0) + 1
        print(f"  By directory:")
        for d, count in sorted(by_dir.items()):
            print(f"    {d}: {count} files")


# ── Main ──


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Clean up Cozmio runtime data: legacy dirs, temp files, retention."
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
        "--dry-run",
        action="store_true",
        default=True,
        help="Print candidates without deleting (default behavior)",
    )
    parser.add_argument(
        "--apply",
        action="store_true",
        default=False,
        help="Actually delete files/dirs and write audit log",
    )
    parser.add_argument(
        "--archive-dir",
        type=str,
        default=None,
        help="Directory for deletion audit log (default: <data-root>/archive/)",
    )
    parser.add_argument(
        "--clean-tmp",
        action="store_true",
        default=False,
        help="Enable .tmp file cleanup",
    )
    parser.add_argument(
        "--enforce-retention",
        action="store_true",
        default=False,
        help="Enable retention enforcement for fact stream JSONL and logs",
    )
    parser.add_argument(
        "--retention-days",
        type=int,
        default=None,
        help="Override retention window in days (overrides cozmio.json)",
    )

    args = parser.parse_args()

    # --apply overrides --dry-run
    dry_run = not args.apply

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

    # Resolve archive dir
    if args.archive_dir:
        archive_dir = Path(args.archive_dir)
    else:
        archive_dir = data_root / "archive"

    # Load retention config
    retention_config = load_retention_config(data_root)
    if args.retention_days is not None:
        # Override all retention windows with the explicit value
        retention_config["fact_stream_days"] = args.retention_days
        retention_config["temp_files_days"] = args.retention_days
        retention_config["logs_days"] = args.retention_days

    print(f"Data root: {data_root}")
    print(f"Repo root: {repo_root}")
    print(f"Retention config: fact_stream={retention_config['fact_stream_days']}d, "
          f"temp_files={retention_config['temp_files_days']}d, "
          f"logs={retention_config['logs_days']}d")
    print(f"Active write protection: {ACTIVE_WRITE_PROTECTION_HOURS}h")

    # Always collect legacy candidates
    legacy_candidates = collect_legacy_candidates(data_root)

    # Collect audit-classified empty directory candidates
    audit_candidates, blocking_paths = collect_audit_cleanup_candidates(
        data_root, repo_root
    )

    # Conditionally collect tmp candidates
    tmp_candidates: list[DeletionCandidate] = []
    if args.clean_tmp:
        tmp_candidates = collect_tmp_candidates(
            data_root, retention_config["temp_files_days"]
        )

    # Conditionally collect retention candidates
    retention_jsonl_candidates: list[DeletionCandidate] = []
    retention_screen_video_candidates: list[DeletionCandidate] = []
    retention_backup_candidates: list[DeletionCandidate] = []
    retention_log_candidates: list[DeletionCandidate] = []
    if args.enforce_retention:
        retention_jsonl_candidates = collect_retention_jsonl_candidates(
            data_root, retention_config["fact_stream_days"]
        )
        retention_screen_video_candidates = collect_retention_screen_video_candidates(
            data_root, retention_config["fact_stream_days"]
        )
        retention_backup_candidates = collect_retention_backup_candidates(
            data_root, retention_config["fact_stream_days"]
        )
        retention_log_candidates = collect_retention_log_candidates(
            data_root, retention_config["logs_days"]
        )

    # Print candidate list (including audit section)
    print_candidates(
        legacy_candidates,
        tmp_candidates,
        retention_jsonl_candidates,
        retention_screen_video_candidates,
        retention_backup_candidates,
        retention_log_candidates,
        audit=audit_candidates,
    )

    # Print focused .tmp summary if cleaning tmp files
    if args.clean_tmp:
        print_tmp_summary(tmp_candidates)

    # Collect all candidates for unified deletion
    all_candidates = (
        legacy_candidates
        + audit_candidates
        + tmp_candidates
        + retention_jsonl_candidates
        + retention_screen_video_candidates
        + retention_backup_candidates
        + retention_log_candidates
    )

    if dry_run:
        print(f"\n[DRY-RUN] No files were deleted. Use --apply to perform deletion.")
        return 0

    # Pre-check: block --apply if any empty directory has a blocking classification
    if blocking_paths:
        print(f"\n[BLOCKED] Cannot apply cleanup. The following empty directories have")
        print(f"          blocking classifications ({'/'.join(sorted(AUDIT_BLOCKING_CLASSIFICATIONS))}):")
        for bp in sorted(blocking_paths):
            print(f"  BLOCKED: {bp}")
        print(f"\nResolve these classifications before running --apply.")
        return 1

    # Apply mode
    print("\nApplying deletion...")
    deleted = apply_deletions(all_candidates, data_root, archive_dir, dry_run)

    if deleted > 0:
        print("\nRe-run with --dry-run to confirm all targets are gone.")

    return 0


if __name__ == "__main__":
    sys.exit(main())
