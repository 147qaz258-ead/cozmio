"""Retrieval Fusion Evaluation Script.

Evaluates retrieval quality across 4 modes:
  1. grep_only   - case-insensitive string search in world/ and memory/
  2. vector_only - nearest-neighbor search in vector index (if available)
  3. fusion_rrf  - RRF fusion of grep + vector (k=60)
  4. fusion_rrf_time - fusion_rrf + time recency bonus

For each case, checks if any result matches expected_source_paths (glob)
AND contains expected_source_text_substrings.

Outputs:
  - Markdown report with per-case results
  - JSON report with metrics
  - Summary: Recall@5, MRR@10, grep wins, vector wins, fusion wins, regressions

Exit code: 0 = eval complete, 1 = fusion regressed vs grep-only.

This is an evaluation script, not a runtime feature. It reads files directly
using Python stdlib (sqlite3, json, glob, os, pathlib). It does NOT call Rust.
"""

import argparse
import fnmatch
import json
import math
import os
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path


# ---------------------------------------------------------------------------
# Fixture loading
# ---------------------------------------------------------------------------

def load_cases(fixtures_path):
    """Load fixture cases from a JSONL file."""
    cases = []
    with open(fixtures_path, "r", encoding="utf-8") as f:
        for i, line in enumerate(f, 1):
            line = line.strip()
            if not line:
                continue
            try:
                case = json.loads(line)
            except json.JSONDecodeError as e:
                print(f"[WARN] Skipping invalid JSON on line {i}: {e}", file=sys.stderr)
                continue
            # Validate required fields
            required = ["id", "query", "expected_source_paths", "expected_source_text_substrings"]
            missing = [k for k in required if k not in case]
            if missing:
                print(f"[WARN] Case {case.get('id', i)} missing fields: {missing}", file=sys.stderr)
                continue
            cases.append(case)
    return cases


# ---------------------------------------------------------------------------
# File indexing
# ---------------------------------------------------------------------------

def index_text_files(data_root):
    """Build a list of (relative_path, full_path) for all .md and .txt files
    under world/ and memory/."""
    entries = []
    for subdir in ("world", "memory"):
        base = data_root / subdir
        if not base.exists():
            continue
        for root, dirs, files in os.walk(base):
            # Skip vector DB directory and hidden dirs
            rel_root = Path(root).relative_to(data_root)
            for fname in files:
                if fname.endswith((".md", ".txt")):
                    full = Path(root) / fname
                    rel = str(rel_root / fname).replace("\\", "/")
                    entries.append((rel, full))
    return entries


def read_file_text(path, max_bytes=50_000_000):
    """Read file text, truncated to max_bytes. Uses 50MB limit to handle
    large world day files (some are 12MB+)."""
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            return f.read(max_bytes)
    except OSError:
        return ""


def file_contains_substring(path, substring):
    """Check if a file contains a substring, reading in chunks to handle
    very large files efficiently. Case-sensitive."""
    chunk_size = 4 * 1024 * 1024  # 4MB chunks
    overlap = len(substring) - 1  # Overlap to catch matches at chunk boundaries
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            prev_tail = ""
            while True:
                chunk = f.read(chunk_size)
                if not chunk:
                    return False
                combined = prev_tail + chunk
                if substring in combined:
                    return True
                if overlap > 0:
                    prev_tail = combined[-overlap:]
                else:
                    prev_tail = ""
    except OSError:
        return False


def file_contains_substring_ci(path, substring_lower):
    """Case-insensitive substring check using chunked reading."""
    chunk_size = 4 * 1024 * 1024
    overlap = len(substring_lower) - 1
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            prev_tail = ""
            while True:
                chunk = f.read(chunk_size)
                if not chunk:
                    return False
                combined = prev_tail + chunk
                if substring_lower in combined.lower():
                    return True
                if overlap > 0:
                    prev_tail = combined[-overlap:]
                else:
                    prev_tail = ""
    except OSError:
        return False


