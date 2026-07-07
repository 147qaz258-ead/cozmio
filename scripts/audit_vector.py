"""Audit script for vector DB state.

Reads:
  <data-root>/memory/vector/index.sqlite  -- the vector database
  <data-root>/memory/vector/model_status.json -- provider/model/dims config
  <data-root>/cozmio.log -- application log (optional)

Reports:
  - vector DB path and size
  - table schemas (columns, types)
  - row counts per table
  - provider / model / dims from model_status.json
  - embedding signature distribution
  - content hash coverage
  - latest insert failures from cozmio.log
  - rows with missing signature
  - rows with mismatched dims
  - backfill queue count
  - enabled/disabled config state

FAIL conditions:
  - insert schema mismatch is reproducible ("Wrong number of parameters" in log)
  - vectors have missing signature (embedding_signature = '' on any row)
  - multiple signatures mixed without isolation
  - configured dims differ from stored dims
  - vector DB exists but model_status.json missing/unavailable

Exit code:
  0 = all checks pass
  1 = critical failure
"""

import argparse
import json
import os
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path


VECTOR_TABLES = ["memory_vectors", "raw_world_vectors"]


def parse_args():
    parser = argparse.ArgumentParser(description="Audit vector DB state")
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


def load_model_status(vector_dir):
    """Load model_status.json from the vector directory."""
    path = vector_dir / "model_status.json"
    if not path.exists():
        return None, f"model_status.json not found at {path}"
    try:
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)
        return data, None
    except (json.JSONDecodeError, OSError) as e:
        return None, f"Failed to read model_status.json: {e}"


def get_table_schema(conn, table_name):
    """Get column info for a table via PRAGMA table_info."""
    try:
        cur = conn.cursor()
        cur.execute(f"PRAGMA table_info({table_name})")
        return cur.fetchall()
    except Exception:
        return []


def get_row_count(conn, table_name):
    """Get row count for a table."""
    try:
        cur = conn.cursor()
        cur.execute(f"SELECT COUNT(*) FROM {table_name}")
        return cur.fetchone()[0]
    except Exception:
        return 0


def table_exists(conn, table_name):
    """Check if a table exists in the database."""
    cur = conn.cursor()
    cur.execute(
        "SELECT name FROM sqlite_master WHERE type='table' AND name=?",
        (table_name,),
    )
    return cur.fetchone() is not None


def get_column_names(conn, table_name):
    """Get column names for a table."""
    schema = get_table_schema(conn, table_name)
    return [col[1] for col in schema]


def column_exists(conn, table_name, column_name):
    """Check if a column exists in a table."""
    cols = get_column_names(conn, table_name)
    return column_name in cols


def query_signatures(conn, table_name):
    """Get distribution of embedding_signature values."""
    if not column_exists(conn, table_name, "embedding_signature"):
        return None, "column does not exist"
    try:
        cur = conn.cursor()
        cur.execute(
            f"SELECT embedding_signature, COUNT(*) FROM {table_name} GROUP BY embedding_signature"
        )
        return cur.fetchall(), None
    except Exception as e:
        return None, str(e)


def query_dims(conn, table_name):
    """Get distribution of embedding_dim values."""
    try:
        cur = conn.cursor()
        cur.execute(
            f"SELECT embedding_dim, COUNT(*) FROM {table_name} GROUP BY embedding_dim"
        )
        return cur.fetchall(), None
    except Exception as e:
        return None, str(e)


def query_content_hash_coverage(conn, table_name):
    """Count rows with non-empty content_hash."""
    try:
        cur = conn.cursor()
        cur.execute(f"SELECT COUNT(*) FROM {table_name}")
        total = cur.fetchone()[0]
        if total == 0:
            return 0, 0, None
        cur.execute(
            f"SELECT COUNT(*) FROM {table_name} WHERE content_hash != '' AND content_hash IS NOT NULL"
        )
        non_empty = cur.fetchone()[0]
        return total, non_empty, None
    except Exception as e:
        return 0, 0, str(e)


def query_empty_signatures(conn, table_name):
    """Count rows with empty or missing embedding_signature."""
    if not column_exists(conn, table_name, "embedding_signature"):
        return None, "column does not exist"
    try:
        cur = conn.cursor()
        cur.execute(
            f"SELECT COUNT(*) FROM {table_name} WHERE embedding_signature = '' OR embedding_signature IS NULL"
        )
        return cur.fetchone()[0], None
    except Exception as e:
        return None, str(e)


