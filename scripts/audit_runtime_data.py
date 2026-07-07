"""Runtime data audit script for Cozmio.

Reports:
- Root config existence and schema sections
- Config fragments outside root
- Legacy directories
- Legacy config.json status
- Production Config::load() call locations
- Empty directories
- .tmp files
- Retention violations
- Sessions/run directory status
- Current data roots

Exit code 0 on success, 1 on error.
"""

import argparse
import json
import os
import re
import sys
from collections import defaultdict
from datetime import datetime, timedelta
from pathlib import Path
from typing import Any, TypedDict

# ── Constants ──

LEGACY_DIRS = [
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

CORE_DATA_PATHS = [
    "screen_memory.db",
    "world/current.md",
    "world/days",
    "world/sessions",
    "sessions",
    "cozmio.json",
    "memory/*.md",
]

CONFIG_FRAGMENTS = [
    "capabilities/roots.json",
    "cozmio/api_endpoint",
    "cozmio/api_token",
    "cache/ocr/daemon_owner.json",
    "runtime_state.json",
]

ROOT_CONFIG_SECTIONS = [
    "schema_version",
    "roots",
    "models",
    "agents",
    "screen",
    "ocr",
    "world",
    "memory",
    "sessions",
    "retention",
    "logging",
    "tools",
]

# Directories to exclude when searching for Config::load() in production code.
CONFIG_CALL_EXCLUDE_DIRS = [
    "tests",
    "target",
]

# Files to exclude when searching for Config::load() in production code.
CONFIG_CALL_EXCLUDE_FILES = [
    "migrate.rs",
]


# ── Types ──

class RootConfigReport(TypedDict):
    exists: bool
    path: str
    schema_version: str | None
    sections_present: list[str]
    sections_missing: list[str]
    raw_keys: list[str]


class ConfigFragment(TypedDict):
    path: str
    relative: str
    size_bytes: int
    last_modified: str


class LegacyDir(TypedDict):
    path: str
    relative: str
    file_count: int
    total_size_bytes: int
    total_size_human: str


class LegacyConfigReport(TypedDict):
    exists: bool
    path: str | None
    size_bytes: int
    last_modified: str | None
    classification: str  # "compatibility_input" | "migrated_artifact" | "absent"


class ProductionConfigCall(TypedDict):
    file: str
    line_number: int
    line_content: str


class ProductionConfigCallsReport(TypedDict):
    call_count: int
    calls: list[ProductionConfigCall]
    note: str


class EmptyDir(TypedDict):
    path: str
    relative: str


class TmpFilesReport(TypedDict):
    count: int
    total_size_bytes: int
    total_size_human: str
    files: list[dict[str, Any]]


class RetentionViolation(TypedDict):
    path: str
    relative: str
    age_days: int
    size_bytes: int
    category: str


class SessionsStatus(TypedDict):
    sessions_dir_exists: bool
    sessions_dir_path: str | None
    run_count: int
    runs: list[dict[str, Any]]


class AuditReport(TypedDict):
    audit_timestamp: str
    data_root: str
    root_config: RootConfigReport
    config_fragments: list[ConfigFragment]
    legacy_dirs: list[LegacyDir]
    legacy_config: LegacyConfigReport
    production_config_calls: ProductionConfigCallsReport
    empty_dirs: list[EmptyDir]
    tmp_files: TmpFilesReport
    retention_violations: list[RetentionViolation]
    sessions_status: SessionsStatus
    data_roots: dict[str, str]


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


# ── Audit functions ──

def audit_root_config(data_root: Path) -> RootConfigReport:
    config_path = data_root / "cozmio.json"
    report: RootConfigReport = {
        "exists": False,
        "path": str(config_path),
        "schema_version": None,
        "sections_present": [],
        "sections_missing": [],
        "raw_keys": [],
    }

    if not config_path.exists():
        report["sections_missing"] = list(ROOT_CONFIG_SECTIONS)
        return report

    report["exists"] = True

    try:
        with open(config_path, "r", encoding="utf-8") as f:
            config = json.load(f)
    except (json.JSONDecodeError, OSError):
        report["sections_missing"] = list(ROOT_CONFIG_SECTIONS)
        return report

    if isinstance(config, dict):
        report["raw_keys"] = sorted(config.keys())
        report["schema_version"] = config.get("schema_version")

    for section in ROOT_CONFIG_SECTIONS:
        if section in config:
            report["sections_present"].append(section)
        else:
            report["sections_missing"].append(section)

    return report


def audit_config_fragments(data_root: Path) -> list[ConfigFragment]:
    fragments: list[ConfigFragment] = []
    for frag_rel in CONFIG_FRAGMENTS:
        frag_path = data_root / frag_rel
        if frag_path.exists():
            try:
                stat = frag_path.stat()
                mtime = datetime.fromtimestamp(stat.st_mtime).isoformat()
                size = stat.st_size
            except OSError:
                mtime = ""
                size = 0
            fragments.append({
                "path": str(frag_path),
                "relative": frag_rel,
                "size_bytes": size,
                "last_modified": mtime,
            })
    return fragments


def audit_legacy_dirs(data_root: Path) -> list[LegacyDir]:
    legacy: list[LegacyDir] = []
    for legacy_rel in LEGACY_DIRS:
        legacy_path = data_root / legacy_rel
        if legacy_path.exists() and legacy_path.is_dir():
            total, count = dir_size_and_count(legacy_path)
            legacy.append({
                "path": str(legacy_path),
                "relative": legacy_rel,
                "file_count": count,
                "total_size_bytes": total,
                "total_size_human": human_size(total),
            })
    return legacy


def audit_legacy_config(data_root: Path) -> LegacyConfigReport:
    """Check for legacy config.json in the data root."""
    legacy_path = data_root / "config.json"
    report: LegacyConfigReport = {
        "exists": False,
        "path": None,
        "size_bytes": 0,
        "last_modified": None,
        "classification": "absent",
    }

    if not legacy_path.exists():
        return report

    report["exists"] = True
    report["path"] = str(legacy_path)

    try:
        stat = legacy_path.stat()
        report["size_bytes"] = stat.st_size
        report["last_modified"] = datetime.fromtimestamp(stat.st_mtime).isoformat()
    except OSError:
        pass

    # Classify: if cozmio.json exists, config.json is a migrated artifact.
    # If cozmio.json does not exist, config.json is still the compatibility input.
    cozmio_path = data_root / "cozmio.json"
    if cozmio_path.exists():
        report["classification"] = "migrated_artifact"
    else:
        report["classification"] = "compatibility_input"

    return report


def audit_production_config_calls(src_root: Path) -> ProductionConfigCallsReport:
    """Search for Config::load() calls in production code (excluding tests and migrate.rs)."""
    calls: list[ProductionConfigCall] = []
    pattern = re.compile(r"Config::load\(\)")

    if not src_root.exists():
        return {
            "call_count": 0,
            "calls": [],
            "note": f"Source root not found: {src_root}",
        }

    for dirpath, dirnames, filenames in os.walk(src_root):
        # Exclude test directories and target
        dirnames[:] = [
            d for d in dirnames
            if d not in CONFIG_CALL_EXCLUDE_DIRS
        ]

        for fname in filenames:
            if not fname.endswith(".rs"):
                continue
            if fname in CONFIG_CALL_EXCLUDE_FILES:
                continue

            fpath = os.path.join(dirpath, fname)
            try:
                with open(fpath, "r", encoding="utf-8", errors="replace") as f:
                    for line_number, line in enumerate(f, start=1):
                        if pattern.search(line):
                            rel = os.path.relpath(fpath, src_root).replace("\\", "/")
                            calls.append({
                                "file": rel,
                                "line_number": line_number,
                                "line_content": line.rstrip(),
                            })
            except OSError:
                pass

    return {
        "call_count": len(calls),
        "calls": calls,
        "note": "Informational only — does not cause audit failure. Excludes tests/ and migrate.rs.",
    }


def audit_empty_dirs(data_root: Path) -> list[EmptyDir]:
    empty: list[EmptyDir] = []
    for dirpath, dirnames, filenames in os.walk(data_root):
        # Skip .git
        if ".git" in dirnames:
            dirnames.remove(".git")

        if not dirnames and not filenames:
            rel = os.path.relpath(dirpath, data_root).replace("\\", "/")
            if rel == ".":
                continue
            empty.append({
                "path": str(dirpath),
                "relative": rel,
            })
    return empty


def audit_tmp_files(data_root: Path) -> TmpFilesReport:
    tmp_files: list[dict[str, Any]] = []
    total_size = 0

    for dirpath, dirnames, filenames in os.walk(data_root):
        if ".git" in dirnames:
            dirnames.remove(".git")

        for fname in filenames:
            if fname.endswith(".tmp"):
                fpath = os.path.join(dirpath, fname)
                try:
                    size = os.path.getsize(fpath)
                    mtime = datetime.fromtimestamp(os.path.getmtime(fpath)).isoformat()
                except OSError:
                    size = 0
                    mtime = ""

                rel = os.path.relpath(fpath, data_root).replace("\\", "/")
                tmp_files.append({
                    "path": str(fpath),
                    "relative": rel,
                    "size_bytes": size,
                    "size_human": human_size(size),
                    "last_modified": mtime,
                })
                total_size += size

    return {
        "count": len(tmp_files),
        "total_size_bytes": total_size,
        "total_size_human": human_size(total_size),
        "files": tmp_files,
    }


def audit_retention_violations(
    data_root: Path,
    retention_days: int,
) -> list[RetentionViolation]:
    cutoff = datetime.now() - timedelta(days=retention_days)
    violations: list[RetentionViolation] = []

    for dirpath, dirnames, filenames in os.walk(data_root):
        if ".git" in dirnames:
            dirnames.remove(".git")

        rel_dir = os.path.relpath(dirpath, data_root).replace("\\", "/")

        # Only check files in log/trace/media directories
        is_relevant = any(
            rel_dir.startswith(prefix)
            for prefix in (
                "fact_stream",
                "screen_memory/videos",
                "traces",
                "trace-ledger",
                "memory/recall_traces",
                "memory/curator_runs",
                "memory/runs",
                "memory/packets",
                "event-log",
                "recovery",
                "cozmio.log",
            )
        )

        if not is_relevant and rel_dir != "":
            continue

        for fname in filenames:
            fpath = os.path.join(dirpath, fname)
            try:
                mtime = datetime.fromtimestamp(os.path.getmtime(fpath))
                size = os.path.getsize(fpath)
            except OSError:
                continue

            if mtime < cutoff:
                age = (datetime.now() - mtime).days
                rel = os.path.relpath(fpath, data_root).replace("\\", "/")
                violations.append({
                    "path": str(fpath),
                    "relative": rel,
                    "age_days": age,
                    "size_bytes": size,
                    "category": "log" if rel_dir.startswith(("traces", "trace-ledger", "event-log", "memory/")) else "media",
                })

    return violations


def audit_sessions_status(data_root: Path) -> SessionsStatus:
    sessions_dir = data_root / "sessions"
    report: SessionsStatus = {
        "sessions_dir_exists": sessions_dir.exists(),
        "sessions_dir_path": str(sessions_dir) if sessions_dir.exists() else None,
        "run_count": 0,
        "runs": [],
    }

    if not sessions_dir.exists() or not sessions_dir.is_dir():
        return report

    runs: list[dict[str, Any]] = []
    for entry in sorted(sessions_dir.iterdir()):
        if entry.is_dir():
            try:
                stat = entry.stat()
                mtime = datetime.fromtimestamp(stat.st_mtime).isoformat()
            except OSError:
                mtime = ""

            file_count = sum(1 for _ in entry.iterdir() if _.is_file())
            runs.append({
                "name": entry.name,
                "path": str(entry),
                "last_modified": mtime,
                "file_count": file_count,
            })

    report["run_count"] = len(runs)
    report["runs"] = runs
    return report


def audit_data_roots(data_root: Path) -> dict[str, str]:
    """Report current data root paths."""
    roots: dict[str, str] = {
        "data_root": str(data_root),
    }

    # Check common sub-paths
    sub_paths = [
        "memory",
        "world",
        "screen_memory",
        "sessions",
        "fact_stream",
        "traces",
        "recall_agent",
        "memory_curator",
        "cache/ocr",
        "capabilities",
    ]

    for sub in sub_paths:
        p = data_root / sub
        if p.exists():
            roots[sub] = str(p)

    return roots


# ── Report generation ──

def generate_markdown_report(report: AuditReport) -> str:
    """Generate a markdown report from the audit data."""
    lines: list[str] = []
    ts = report["audit_timestamp"]

    lines.append(f"# Runtime Data Audit Report")
    lines.append(f"")
    lines.append(f"**Date:** {ts}")
    lines.append(f"**Data Root:** `{report['data_root']}`")
    lines.append("")

    # Root config
    rc = report["root_config"]
    lines.append("## Root Config (`cozmio.json`)")
    lines.append("")
    if rc["exists"]:
        lines.append(f"- **Status:** EXISTS")
        lines.append(f"- **Schema Version:** {rc['schema_version'] or 'not set'}")
        lines.append(f"- **Top-level Keys:** {', '.join(rc['raw_keys']) if rc['raw_keys'] else '(none)'}")
    else:
        lines.append(f"- **Status:** MISSING (FAIL)")
    lines.append(f"- **Sections Present:** {', '.join(rc['sections_present']) if rc['sections_present'] else '(none)'}")
    lines.append(f"- **Sections Missing:** {', '.join(rc['sections_missing']) if rc['sections_missing'] else '(none)'}")
    lines.append("")

    # Legacy config
    lc = report["legacy_config"]
    lines.append("## Legacy Config (`config.json`)")
    lines.append("")
    if lc["exists"]:
        lines.append(f"- **Status:** EXISTS")
        lines.append(f"- **Path:** `{lc['path']}`")
        lines.append(f"- **Size:** {human_size(lc['size_bytes'])}")
        lines.append(f"- **Last Modified:** {lc['last_modified'] or 'unknown'}")
        lines.append(f"- **Classification:** `{lc['classification']}`")
    else:
        lines.append(f"- **Status:** ABSENT")
    lines.append("")

    # Production Config::load() calls
    pcc = report["production_config_calls"]
    lines.append("## Production `Config::load()` Calls")
    lines.append("")
    lines.append(f"- **Count:** {pcc['call_count']}")
    if pcc["note"]:
        lines.append(f"- **Note:** {pcc['note']}")
    if pcc["calls"]:
        lines.append("")
        lines.append("| File | Line | Content |")
        lines.append("|------|------|---------|")
        for c in pcc["calls"]:
            content_preview = c["line_content"].strip()[:80]
            lines.append(f"| `{c['file']}` | {c['line_number']} | `{content_preview}` |")
    lines.append("")

    # Config fragments
    frags = report["config_fragments"]
    lines.append("## Config Fragments Outside Root")
    lines.append("")
    if frags:
        lines.append("| Fragment | Size | Last Modified |")
        lines.append("|----------|------|---------------|")
        for f in frags:
            lines.append(f"| `{f['relative']}` | {human_size(f['size_bytes'])} | {f['last_modified']} |")
    else:
        lines.append("None found.")
    lines.append("")

    # Legacy dirs
    legacy = report["legacy_dirs"]
    lines.append("## Legacy Directories")
    lines.append("")
    if legacy:
        lines.append("| Directory | Files | Size |")
        lines.append("|-----------|-------|------|")
        for d in legacy:
            lines.append(f"| `{d['relative']}` | {d['file_count']} | {d['total_size_human']} |")
    else:
        lines.append("None found.")
    lines.append("")

    # Empty dirs
    empty = report["empty_dirs"]
    lines.append("## Empty Directories")
    lines.append("")
    if empty:
        for d in empty:
            lines.append(f"- `{d['relative']}`")
    else:
        lines.append("None found.")
    lines.append("")

    # .tmp files
    tmp = report["tmp_files"]
    lines.append("## .tmp Files")
    lines.append("")
    lines.append(f"- **Count:** {tmp['count']}")
    lines.append(f"- **Total Size:** {tmp['total_size_human']}")
    if tmp["files"]:
        lines.append("")
        lines.append("| File | Size | Last Modified |")
        lines.append("|------|------|---------------|")
        for f in tmp["files"][:20]:  # Limit to 20 for readability
            lines.append(f"| `{f['relative']}` | {f['size_human']} | {f['last_modified']} |")
        if len(tmp["files"]) > 20:
            lines.append(f"| ... and {len(tmp['files']) - 20} more | | |")
    lines.append("")

    # Retention violations
    violations = report["retention_violations"]
    lines.append("## Retention Violations")
    lines.append("")
    if violations:
        lines.append(f"- **Total:** {len(violations)} files past retention")
        lines.append("")
        lines.append("| File | Age (days) | Size | Category |")
        lines.append("|------|------------|------|----------|")
        for v in violations[:30]:  # Limit for readability
            lines.append(f"| `{v['relative']}` | {v['age_days']} | {human_size(v['size_bytes'])} | {v['category']} |")
        if len(violations) > 30:
            lines.append(f"| ... and {len(violations) - 30} more | | | |")
    else:
        lines.append("No retention violations found.")
    lines.append("")

    # Sessions status
    ss = report["sessions_status"]
    lines.append("## Sessions Status")
    lines.append("")
    lines.append(f"- **Sessions dir exists:** {ss['sessions_dir_exists']}")
    if ss["sessions_dir_path"]:
        lines.append(f"- **Path:** `{ss['sessions_dir_path']}`")
    lines.append(f"- **Run count:** {ss['run_count']}")
    if ss["runs"]:
        lines.append("")
        lines.append("| Run | Files | Last Modified |")
        lines.append("|-----|-------|---------------|")
        for r in ss["runs"]:
            lines.append(f"| `{r['name']}` | {r['file_count']} | {r['last_modified']} |")
    lines.append("")

    # Data roots
    roots = report["data_roots"]
    lines.append("## Data Roots")
    lines.append("")
    for key, val in sorted(roots.items()):
        lines.append(f"- **{key}:** `{val}`")
    lines.append("")

    return "\n".join(lines)


# ── Main ──

def main() -> int:
    parser = argparse.ArgumentParser(
        description="Audit Cozmio runtime data directory."
    )
    parser.add_argument(
        "--data-root",
        type=str,
        default=None,
        help="Path to data root (default: %%LOCALAPPDATA%%/cozmio)",
    )
    parser.add_argument(
        "--report-dir",
        type=str,
        default=None,
        help="Directory to write markdown report (default: no report file)",
    )
    parser.add_argument(
        "--retention-days",
        type=int,
        default=30,
        help="Retention period in days (default: 30)",
    )
    parser.add_argument(
        "--src-root",
        type=str,
        default=None,
        help="Path to cozmio/src-tauri/src for Config::load() scan (default: auto-detect)",
    )

    args = parser.parse_args()

    # Resolve data root
    if args.data_root:
        data_root = Path(args.data_root)
    else:
        local_app_data = os.environ.get("LOCALAPPDATA", "")
        if not local_app_data:
            print("ERROR: LOCALAPPDATA not set and --data-root not provided", file=sys.stderr)
            return 1
        data_root = Path(local_app_data) / "cozmio"

    if not data_root.exists():
        print(f"ERROR: Data root does not exist: {data_root}", file=sys.stderr)
        return 1

    # Resolve src root for Config::load() scan
    if args.src_root:
        src_root = Path(args.src_root)
    else:
        # Try to auto-detect: script is in cozmio/scripts/, src is in cozmio/cozmio/src-tauri/src/
        script_dir = Path(__file__).resolve().parent
        repo_root = script_dir.parent
        src_root = repo_root / "cozmio" / "src-tauri" / "src"

    # Run audits
    root_config = audit_root_config(data_root)
    report: AuditReport = {
        "audit_timestamp": datetime.now().isoformat(),
        "data_root": str(data_root),
        "root_config": root_config,
        "config_fragments": audit_config_fragments(data_root),
        "legacy_dirs": audit_legacy_dirs(data_root),
        "legacy_config": audit_legacy_config(data_root),
        "production_config_calls": audit_production_config_calls(src_root),
        "empty_dirs": audit_empty_dirs(data_root),
        "tmp_files": audit_tmp_files(data_root),
        "retention_violations": audit_retention_violations(data_root, args.retention_days),
        "sessions_status": audit_sessions_status(data_root),
        "data_roots": audit_data_roots(data_root),
    }

    # Output JSON to stdout
    print(json.dumps(report, indent=2, ensure_ascii=False))

    # Write markdown report if requested
    if args.report_dir:
        report_dir = Path(args.report_dir)
        report_dir.mkdir(parents=True, exist_ok=True)
        date_str = datetime.now().strftime("%Y-%m-%d")
        report_path = report_dir / f"{date_str}-runtime-data-audit.md"
        md_content = generate_markdown_report(report)
        with open(report_path, "w", encoding="utf-8") as f:
            f.write(md_content)
        print(f"\nMarkdown report written to: {report_path}", file=sys.stderr)

    # ── Failure conditions ──
    # Fail if cozmio.json does not exist
    if not root_config["exists"]:
        print("\nFAIL: cozmio.json does not exist", file=sys.stderr)
        return 1

    # Fail if required sections are missing
    if root_config["sections_missing"]:
        missing = ", ".join(root_config["sections_missing"])
        print(f"\nFAIL: cozmio.json missing required sections: {missing}", file=sys.stderr)
        return 1

    return 0


if __name__ == "__main__":
    sys.exit(main())