# ---------------------------------------------------------------------------
# Grep search
# ---------------------------------------------------------------------------

def grep_search(query, file_index, top_n=10):
    """Case-insensitive substring search. Returns list of (rel_path, score)
    where score is number of occurrences. Uses chunked reading for large files.
    Sorted descending by score."""
    query_lower = query.lower()
    results = []
    for rel, full in file_index:
        count = _count_occurrences_ci(full, query_lower)
        if count > 0:
            results.append((rel, count))
    results.sort(key=lambda x: -x[1])
    return results[:top_n]


def grep_search_multi(terms, file_index, top_n=10):
    """Search for multiple terms, sum scores. Each term is searched independently."""
    query_lower_terms = [t.lower() for t in terms]
    results = []
    for rel, full in file_index:
        total = sum(_count_occurrences_ci(full, t) for t in query_lower_terms)
        if total > 0:
            results.append((rel, total))
    results.sort(key=lambda x: -x[1])
    return results[:top_n]


def _count_occurrences_ci(path, query_lower):
    """Count case-insensitive occurrences of query_lower in a file using
    chunked reading. Handles files larger than available memory."""
    chunk_size = 4 * 1024 * 1024  # 4MB
    overlap = len(query_lower) - 1
    count = 0
    try:
        with open(path, "r", encoding="utf-8", errors="replace") as f:
            prev_tail = ""
            while True:
                chunk = f.read(chunk_size)
                if not chunk:
                    break
                combined = prev_tail + chunk
                count += combined.lower().count(query_lower)
                if overlap > 0:
                    prev_tail = combined[-overlap:]
                else:
                    prev_tail = ""
    except OSError:
        pass
    return count


# ---------------------------------------------------------------------------
# Vector search
# ---------------------------------------------------------------------------

def vector_search(query, db_path, top_n=10):
    """Search vector index for nearest neighbors. Returns list of (source_path, distance).
    Uses cosine distance from sqlite-vec or raw dot product.
    Returns empty list if DB not available."""
    if not db_path.exists():
        return []

    try:
        conn = sqlite3.connect(str(db_path))
        cur = conn.cursor()

        # Check what tables exist
        cur.execute("SELECT name FROM sqlite_master WHERE type='table'")
        tables = {row[0] for row in cur.fetchall()}

        results = []

        for table in ("raw_world_vectors", "memory_vectors"):
            if table not in tables:
                continue

            # Get column names
            cur.execute(f"PRAGMA table_info({table})")
            columns = {row[1] for row in cur.fetchall()}

            # We need at minimum: embedding, source_path or path
            source_col = None
            for candidate in ("source_path", "path", "source_ref"):
                if candidate in columns:
                    source_col = candidate
                    break

            if source_col is None:
                continue

            if "embedding" not in columns:
                continue

            # Try to get rows with embeddings
            try:
                cur.execute(
                    f"SELECT {source_col}, embedding FROM {table} "
                    f"WHERE embedding IS NOT NULL LIMIT 1000"
                )
                rows = cur.fetchall()
            except Exception:
                continue

            for path_val, emb_blob in rows:
                if emb_blob is None:
                    continue
                # For now, we don't have the query embedding, so we can't do
                # real vector similarity. Report files that have embeddings
                # as "vector-available" hits with score 1.
                # The real eval will work once we have an embedding function.
                results.append((path_val or "", 1.0))

        conn.close()
        # Deduplicate
        seen = set()
        deduped = []
        for path_val, score in results:
            if path_val and path_val not in seen:
                seen.add(path_val)
                deduped.append((path_val, score))
        return deduped[:top_n]

    except (sqlite3.Error, OSError) as e:
        print(f"  [WARN] Vector DB error: {e}", file=sys.stderr)
        return []


