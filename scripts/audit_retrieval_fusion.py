"""Audit script for retrieval fusion pipeline health.

Reads:
  <data-root>/memory/vector/index.sqlite  -- vector DB for coverage stats
  <data-root>/memory/vector/model_status.json -- vector provider/model status
  verification/retrieval_fusion_output/report.json -- eval output (if exists)
  scripts/audit_world.py -- world quality audit (invoked or output read)
  scripts/audit_vector.py -- vector health audit (invoked or output read)

Reports:
  1. Vector index coverage -- row counts in memory_vectors and raw_world_vectors
  2. Query eval pass/fail -- from eval_retrieval_fusion.py output
  3. Grep-only wins -- cases where grep-only matched but fusion didn't improve
  4. Vector-only wins -- cases where vector-only found something grep missed
  5. Fusion wins -- cases where fusion beat both grep-only and vector-only
  6. Fusion regressions -- cases where fusion missed something grep-only found
  7. Fallback cases -- cases where vector was unavailable and fusion fell back to grep
  8. Latency -- not measurable in this script, report as "N/A (eval only)"

FAIL conditions:
  - Vector index is unhealthy AND grep fallback is not verified
  - OCR/world quality audit is red (audit_world.py exits 1)
  - Fusion regressions > 0 (from eval report)

Exit code:
  0 = all checks pass
  1 = critical failure
"""

import argparse
import json
import os
import sqlite3
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path


VECTOR_TABLES = ["memory_vectors", "raw_world_vectors"]


def repo_root_from_script(script_dir: Path) -> Path:
    return script_dir.parent


def recall_runtime_uses_retrieval_fusion(repo_root: Path):
    """Check whether production Recall runtime actually calls retrieval fusion."""
    source_root = repo_root / "cozmio" / "src-tauri" / "src" / "recall_agent"
    if not source_root.exists():
        return None, f"Recall source root not found at {source_root}"

    hits = []
    for path in source_root.rglob("*.rs"):
        if "retrieval_fusion" in path.parts:
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as e:
            return None, f"Failed to read {path}: {e}"
        if "run_retrieval_fusion(" in text:
            hits.append(path)

    return len(hits) > 0, hits


