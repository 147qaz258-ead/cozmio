"""Audit latent_world vector storage without trusting old Cozmio conclusions."""

import argparse
import json
import sqlite3
import struct
import sys
from collections import defaultdict
from itertools import combinations
from pathlib import Path


def parse_args():
    parser = argparse.ArgumentParser()
    parser.add_argument("--db", required=True, type=Path)
    parser.add_argument("--min-count", type=int, default=20)
    parser.add_argument("--out", type=Path)
    return parser.parse_args()


def main():
    args = parse_args()
    report = audit(args.db, args.min_count)
    text = json.dumps(report, ensure_ascii=False, indent=2)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(text, encoding="utf-8")
    print(text)
    return 0 if report["status"] == "PASS" else 1


def audit(db_path: Path, min_count: int):
    failures = []
    if not db_path.exists():
        return {"status": "FAIL", "failures": [f"db not found: {db_path}"]}

    with sqlite3.connect(db_path) as conn:
        tables = table_names(conn)
        forbidden_tables = sorted(
            name for name in tables if name in {"memory_vectors", "raw_world_vectors"}
        )
        if forbidden_tables:
            failures.append(f"latent DB contains old vector tables: {forbidden_tables}")

        required_tables = {"latent_events", "latent_vectors"}
        missing = sorted(required_tables - tables)
        if missing:
            failures.append(f"missing tables: {missing}")
            return {"status": "FAIL", "failures": failures}

        event_count = scalar(conn, "SELECT COUNT(*) FROM latent_events")
        vector_count = scalar(conn, "SELECT COUNT(*) FROM latent_vectors")
        if event_count < min_count or vector_count < min_count:
            failures.append(
                f"insufficient rows: latent_events={event_count}, latent_vectors={vector_count}, min={min_count}"
            )

        missing_evidence = scalar(
            conn,
            """
            SELECT COUNT(*)
            FROM latent_events e
            JOIN latent_vectors v ON e.event_id = v.event_id
            WHERE e.text = ''
               OR e.evidence_json = ''
               OR v.source_file = ''
               OR v.vector_blob IS NULL
               OR v.embedding_signature = ''
            """,
        )
        if missing_evidence:
            failures.append(f"rows missing text/evidence/vector metadata: {missing_evidence}")

        old_logic_rows = scalar(
            conn,
            """
            SELECT COUNT(*)
            FROM latent_events
            WHERE origin_kind != 'raw_event' OR derived_from_old_logic != 0
            """,
        )
        if old_logic_rows:
            failures.append(f"old-derived rows in primary latent state: {old_logic_rows}")

        rows = load_rows(conn)
        semantic = semantic_sanity(rows)
        if semantic["near_pairs"] < 10 or semantic["far_pairs"] < 10:
            failures.append(
                f"semantic sanity needs 10 near and 10 far pairs, got near={semantic['near_pairs']} far={semantic['far_pairs']}"
            )
        elif not semantic["near_avg_similarity"] > semantic["far_avg_similarity"]:
            failures.append(
                f"near_avg_similarity <= far_avg_similarity: {semantic['near_avg_similarity']} <= {semantic['far_avg_similarity']}"
            )

        return {
            "status": "FAIL" if failures else "PASS",
            "db_path": str(db_path),
            "event_count": event_count,
            "vector_count": vector_count,
            "tables": sorted(tables),
            "semantic_sanity": semantic,
            "failures": failures,
        }


def table_names(conn):
    return {
        row[0]
        for row in conn.execute("SELECT name FROM sqlite_master WHERE type='table'")
    }


def scalar(conn, sql):
    return conn.execute(sql).fetchone()[0]


def load_rows(conn):
    rows = []
    for row in conn.execute(
        """
        SELECT e.event_id, e.text, e.evidence_json, v.vector_blob
        FROM latent_events e
        JOIN latent_vectors v ON e.event_id = v.event_id
        """
    ):
        evidence = json.loads(row[2])
        rows.append(
            {
                "event_id": row[0],
                "text": row[1],
                "evidence": evidence,
                "app": evidence.get("app"),
                "vector": decode_vector(row[3]),
            }
        )
    return rows


def decode_vector(blob):
    return [value[0] for value in struct.iter_unpack("<f", blob)]


def semantic_sanity(rows):
    groups = defaultdict(list)
    for row in rows:
        if row["app"]:
            groups[row["app"]].append(row)

    near_scores = []
    for same_app_rows in groups.values():
        for left, right in combinations(same_app_rows, 2):
            if left["text"] != right["text"]:
                near_scores.append(cosine(left["vector"], right["vector"]))
            if len(near_scores) >= 10:
                break
        if len(near_scores) >= 10:
            break

    far_scores = []
    app_names = [app for app, app_rows in groups.items() if app_rows]
    for left_app, right_app in combinations(app_names, 2):
        for left in groups[left_app]:
            for right in groups[right_app]:
                far_scores.append(cosine(left["vector"], right["vector"]))
                if len(far_scores) >= 10:
                    break
            if len(far_scores) >= 10:
                break
        if len(far_scores) >= 10:
            break

    return {
        "near_pairs": len(near_scores),
        "far_pairs": len(far_scores),
        "near_avg_similarity": mean(near_scores),
        "far_avg_similarity": mean(far_scores),
    }


def mean(values):
    return sum(values) / len(values) if values else 0.0


def cosine(left, right):
    dot = sum(a * b for a, b in zip(left, right))
    left_norm = sum(a * a for a in left) ** 0.5
    right_norm = sum(b * b for b in right) ** 0.5
    if not left_norm or not right_norm:
        return 0.0
    return dot / (left_norm * right_norm)


if __name__ == "__main__":
    sys.exit(main())