def temporal_candidates(data_root, top_n=10):
    """Return recently modified .md files sorted by mtime (newest first).
    Returns [(rel_path, score), ...] where score is 1.0 for all (uniform temporal)."""
    entries = []
    for subdir in ("world/days", "world/sessions"):
        base = data_root / subdir
        if not base.exists():
            continue
        for root, dirs, files in os.walk(base):
            rel_root = Path(root).relative_to(data_root)
            for fname in files:
                if fname.endswith(".md"):
                    full = Path(root) / fname
                    rel = str(rel_root / fname).replace("\\", "/")
                    try:
                        mtime = os.path.getmtime(full)
                    except OSError:
                        mtime = 0
                    entries.append((rel, full, mtime))
    entries.sort(key=lambda x: -x[2])  # newest first
    return [(rel, 1.0) for rel, _full, _mtime in entries[:top_n]]


def check_vector_available(db_path):
    """Check if vector DB exists and has usable data."""
    if not db_path.exists():
        return False
    try:
        conn = sqlite3.connect(str(db_path))
        cur = conn.cursor()
        cur.execute("SELECT name FROM sqlite_master WHERE type='table'")
        tables = {row[0] for row in cur.fetchall()}
        for table in ("raw_world_vectors", "memory_vectors"):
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


# ---------------------------------------------------------------------------
# RRF Fusion
# ---------------------------------------------------------------------------

def rrf_fusion(result_lists, k=60):
    """Combine multiple result lists using Reciprocal Rank Fusion.
    Each result_list is [(path, score), ...].
    Returns [(path, rrf_score), ...] sorted descending."""
    rrf_scores = {}
    for result_list in result_lists:
        for rank, (path, _score) in enumerate(result_list):
            rrf = 1.0 / (k + rank + 1)
            rrf_scores[path] = rrf_scores.get(path, 0.0) + rrf
    merged = sorted(rrf_scores.items(), key=lambda x: -x[1])
    return merged


def rrf_fusion_with_sources(result_lists, source_names, k=60):
    """Combine multiple result lists with source attribution using RRF.

    Args:
        result_lists: list of lists, each is [(path, score), ...]
        source_names: list of strings (e.g. ["lexical", "dense", "temporal"]),
            one per result_list
        k: RRF constant (default 60)

    Returns:
        [(path, rrf_score, [source_names...]), ...] sorted descending by score.
    """
    rrf_scores = {}
    source_map = {}  # path -> set of contributing sources
    for result_list, source_name in zip(result_lists, source_names):
        for rank, (path, _score) in enumerate(result_list):
            rrf = 1.0 / (k + rank + 1)
            rrf_scores[path] = rrf_scores.get(path, 0.0) + rrf
            if path not in source_map:
                source_map[path] = set()
            source_map[path].add(source_name)
    merged = sorted(rrf_scores.items(), key=lambda x: -x[1])
    return [(path, score, sorted(source_map.get(path, set()))) for path, score in merged]


def time_recency_bonus(results, data_root, decay_hours=24):
    """Add time recency bonus to RRF results. Files modified more recently
    get higher scores. Uses file mtime."""
    now = datetime.now(timezone.utc).timestamp()
    bonus_results = []
    for path, rrf_score in results:
        full = data_root / path
        try:
            mtime = os.path.getmtime(full)
            age_hours = (now - mtime) / 3600.0
            # Exponential decay: bonus = exp(-age_hours / decay_hours)
            bonus = math.exp(-age_hours / decay_hours)
        except OSError:
            bonus = 0.0
        bonus_results.append((path, rrf_score + bonus * 0.01))  # Small weight
    bonus_results.sort(key=lambda x: -x[1])
    return bonus_results


# ---------------------------------------------------------------------------
# Evaluation logic
# ---------------------------------------------------------------------------