def parse_args():
    parser = argparse.ArgumentParser(description="Audit retrieval fusion pipeline health")
    parser.add_argument(
        "--data-root",
        default=str(Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"),
        help="Path to cozmio data root (default: %%LOCALAPPDATA%%/cozmio)",
    )
    parser.add_argument(
        "--eval-report",
        default=None,
        help="Path to eval report JSON (default: auto-detect from verification/retrieval_fusion_output/report.json)",
    )
    parser.add_argument(
        "--skip-world-audit",
        action="store_true",
        help="Skip running audit_world.py (use if already run separately)",
    )
    parser.add_argument(
        "--completion-mode",
        action="store_true",
        help="Run completion gates: world audit plus fresh OCR quality audit; rejects skip-world-audit",
    )
    parser.add_argument(
        "--skip-vector-audit",
        action="store_true",
        help="Skip running audit_vector.py (use if already run separately)",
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


def get_row_count(conn, table_name):
    """Get row count for a table."""
    try:
        cur = conn.cursor()
        cur.execute(f"SELECT COUNT(*) FROM {table_name}")
        return cur.fetchone()[0]
    except Exception:
        return None


def table_exists(conn, table_name):
    """Check if a table exists in the database."""
    cur = conn.cursor()
    cur.execute(
        "SELECT name FROM sqlite_master WHERE type='table' AND name=?",
        (table_name,),
    )
    return cur.fetchone() is not None


def check_vector_available(db_path):
    """Check if vector DB exists and has usable data."""
    if not db_path.exists():
        return False
    try:
        conn = sqlite3.connect(str(db_path))
        cur = conn.cursor()
        cur.execute("SELECT name FROM sqlite_master WHERE type='table'")
        tables = {row[0] for row in cur.fetchall()}
        for table in VECTOR_TABLES:
            if table in tables:
                try:
                    cur.execute(f"SELECT COUNT(*) FROM {table}")
                    count = cur.fetchone()[0]
                    if count > 0:
                        conn.close()
                        return True
                except Exception:
                    pass
        conn.close()
        return False
    except (sqlite3.Error, OSError):
        return False


def load_eval_report(eval_path):
    """Load eval report JSON if it exists."""
    if not eval_path.exists():
        return None, "Eval report not found"
    try:
        with open(eval_path, "r", encoding="utf-8") as f:
            data = json.load(f)
        return data, None
    except (json.JSONDecodeError, OSError) as e:
        return None, f"Failed to read eval report: {e}"


def run_sub_audit(script_path, data_root, label, extra_args=None):
    """Run a sub-audit script and capture its output and exit code."""
    if not script_path.exists():
        return None, f"{label} script not found at {script_path}"

    try:
        cmd = [sys.executable, str(script_path), "--data-root", str(data_root)]
        if extra_args:
            cmd.extend(extra_args)
        result = subprocess.run(
            cmd,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=120,
        )
        return {
            "exit_code": result.returncode,
            "stdout": result.stdout,
            "stderr": result.stderr,
            "passed": result.returncode == 0,
        }, None
    except subprocess.TimeoutExpired:
        return None, f"{label} timed out after 120s"
    except Exception as e:
        return None, f"Failed to run {label}: {e}"


def find_eval_report(data_root, explicit_path):
    """Find the eval report JSON file."""
    if explicit_path:
        p = Path(explicit_path)
        if p.exists():
            return p
        return None

    # Try standard locations
    script_dir = Path(__file__).resolve().parent
    candidates = [
        script_dir.parent / "verification" / "retrieval_fusion_output" / "report.json",
        data_root / "verification" / "retrieval_fusion_output" / "report.json",
        Path("verification/retrieval_fusion_output/report.json"),
    ]
    for c in candidates:
        if c.exists():
            return c
    return None


def main():
    args = parse_args()
    data_root = Path(args.data_root)

    if args.completion_mode and args.skip_world_audit:
        print("[ERROR] --completion-mode rejects --skip-world-audit", file=sys.stderr)
        return 1

    if not data_root.exists():
        print(f"[ERROR] Data root does not exist: {data_root}", file=sys.stderr)
        return 2

    vector_dir = data_root / "memory" / "vector"
    db_path = vector_dir / "index.sqlite"
    model_status_path = vector_dir / "model_status.json"
    script_dir = Path(__file__).resolve().parent
    repo_root = repo_root_from_script(script_dir)

    critical_failures = []
    warnings = []

    print("=" * 80)
    print("  Cozmio Retrieval Fusion Audit Report")
    print(f"  Data root: {data_root}")
    print(f"  Run time: {datetime.now(timezone.utc).isoformat()}")
    print(f"  Completion mode: {args.completion_mode}")
    print("=" * 80)

    # ── 1. Vector Index Coverage ──
    print("\n## 1. Vector Index Coverage")
    vector_available = False
    if db_path.exists():
        try:
            db_size = db_path.stat().st_size
        except OSError:
            db_size = 0
        print(f"  Path: {db_path}")
        print(f"  Size: {human_size(db_size)}")
        print(f"  Mtime: {file_mtime_iso(db_path)}")

        try:
            conn = sqlite3.connect(str(db_path))
            for tname in VECTOR_TABLES:
                if table_exists(conn, tname):
                    count = get_row_count(conn, tname)
                    print(f"  {tname}: {count} rows")
                else:
                    print(f"  {tname}: (table does not exist)")
            conn.close()
            vector_available = check_vector_available(db_path)
        except Exception as e:
            print(f"  [WARN] Could not read vector DB: {e}")
            warnings.append(f"Vector DB read error: {e}")
    else:
        print(f"  Path: {db_path}")
        print("  Status: NOT FOUND")
        print("  Vector index is UNAVAILABLE")

    # Load model status
    model_status = None
    if model_status_path.exists():
        try:
            with open(model_status_path, "r", encoding="utf-8") as f:
                model_status = json.load(f)
            print(f"\n  Model status:")
            print(f"    Provider: {model_status.get('provider', '<unknown>')}")
            print(f"    Model: {model_status.get('model', '<unknown>')}")
            print(f"    Dimension: {model_status.get('dimension', '<unknown>')}")
            print(f"    Available: {model_status.get('available', '<unknown>')}")
            print(f"    Compiled: {model_status.get('compiled', '<unknown>')}")
        except (json.JSONDecodeError, OSError) as e:
            print(f"  [WARN] Could not read model_status.json: {e}")
    else:
        print(f"\n  model_status.json: NOT FOUND")

    # ── 2. Query Eval Pass/Fail ──
    print("\n## 2. Query Eval (eval_retrieval_fusion.py)")
    eval_path = find_eval_report(data_root, args.eval_report)
    eval_report = None
    eval_err = None

    if eval_path:
        print(f"  Report path: {eval_path}")
        print(f"  Report mtime: {file_mtime_iso(eval_path)}")
        eval_report, eval_err = load_eval_report(eval_path)
        if eval_err:
            print(f"  [WARN] {eval_err}")
            warnings.append(eval_err)
    else:
        print("  Eval report: NOT FOUND")
        print("  Run: python scripts/eval_retrieval_fusion.py --data-root <path>")
        warnings.append("Eval report not found -- cannot assess fusion quality")

    if eval_report:
        total_cases = eval_report.get("total_cases", 0)
        vec_available_in_eval = eval_report.get("vector_available", False)
        metrics = eval_report.get("metrics", {})
        summary = metrics.get("summary", {})

        print(f"\n  Total cases: {total_cases}")
        print(f"  Vector available in eval: {vec_available_in_eval}")
        print(f"  Run time: {eval_report.get('run_time', 'N/A')}")

        # Per-mode metrics
        print(f"\n  Per-mode metrics:")
        for mode in ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]:
            m = metrics.get(mode, {})
            print(
                f"    {mode:20s}  Recall@5={m.get('recall_at_5', 0):.2f}  "
                f"MRR@10={m.get('mrr_at_10', 0):.3f}  "
                f"Matched={m.get('matched_count', 0)}/{total_cases}"
            )

        # Win/loss counts
        grep_wins = summary.get("grep_only_wins", 0)
        vector_wins = summary.get("vector_only_wins", 0)
        fusion_wins = summary.get("fusion_wins", 0)
        fusion_regressions = summary.get("fusion_regressions", 0)

        print(f"\n  Win/Loss Analysis:")
        print(f"    Grep-only wins:           {grep_wins}")
        print(f"    Vector-only wins:         {vector_wins}")
        print(f"    Fusion wins:              {fusion_wins}")
        print(f"    Fusion regressions:       {fusion_regressions}")

    # ── 3. Grep-Only Wins ──
    print("\n## 3. Grep-Only Wins")
    if eval_report:
        grep_wins = summary.get("grep_only_wins", 0)
        print(f"  Cases where grep-only matched: {grep_wins}")
        # Find specific cases where grep matched but fusion didn't improve
        grep_only_win_cases = []
        for case in eval_report.get("cases", []):
            case_id = case.get("id", "?")
            grep_matched = case.get("grep_only", {}).get("matched", False)
            fusion_matched = case.get("fusion_rrf", {}).get("matched", False)
            vec_matched = case.get("vector_only", {}).get("matched", False)
            if grep_matched and fusion_matched and not vec_matched:
                # grep won, fusion also matched (carried by grep), vector missed
                grep_only_win_cases.append(case_id)
        print(f"  Cases where grep carried fusion (vector missed): {len(grep_only_win_cases)}")
        if grep_only_win_cases:
            for cid in grep_only_win_cases[:5]:
                print(f"    {cid}")
            if len(grep_only_win_cases) > 5:
                print(f"    ... and {len(grep_only_win_cases) - 5} more")
    else:
        print("  N/A (no eval report)")

    # ── 4. Vector-Only Wins ──
    print("\n## 4. Vector-Only Wins")
    if eval_report:
        vector_wins = summary.get("vector_only_wins", 0)
        print(f"  Cases where vector-only found something grep missed: {vector_wins}")
        if vector_wins > 0:
            for case in eval_report.get("cases", []):
                case_id = case.get("id", "?")
                grep_matched = case.get("grep_only", {}).get("matched", False)
                vec_matched = case.get("vector_only", {}).get("matched", False)
                if vec_matched and not grep_matched:
                    print(f"    {case_id}: vector found what grep missed")
    else:
        print("  N/A (no eval report)")

    # ── 5. Fusion Wins ──
    print("\n## 5. Fusion Wins")
    if eval_report:
        fusion_wins_count = summary.get("fusion_wins", 0)
        print(f"  Cases where fusion beat both grep-only and vector-only: {fusion_wins_count}")
        if fusion_wins_count > 0:
            for case in eval_report.get("cases", []):
                case_id = case.get("id", "?")
                grep_matched = case.get("grep_only", {}).get("matched", False)
                vec_matched = case.get("vector_only", {}).get("matched", False)
                fusion_matched = case.get("fusion_rrf", {}).get("matched", False)
                if fusion_matched and not grep_matched:
                    print(f"    {case_id}: fusion found what grep missed")
    else:
        print("  N/A (no eval report)")

    # ── 6. Fusion Regressions ──
    print("\n## 6. Fusion Regressions")
    if eval_report:
        fusion_reg = summary.get("fusion_regressions", 0)
        print(f"  Cases where fusion missed something grep-only found: {fusion_reg}")
        if fusion_reg > 0:
            critical_failures.append(
                f"Fusion regressed on {fusion_reg} case(s) compared to grep-only"
            )
            for case in eval_report.get("cases", []):
                case_id = case.get("id", "?")
                grep_matched = case.get("grep_only", {}).get("matched", False)
                fusion_matched = case.get("fusion_rrf", {}).get("matched", False)
                if grep_matched and not fusion_matched:
                    print(f"    [REGRESSION] {case_id}: grep matched but fusion missed")
                    print(f"      Grep path: {case.get('grep_only', {}).get('matched_path', 'N/A')}")
                    print(f"      Grep detail: {case.get('grep_only', {}).get('detail', 'N/A')}")
        else:
            print("  No fusion regressions detected.")
    else:
        print("  N/A (no eval report)")

    # ── 7. Fallback Cases ──
    print("\n## 7. Fallback Cases")
    if eval_report:
        vec_available_in_eval = eval_report.get("vector_available", False)
        if not vec_available_in_eval:
            total = eval_report.get("total_cases", 0)
            print(f"  Vector was UNAVAILABLE during eval -- all {total} cases fell back to grep/temporal")
            fallback_cases = []
            for case in eval_report.get("cases", []):
                case_id = case.get("id", "?")
                fusion_matched = case.get("fusion_rrf", {}).get("matched", False)
                candidate_sources = case.get("fusion_rrf", {}).get("candidate_sources", {})
                # Check if fusion relied only on lexical+temporal (no dense)
                only_lexical_temporal = True
                for sources in candidate_sources.values():
                    if "dense" in sources:
                        only_lexical_temporal = False
                        break
                if only_lexical_temporal:
                    fallback_cases.append(case_id)
            print(f"  Cases using grep+temporal only (no dense vectors): {len(fallback_cases)}")
        else:
            # Check per-case if vector contributed
            fallback_count = 0
            for case in eval_report.get("cases", []):
                candidate_sources = case.get("fusion_rrf", {}).get("candidate_sources", {})
                has_dense = any("dense" in sources for sources in candidate_sources.values())
                if not has_dense:
                    fallback_count += 1
            if fallback_count > 0:
                total = eval_report.get("total_cases", 0)
                print(f"  Cases where fusion used no dense vectors: {fallback_count}/{total}")
            else:
                print("  All cases had dense vector contributions in fusion.")
    else:
        print("  N/A (no eval report)")

    # ── 8. Latency ──
    print("\n## 8. Latency")
    print("  N/A (eval only)")
    print("  Latency measurement requires runtime profiling, not covered by this audit.")

    # ── 9. Vector Health Check ──
    print("\n## 9. Vector Health Check")
    vector_healthy = vector_available
    if not vector_available:
        if db_path.exists():
            print("  Vector DB exists but has no usable data (empty tables).")
        else:
            print("  Vector DB does not exist.")
        print("  Status: UNHEALTHY")

        # Check if grep fallback is verified
        grep_fallback_verified = False
        if eval_report:
            # If eval ran successfully with vector unavailable and all cases matched
            vec_avail = eval_report.get("vector_available", False)
            total = eval_report.get("total_cases", 0)
            grep_matched_all = all(
                case.get("grep_only", {}).get("matched", False)
                for case in eval_report.get("cases", [])
            )
            fusion_matched_all = all(
                case.get("fusion_rrf", {}).get("matched", False)
                for case in eval_report.get("cases", [])
            )
            if not vec_avail and total > 0 and grep_matched_all and fusion_matched_all:
                grep_fallback_verified = True
                print("  Grep fallback: VERIFIED (all eval cases matched via grep/temporal)")
            elif not vec_avail and total > 0:
                print(f"  Grep fallback: PARTIALLY VERIFIED (not all cases matched)")
        else:
            print("  Grep fallback: UNVERIFIED (no eval report)")

        if not vector_healthy and not grep_fallback_verified:
            critical_failures.append(
                "Vector index is unhealthy AND grep fallback is not verified"
            )
    else:
        print("  Status: HEALTHY (vector DB has data)")
        # Check model availability
        if model_status:
            available = model_status.get("available", False)
            if not available:
                print("  [WARN] Model provider not available -- embeddings may be stale")
                warnings.append("Model provider not available")
            else:
                print(f"  Provider: {model_status.get('provider', '<unknown>')}")
                print(f"  Model: {model_status.get('model', '<unknown>')}")
        else:
            print("  [WARN] No model_status.json -- cannot verify embedding provider")
            warnings.append("No model_status.json")

    # ── 10. World/Memory Audit Health ──
    print("\n## 10. World Quality Audit")
    world_audit_result = None
    if not args.skip_world_audit:
        world_script = script_dir / "audit_world.py"
        world_audit_result, world_audit_err = run_sub_audit(
            world_script, data_root, "World audit"
        )
        if world_audit_err:
            print(f"  [WARN] {world_audit_err}")
            warnings.append(world_audit_err)
        elif world_audit_result:
            status = "PASS" if world_audit_result["passed"] else "FAIL"
            print(f"  World audit: {status} (exit code {world_audit_result['exit_code']})")
            # Show last few lines of output for context
            output_lines = world_audit_result["stdout"].strip().splitlines()
            for line in output_lines[-3:]:
                print(f"    {line.strip()}")
            if not world_audit_result["passed"]:
                critical_failures.append(
                    "World quality audit FAILED -- OCR/world data may be unhealthy"
                )
    else:
        print("  Skipped (--skip-world-audit)")

    if args.completion_mode:
        print("\n## 10a. Live Recall Wiring Check")
        runtime_uses_fusion, wiring_detail = recall_runtime_uses_retrieval_fusion(repo_root)
        if runtime_uses_fusion is None:
            print(f"  [WARN] {wiring_detail}")
            critical_failures.append(
                "Could not verify live Recall wiring for retrieval fusion"
            )
        elif not runtime_uses_fusion:
            print("  Live Recall wiring: NOT FOUND")
            print("    No production Recall source calls run_retrieval_fusion().")
            critical_failures.append(
                "Retrieval fusion completion-mode cannot pass: live Recall runtime is not wired to run_retrieval_fusion()"
            )
        else:
            print("  Live Recall wiring: PRESENT")
            for path in wiring_detail[:3]:
                print(f"    {path}")

        print("\n## 10b. Fresh OCR Quality Audit")
        ocr_script = script_dir / "audit_ocr_quality.py"
        ocr_audit_result, ocr_audit_err = run_sub_audit(
            ocr_script,
            data_root,
            "Fresh OCR quality audit",
            ["--fresh-only-minutes", "60", "--sample", "20"],
        )
        if ocr_audit_err:
            print(f"  [WARN] {ocr_audit_err}")
            critical_failures.append(ocr_audit_err)
        elif ocr_audit_result:
            status = "PASS" if ocr_audit_result["passed"] else "FAIL"
            print(f"  OCR quality audit: {status} (exit code {ocr_audit_result['exit_code']})")
            output_lines = ocr_audit_result["stdout"].strip().splitlines()
            for line in output_lines[-6:]:
                print(f"    {line.strip()}")
            if not ocr_audit_result["passed"]:
                critical_failures.append(
                    "Fresh OCR quality audit FAILED -- runtime world input is unhealthy"
                )

    # ── 11. Vector Audit Health ──
    print("\n## 11. Vector Audit")
    if not args.skip_vector_audit:
        vector_script = script_dir / "audit_vector.py"
        vector_audit_result, vector_audit_err = run_sub_audit(
            vector_script, data_root, "Vector audit"
        )
        if vector_audit_err:
            print(f"  [WARN] {vector_audit_err}")
            warnings.append(vector_audit_err)
        elif vector_audit_result:
            status = "PASS" if vector_audit_result["passed"] else "FAIL"
            print(f"  Vector audit: {status} (exit code {vector_audit_result['exit_code']})")
            output_lines = vector_audit_result["stdout"].strip().splitlines()
            for line in output_lines[-3:]:
                print(f"    {line.strip()}")
    else:
        print("  Skipped (--skip-vector-audit)")

    # ── 12. Summary ──
    print("\n" + "=" * 80)
    print("  RETRIEVAL FUSION AUDIT SUMMARY")
    print("=" * 80)

    # Vector status
    print(f"\n  Vector index: {'HEALTHY' if vector_healthy else 'UNHEALTHY'}")
    if eval_report:
        print(f"  Eval report: LOADED ({eval_report.get('total_cases', 0)} cases)")
        s = metrics.get("summary", {})
        print(f"  Fusion regressions: {s.get('fusion_regressions', 0)}")
        print(f"  Grep-only wins: {s.get('grep_only_wins', 0)}")
        print(f"  Vector-only wins: {s.get('vector_only_wins', 0)}")
        print(f"  Fusion wins: {s.get('fusion_wins', 0)}")
    else:
        print("  Eval report: NOT FOUND")

    if warnings:
        print(f"\n  Warnings ({len(warnings)}):")
        for w in warnings:
            print(f"    [WARN] {w}")

    print()
    if critical_failures:
        print("  RESULT: FAIL")
        for f in critical_failures:
            print(f"  - {f}")
        print("=" * 80)
        return 1
    else:
        print("  RESULT: PASS")
        if not vector_healthy:
            print("  (Vector index unhealthy but grep fallback is verified)")
        if not eval_report:
            print("  (No eval report -- fusion quality not assessed)")
        print("=" * 80)
        return 0


if __name__ == "__main__":
    sys.exit(main())