def scan_log_failures(log_path):
    """Scan cozmio.log for vector-related failures."""
    result = {
        "exists": log_path.exists(),
        "embed_failures": 0,
        "schema_mismatch": 0,
        "recent_failures": [],
    }
    if not log_path.exists():
        return result

    try:
        with open(log_path, "r", encoding="utf-8", errors="replace") as f:
            for line in f:
                if "[raw_world_vector] embed failed" in line:
                    result["embed_failures"] += 1
                    result["recent_failures"].append(line.rstrip())
                if "Wrong number of parameters" in line:
                    result["schema_mismatch"] += 1
    except OSError:
        pass

    # Keep only last 5 for display
    result["recent_failures"] = result["recent_failures"][-5:]
    return result


def main():
    args = parse_args()
    data_root = Path(args.data_root)

    if not data_root.exists():
        print(f"[ERROR] Data root does not exist: {data_root}", file=sys.stderr)
        return 2

    vector_dir = data_root / "memory" / "vector"
    db_path = vector_dir / "index.sqlite"
    log_path = data_root / "cozmio.log"

    critical_failures = []

    print("=" * 80)
    print("  Cozmio Vector DB Audit Report")
    print(f"  Data root: {data_root}")
    print(f"  Run time: {datetime.now(timezone.utc).isoformat()}")
    print("=" * 80)

    # ── 1. DB Path and Size ──
    print("\n## 1. Database")
    if db_path.exists():
        try:
            db_size = db_path.stat().st_size
        except OSError:
            db_size = 0
        print(f"  Path: {db_path}")
        print(f"  Size: {human_size(db_size)}")
        print(f"  Mtime: {file_mtime_iso(db_path)}")
    else:
        print(f"  Path: {db_path}")
        print("  Status: NOT FOUND")
        print("\n  RESULT: FAIL")
        print(f"  - Vector DB does not exist: {db_path}")
        print("=" * 80)
        return 1

    # ── 2. Model Status ──
    print("\n## 2. Model Status (model_status.json)")
    model_status, model_err = load_model_status(vector_dir)
    if model_status:
        provider = model_status.get("provider", "<unknown>")
        model = model_status.get("model", "<unknown>")
        dimension = model_status.get("dimension", "<unknown>")
        compiled = model_status.get("compiled", "<unknown>")
        available = model_status.get("available", "<unknown>")
        last_checked = model_status.get("last_checked_at", "<unknown>")
        print(f"  Provider: {provider}")
        print(f"  Model: {model}")
        print(f"  Dimension: {dimension}")
        print(f"  Compiled: {compiled}")
        print(f"  Available: {available}")
        print(f"  Last checked: {last_checked}")
    else:
        print(f"  Status: UNAVAILABLE")
        print(f"  Error: {model_err}")
        critical_failures.append(
            "model_status.json missing or unavailable -- no current writer/reader connected"
        )

    configured_dims = None
    if model_status:
        configured_dims = model_status.get("dimension")

    # ── 3. Table Schemas ──
    print("\n## 3. Table Schemas")
    conn = None
    try:
        conn = sqlite3.connect(str(db_path))
        for tname in VECTOR_TABLES:
            if table_exists(conn, tname):
                schema = get_table_schema(conn, tname)
                row_count = get_row_count(conn, tname)
                print(f"\n  [{tname}] ({row_count} rows)")
                for col in schema:
                    cid, name, ctype, notnull, default_val, pk = col
                    pk_str = " PRIMARY KEY" if pk else ""
                    nn_str = " NOT NULL" if notnull else ""
                    default_str = f" DEFAULT {default_val}" if default_val is not None else ""
                    print(f"    {name}: {ctype}{pk_str}{nn_str}{default_str}")
            else:
                print(f"\n  [{tname}] -- TABLE DOES NOT EXIST")
    except Exception as e:
        print(f"\n  [ERROR] Failed to open database: {e}")
        critical_failures.append(f"Cannot open vector DB: {e}")
        if conn:
            conn.close()
        print("\n  RESULT: FAIL")
        for f in critical_failures:
            print(f"  - {f}")
        print("=" * 80)
        return 1

    # ── 4. Row Counts ──
    print("\n## 4. Row Counts")
    for tname in VECTOR_TABLES:
        if table_exists(conn, tname):
            count = get_row_count(conn, tname)
            print(f"  {tname}: {count}")
        else:
            print(f"  {tname}: (table does not exist)")

    # ── 5. Signature Status ──
    print("\n## 5. Embedding Signatures")
    all_signatures = set()
    for tname in VECTOR_TABLES:
        if not table_exists(conn, tname):
            print(f"  {tname}: (table does not exist)")
            continue
        sigs, sig_err = query_signatures(conn, tname)
        if sig_err:
            if "column does not exist" in sig_err:
                print(f"  {tname}: embedding_signature column NOT PRESENT (schema migration needed)")
            else:
                print(f"  {tname}: error querying signatures: {sig_err}")
            continue
        if not sigs:
            print(f"  {tname}: no rows")
            continue
        print(f"  {tname}:")
        for sig_value, count in sigs:
            display_sig = repr(sig_value) if sig_value == "" else sig_value
            print(f"    {display_sig}: {count} rows")
            if sig_value != "":
                all_signatures.add(sig_value)

            # Check for missing signature
            if sig_value == "":
                critical_failures.append(
                    f"{tname}: {count} rows have empty embedding_signature"
                )

    # Check for mixed signatures across tables
    if len(all_signatures) > 1:
        critical_failures.append(
            f"Multiple distinct signatures mixed without isolation: {sorted(all_signatures)}"
        )

    # ── 6. Content Hash Coverage ──
    print("\n## 6. Content Hash Coverage")
    for tname in VECTOR_TABLES:
        if not table_exists(conn, tname):
            continue
        total, non_empty, ch_err = query_content_hash_coverage(conn, tname)
        if ch_err:
            print(f"  {tname}: error: {ch_err}")
            continue
        if total == 0:
            print(f"  {tname}: no rows")
            continue
        pct = (non_empty / total * 100) if total > 0 else 0
        print(f"  {tname}: {non_empty}/{total} rows have content_hash ({pct:.0f}%)")

    # ── 7. Dimension Mismatch ──
    print("\n## 7. Dimension Check")
    for tname in VECTOR_TABLES:
        if not table_exists(conn, tname):
            continue
        dims, dim_err = query_dims(conn, tname)
        if dim_err:
            print(f"  {tname}: error: {dim_err}")
            continue
        if not dims:
            print(f"  {tname}: no rows")
            continue
        for dim_value, count in dims:
            print(f"  {tname}: dim={dim_value} count={count}")
            if configured_dims is not None and dim_value != configured_dims:
                critical_failures.append(
                    f"{tname}: stored dim={dim_value} != configured dim={configured_dims}"
                )

    # ── 8. Backfill Queue ──
    print("\n## 8. Backfill Queue")
    for tname in VECTOR_TABLES:
        if not table_exists(conn, tname):
            continue
        empty_sig, es_err = query_empty_signatures(conn, tname)
        if es_err:
            if "column does not exist" in es_err:
                count = get_row_count(conn, tname)
                print(f"  {tname}: embedding_signature column missing -- all {count} rows need backfill (schema migration)")
            else:
                print(f"  {tname}: error: {es_err}")
            continue
        if empty_sig is None:
            continue
        if empty_sig > 0:
            print(f"  {tname}: {empty_sig} rows need backfill (empty signature)")
        else:
            print(f"  {tname}: 0 rows need backfill")

    conn.close()

    # ── 9. Log Failures ──
    print("\n## 9. Log Analysis (cozmio.log)")
    log_info = scan_log_failures(log_path)
    if log_info["exists"]:
        print(f"  Embed failures: {log_info['embed_failures']}")
        print(f"  Schema mismatch (Wrong number of parameters): {log_info['schema_mismatch']}")
        if log_info["recent_failures"]:
            print(f"  Recent failures:")
            for line in log_info["recent_failures"]:
                # Truncate long lines
                display = line[:120] + "..." if len(line) > 120 else line
                print(f"    {display}")

        if log_info["schema_mismatch"] > 0:
            critical_failures.append(
                f"Insert schema mismatch reproducible: {log_info['schema_mismatch']} 'Wrong number of parameters' errors in log"
            )
    else:
        print("  cozmio.log not found")

    # ── 10. Config State ──
    print("\n## 10. Config State")
    enabled = model_status is not None and model_status.get("available", False)
    print(f"  Vector DB exists: YES")
    print(f"  model_status.json: {'YES' if model_status else 'NO'}")
    if model_status:
        print(f"  Provider available: {model_status.get('available', '<unknown>')}")
        print(f"  Enabled: {'YES' if enabled else 'NO'}")
    else:
        print(f"  Enabled: NO (no model_status)")

    # ── Summary ──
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