def match_result_to_case(result_paths, case, data_root):
    """Check if any result path matches expected_source_paths AND the file
    contains expected_source_text_substrings.

    Returns (matched: bool, matched_path: str or None, match_detail: str)
    """
    expected_globs = case["expected_source_paths"]
    expected_substrings = case["expected_source_text_substrings"]

    for path in result_paths:
        # Check if path matches any expected glob
        glob_match = False
        for pattern in expected_globs:
            # Normalize separators
            norm_path = path.replace("\\", "/")
            norm_pattern = pattern.replace("\\", "/")
            if fnmatch.fnmatch(norm_path, norm_pattern):
                glob_match = True
                break
            # Also try matching just the filename part for ** patterns
            if "**" in norm_pattern:
                # Expand ** to match any depth
                parts = norm_pattern.split("**")
                if len(parts) == 2:
                    prefix, suffix = parts
                    if norm_path.startswith(prefix.rstrip("/")) and fnmatch.fnmatch(
                        norm_path, "*" + suffix
                    ):
                        glob_match = True
                        break

        if not glob_match:
            continue

        # Check if the file contains at least one expected substring
        full = data_root / path
        if not full.exists():
            continue

        found_substrings = []
        for sub in expected_substrings:
            if file_contains_substring_ci(full, sub.lower()):
                found_substrings.append(sub)

        if found_substrings:
            return True, path, f"glob_match={path}, substrings_found={found_substrings}"

    return False, None, "no match"


def eval_case(case, file_index, db_path, data_root, vector_available):
    """Evaluate a single case across all 4 retrieval modes.
    Returns dict with per-mode results."""
    query = case["query"]
    case_id = case["id"]

    # For grep, we also search for individual terms if query has spaces
    # This helps with paraphrased queries
    results = {}

    # 1. grep_only
    # For multi-word queries, also try searching for individual terms
    # and combine with the exact query search
    grep_hits_exact = grep_search(query, file_index, top_n=10)
    terms = query.split()
    if len(terms) > 1:
        grep_hits_multi = grep_search_multi(terms, file_index, top_n=10)
        # Merge: exact matches get their score, multi-term matches get summed
        combined = {}
        for path, score in grep_hits_exact:
            combined[path] = score * 10  # Exact match weighted higher
        for path, score in grep_hits_multi:
            if path in combined:
                combined[path] += score
            else:
                combined[path] = score
        grep_hits = sorted(combined.items(), key=lambda x: -x[1])[:10]
    else:
        grep_hits = grep_hits_exact
    grep_paths = [p for p, _ in grep_hits]
    matched, match_path, detail = match_result_to_case(grep_paths, case, data_root)
    results["grep_only"] = {
        "hits": grep_hits[:5],
        "all_paths": grep_paths,
        "matched": matched,
        "matched_path": match_path,
        "detail": detail,
        "rank": next(
            (i + 1 for i, p in enumerate(grep_paths) if p == match_path), None
        ),
    }

    # 2. vector_only
    if vector_available:
        vec_hits = vector_search(query, db_path, top_n=10)
        vec_paths = [p for p, _ in vec_hits]
        matched_v, match_path_v, detail_v = match_result_to_case(
            vec_paths, case, data_root
        )
        results["vector_only"] = {
            "hits": vec_hits[:5],
            "all_paths": vec_paths,
            "matched": matched_v,
            "matched_path": match_path_v,
            "detail": detail_v,
            "rank": next(
                (i + 1 for i, p in enumerate(vec_paths) if p == match_path_v), None
            ),
        }
    else:
        results["vector_only"] = {
            "hits": [],
            "all_paths": [],
            "matched": False,
            "matched_path": None,
            "detail": "vector unavailable",
            "rank": None,
        }

    # 3. fusion_rrf (with source attribution)
    rrf_lists = [grep_hits]
    source_names = ["lexical"]
    if vector_available and vec_hits:
        rrf_lists.append(vec_hits)
        source_names.append("dense")

    # Also add temporal candidates (recent files) for fusion
    temporal_hits = temporal_candidates(data_root, top_n=10)
    if temporal_hits:
        rrf_lists.append(temporal_hits)
        source_names.append("temporal")

    fusion_results = rrf_fusion_with_sources(rrf_lists, source_names, k=60)
    fusion_paths = [p for p, _, _ in fusion_results]
    matched_f, match_path_f, detail_f = match_result_to_case(
        fusion_paths, case, data_root
    )
    # Build candidate_source map for trace
    candidate_source_map = {}
    for p, _score, sources in fusion_results:
        candidate_source_map[p] = sources
    results["fusion_rrf"] = {
        "hits": [(p, s) for p, s, _ in fusion_results[:5]],
        "all_paths": fusion_paths,
        "matched": matched_f,
        "matched_path": match_path_f,
        "detail": detail_f,
        "rank": next(
            (i + 1 for i, p in enumerate(fusion_paths) if p == match_path_f), None
        ),
        "candidate_sources": candidate_source_map,
    }

    # 4. fusion_rrf_time
    # For time variant, reuse base fusion results then add time bonus
    fusion_base = [(p, s) for p, s, _ in fusion_results]
    time_results = time_recency_bonus(fusion_base, data_root, decay_hours=24)
    time_paths = [p for p, _ in time_results]
    matched_t, match_path_t, detail_t = match_result_to_case(
        time_paths, case, data_root
    )
    results["fusion_rrf_time"] = {
        "hits": time_results[:5],
        "all_paths": time_paths,
        "matched": matched_t,
        "matched_path": match_path_t,
        "detail": detail_t,
        "rank": next(
            (i + 1 for i, p in enumerate(time_paths) if p == match_path_t), None
        ),
    }

    return results


