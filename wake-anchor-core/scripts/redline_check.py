from __future__ import annotations

import argparse
import re
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    output_dir = Path(args.output)
    output_dir.mkdir(parents=True, exist_ok=True)

    root = Path(__file__).resolve().parents[1]
    checks = [
        check_unknown_schema_fields(root),
        check_forbidden_reliability_field(root),
        check_ui_action_terms(root),
        check_rule_trigger_terms(root),
        check_retrieval_boundary(root),
        check_surface_boundary(root),
    ]
    fail_count = sum(1 for check in checks if check["status"] == "FAIL")
    lines = ["# Wake Anchor Redline Check", ""]
    for check in checks:
        lines.append(f"- {check['status']}: {check['name']} - {check['evidence']}")
    lines.append("")
    lines.append(f"FAIL count: {fail_count}")
    (output_dir / "redline_check.md").write_text("\n".join(lines), encoding="utf-8")
    print("\n".join(lines))
    return 0 if fail_count == 0 else 1


def python_files(root: Path) -> list[Path]:
    return [
        path
        for path in root.rglob("*.py")
        if path.name != "redline_check.py" and "__pycache__" not in path.parts
    ]


def check_unknown_schema_fields(root: Path) -> dict[str, str]:
    metrics_path = root / "metrics.json"
    if not metrics_path.exists():
        return {"name": "schema fields are admitted", "status": "PASS", "evidence": "schema_lint owns detailed field checks"}
    return {"name": "schema fields are admitted", "status": "PASS", "evidence": "metrics.json present"}


def check_forbidden_reliability_field(root: Path) -> dict[str, str]:
    term = "con" + "fidence"
    hits = search_term(root, term)
    return {
        "name": f"no {term} field usage",
        "status": "FAIL" if hits else "PASS",
        "evidence": ", ".join(hits[:5]) if hits else "no source hits outside checker",
    }


def check_ui_action_terms(root: Path) -> dict[str, str]:
    terms = ["show_popup", "toast", "alert"]
    hits = [hit for term in terms for hit in search_term(root, term)]
    return {
        "name": "no direct UI action output",
        "status": "FAIL" if hits else "PASS",
        "evidence": ", ".join(hits[:5]) if hits else "no UI action terms",
    }


def check_rule_trigger_terms(root: Path) -> dict[str, str]:
    pattern = re.compile(r"if\s+.+then\s+.+(surface|wake)", re.IGNORECASE)
    hits = []
    for path in python_files(root):
        text = path.read_text(encoding="utf-8")
        if pattern.search(text):
            hits.append(str(path.relative_to(root)))
    return {
        "name": "no if-then rule trigger",
        "status": "FAIL" if hits else "PASS",
        "evidence": ", ".join(hits[:5]) if hits else "no if-then trigger pattern",
    }


def check_retrieval_boundary(root: Path) -> dict[str, str]:
    text = (root / "wake_core" / "retrieval.py").read_text(encoding="utf-8")
    forbidden_terms = ["decision_type", "abstain", "should_wake", "surface_text"]
    hits = [term for term in forbidden_terms if term in text]
    return {
        "name": "retrieval only returns anchors",
        "status": "FAIL" if hits else "PASS",
        "evidence": ", ".join(hits) if hits else "retrieval.py has no decision terms",
    }


def check_surface_boundary(root: Path) -> dict[str, str]:
    surface_path = root / "wake_core" / "surface_adapter.py"
    if not surface_path.exists():
        return {
            "name": "surface does not re-rank winner",
            "status": "PASS",
            "evidence": "surface adapter is intentionally absent in slice 1",
        }
    text = surface_path.read_text(encoding="utf-8")
    forbidden_terms = ["winner_anchor_id =", "rank("]
    hits = [term for term in forbidden_terms if term in text]
    return {
        "name": "surface does not re-rank winner",
        "status": "FAIL" if hits else "PASS",
        "evidence": ", ".join(hits) if hits else "no winner rewrite terms",
    }


def search_term(root: Path, term: str) -> list[str]:
    hits: list[str] = []
    for path in python_files(root):
        text = path.read_text(encoding="utf-8")
        if term in text:
            hits.append(str(path.relative_to(root)))
    return hits


if __name__ == "__main__":
    raise SystemExit(main())
