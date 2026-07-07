"""Audit an agent-facing completion claim for live experience evidence.

This script checks shape and evidence references. It does not decide whether
the experience is good; it prevents completion claims that only cite fixtures,
local audits, or empty placeholders.
"""

import argparse
import json
import sys
from pathlib import Path


REQUIRED_FIELDS = [
    "schema_version",
    "capability",
    "user_scenario",
    "live_input_ref",
    "agent_trace_ref",
    "user_visible_output_ref",
    "fresh_runtime_artifact",
    "negative_case_report",
    "not_fixture_only",
]


def parse_args():
    parser = argparse.ArgumentParser(description="Audit an experience completion claim JSON.")
    parser.add_argument("--claim", required=True, help="Path to claim JSON")
    return parser.parse_args()


def load_claim(path):
    claim_path = Path(path)
    if not claim_path.exists():
        raise SystemExit(f"claim file not found: {claim_path}")
    try:
        return json.loads(claim_path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise SystemExit(f"invalid JSON in {claim_path}: {exc}") from exc


def is_empty(value):
    if value is None:
        return True
    if isinstance(value, str):
        return value.strip() == ""
    return False


def audit_claim(claim):
    failures = []
    for field in REQUIRED_FIELDS:
        if field not in claim:
            failures.append(f"missing required field: {field}")
            continue
        if field != "not_fixture_only" and is_empty(claim[field]):
            failures.append(f"empty required field: {field}")

    if claim.get("schema_version") != 0:
        failures.append("schema_version must be 0")

    if claim.get("not_fixture_only") is not True:
        failures.append("not_fixture_only must be true")

    return failures


def main():
    args = parse_args()
    claim = load_claim(args.claim)
    failures = audit_claim(claim)
    if failures:
        print("RESULT FAIL")
        for failure in failures:
            print(f"- {failure}")
        return 1
    print("RESULT PASS")
    print(f"capability={claim['capability']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())