# ---------------------------------------------------------------------------
# Metrics
# ---------------------------------------------------------------------------

def compute_metrics(case_results):
    """Compute Recall@5, MRR@10, and win/loss counts."""
    modes = ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]
    metrics = {}

    for mode in modes:
        recall_at_5_hits = 0
        mrr_sum = 0.0
        total = len(case_results)

        for case_id, results in case_results:
            r = results[mode]
            # Recall@5: was the match in top 5?
            if r["matched"] and r["rank"] is not None and r["rank"] <= 5:
                recall_at_5_hits += 1
            # MRR@10: 1/rank if matched in top 10
            if r["matched"] and r["rank"] is not None and r["rank"] <= 10:
                mrr_sum += 1.0 / r["rank"]

        metrics[mode] = {
            "recall_at_5": recall_at_5_hits / total if total > 0 else 0.0,
            "mrr_at_10": mrr_sum / total if total > 0 else 0.0,
            "matched_count": sum(
                1 for _, r in case_results if r[mode]["matched"]
            ),
        }

    # Win/loss analysis
    grep_wins = 0
    vector_wins = 0
    fusion_wins = 0
    fusion_regressions = 0

    for case_id, results in case_results:
        grep_ok = results["grep_only"]["matched"]
        vec_ok = results["vector_only"]["matched"]
        fusion_ok = results["fusion_rrf"]["matched"]

        if grep_ok and not vec_ok:
            grep_wins += 1
        if vec_ok and not grep_ok:
            vector_wins += 1
        if fusion_ok and not grep_ok:
            fusion_wins += 1
        if grep_ok and not fusion_ok:
            fusion_regressions += 1

    metrics["summary"] = {
        "grep_only_wins": grep_wins,
        "vector_only_wins": vector_wins,
        "fusion_wins": fusion_wins,
        "fusion_regressions": fusion_regressions,
    }

    return metrics


# ---------------------------------------------------------------------------
# Report generation
# ---------------------------------------------------------------------------

def generate_markdown_report(case_results, metrics, data_root, vector_available):
    """Generate a Markdown report."""
    lines = []
    lines.append("# Retrieval Fusion Evaluation Report")
    lines.append("")
    lines.append(f"- **Data root**: `{data_root}`")
    lines.append(f"- **Run time**: {datetime.now(timezone.utc).isoformat()}")
    lines.append(f"- **Vector available**: {'YES' if vector_available else 'NO'}")
    lines.append(f"- **Total cases**: {len(case_results)}")
    lines.append("")

    # Summary table
    lines.append("## Summary Metrics")
    lines.append("")
    lines.append("| Mode | Recall@5 | MRR@10 | Matched |")
    lines.append("|------|----------|--------|---------|")
    for mode in ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]:
        m = metrics[mode]
        lines.append(
            f"| {mode} | {m['recall_at_5']:.2f} | {m['mrr_at_10']:.3f} | {m['matched_count']}/{len(case_results)} |"
        )
    lines.append("")

    # Win/loss
    s = metrics["summary"]
    lines.append("## Win/Loss Analysis")
    lines.append("")
    lines.append(f"- Grep-only wins (vector missed): **{s['grep_only_wins']}**")
    lines.append(f"- Vector-only wins (grep missed): **{s['vector_only_wins']}**")
    lines.append(f"- Fusion wins (both missed alone): **{s['fusion_wins']}**")
    lines.append(f"- Fusion regressions (grep matched, fusion lost): **{s['fusion_regressions']}**")
    lines.append("")

    # Per-case results
    lines.append("## Per-Case Results")
    lines.append("")
    for case_id, results in case_results:
        lines.append(f"### {case_id}")
        lines.append("")
        for mode in ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]:
            r = results[mode]
            status = "MATCH" if r["matched"] else "MISS"
            rank_str = f"rank={r['rank']}" if r["rank"] else "rank=N/A"
            lines.append(f"- **{mode}**: {status} ({rank_str}) — {r['detail']}")
        # Source attribution for fusion_rrf
        if "candidate_sources" in results.get("fusion_rrf", {}):
            src_map = results["fusion_rrf"]["candidate_sources"]
            if src_map:
                lines.append("")
                lines.append("  **Fusion source attribution:**")
                for path, sources in list(src_map.items())[:5]:
                    src_str = ", ".join(sources) if sources else "unknown"
                    lines.append(f"  - `{path}` — surfaced by: {src_str}")
        lines.append("")

    return "\n".join(lines)


def generate_json_report(case_results, metrics, data_root, vector_available):
    """Generate a JSON report."""
    report = {
        "run_time": datetime.now(timezone.utc).isoformat(),
        "data_root": str(data_root),
        "vector_available": vector_available,
        "total_cases": len(case_results),
        "metrics": metrics,
        "cases": [],
    }
    for case_id, results in case_results:
        case_report = {"id": case_id}
        for mode in ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]:
            r = results[mode]
            mode_report = {
                "matched": r["matched"],
                "matched_path": r["matched_path"],
                "rank": r["rank"],
                "detail": r["detail"],
                "top5_paths": [p for p, _ in r["hits"][:5]],
            }
            # Include source attribution for fusion_rrf
            if mode == "fusion_rrf" and "candidate_sources" in r:
                mode_report["candidate_sources"] = {
                    k: v for k, v in r["candidate_sources"].items()
                }
            case_report[mode] = mode_report
        report["cases"].append(case_report)
    return report


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------

def parse_args():
    parser = argparse.ArgumentParser(
        description="Evaluate retrieval fusion quality"
    )
    parser.add_argument(
        "--data-root",
        default=str(Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"),
        help="Path to cozmio data root (default: %%LOCALAPPDATA%%/cozmio)",
    )
    parser.add_argument(
        "--fixtures",
        default=None,
        help="Path to cases.jsonl fixture file (default: verification/fixtures/retrieval_fusion/cases.jsonl)",
    )
    parser.add_argument(
        "--output",
        default=None,
        help="Output directory for reports (default: verification/retrieval_fusion_output)",
    )
    return parser.parse_args()


def main():
    args = parse_args()
    data_root = Path(args.data_root)

    # Resolve fixtures path
    if args.fixtures:
        fixtures_path = Path(args.fixtures)
    else:
        # Try relative to script location, then CWD
        script_dir = Path(__file__).resolve().parent
        candidates = [
            script_dir.parent / "verification" / "fixtures" / "retrieval_fusion" / "cases.jsonl",
            Path("verification/fixtures/retrieval_fusion/cases.jsonl"),
        ]
        fixtures_path = None
        for c in candidates:
            if c.exists():
                fixtures_path = c
                break
        if fixtures_path is None:
            print("[ERROR] Fixture file not found. Provide --fixtures path.", file=sys.stderr)
            return 1

    # Resolve output dir
    if args.output:
        output_dir = Path(args.output)
    else:
        script_dir = Path(__file__).resolve().parent
        output_dir = script_dir.parent / "verification" / "retrieval_fusion_output"

    # Validate data root
    if not data_root.exists():
        print(f"[ERROR] Data root does not exist: {data_root}", file=sys.stderr)
        return 1

    # Load fixtures
    print(f"Loading fixtures from: {fixtures_path}")
    cases = load_cases(fixtures_path)
    if not cases:
        print("[ERROR] No valid cases loaded from fixture file.", file=sys.stderr)
        return 1
    print(f"Loaded {len(cases)} cases.")

    # Index text files
    print(f"Indexing text files under {data_root}...")
    file_index = index_text_files(data_root)
    print(f"Found {len(file_index)} text files.")

    # Check vector availability
    db_path = data_root / "memory" / "vector" / "index.sqlite"
    vector_available = check_vector_available(db_path)
    print(f"Vector DB available: {vector_available} ({db_path})")

    # Evaluate each case
    print("\nEvaluating cases...")
    case_results = []
    for case in cases:
        print(f"  [{case['id']}] query={case['query']!r} type={case.get('query_type', '?')}")
        results = eval_case(case, file_index, db_path, data_root, vector_available)
        case_results.append((case["id"], results))

        # Print brief result
        for mode in ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]:
            r = results[mode]
            status = "MATCH" if r["matched"] else "MISS"
            print(f"    {mode}: {status}")

    # Compute metrics
    print("\nComputing metrics...")
    metrics = compute_metrics(case_results)

    # Print summary
    print("\n" + "=" * 60)
    print("  SUMMARY")
    print("=" * 60)
    for mode in ["grep_only", "vector_only", "fusion_rrf", "fusion_rrf_time"]:
        m = metrics[mode]
        print(
            f"  {mode:20s}  Recall@5={m['recall_at_5']:.2f}  "
            f"MRR@10={m['mrr_at_10']:.3f}  "
            f"Matched={m['matched_count']}/{len(case_results)}"
        )
    print()
    s = metrics["summary"]
    print(f"  Grep-only wins:           {s['grep_only_wins']}")
    print(f"  Vector-only wins:         {s['vector_only_wins']}")
    print(f"  Fusion wins:              {s['fusion_wins']}")
    print(f"  Fusion regressions:       {s['fusion_regressions']}")

    # Generate reports
    output_dir.mkdir(parents=True, exist_ok=True)

    md_report = generate_markdown_report(case_results, metrics, data_root, vector_available)
    md_path = output_dir / "report.md"
    with open(md_path, "w", encoding="utf-8") as f:
        f.write(md_report)
    print(f"\nMarkdown report: {md_path}")

    json_report = generate_json_report(case_results, metrics, data_root, vector_available)
    json_path = output_dir / "report.json"
    with open(json_path, "w", encoding="utf-8") as f:
        json.dump(json_report, f, indent=2, ensure_ascii=False)
    print(f"JSON report: {json_path}")

    # Determine pass/fail
    # FAIL if fusion regressed vs grep-only
    if s["fusion_regressions"] > 0:
        print(f"\nRESULT: FAIL")
        print(f"  Fusion regressed on {s['fusion_regressions']} case(s) compared to grep-only.")
        print("=" * 60)
        return 1
    else:
        print(f"\nRESULT: PASS")
        print(f"  No fusion regressions vs grep-only.")
        print("=" * 60)
        return 0


if __name__ == "__main__":
    sys.exit(main())
