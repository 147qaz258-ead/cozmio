"""Check that Situation-to-Progress verification reports exist and are valid.

This audit is intentionally lightweight. It does not decide product truth; it
checks whether future agents actually ran the default evaluation reports that
AGENTS.md requires for agent-facing work.
"""

import argparse
import json
import sys
from pathlib import Path


DEFAULT_REPORTS = [
    "verification/situation_to_progress/paired_self_test.json",
    "verification/situation_to_progress/calibration_v0_report.json",
    "verification/situation_to_progress/minimal_pairs_v0_report.json",
    "verification/situation_to_progress/minimal_pairs_zh_v0_report.json",
]


def parse_args():
    parser = argparse.ArgumentParser(
        description="Audit default Situation-to-Progress report presence."
    )
    parser.add_argument(
        "--require-project-cases",
        action="store_true",
        help="Also require repository issue project-case reports.",
    )
    return parser.parse_args()


def load_json(path):
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:
        raise ValueError(f"{path}: invalid JSON: {exc}") from exc


def main():
    args = parse_args()
    reports = list(DEFAULT_REPORTS)
    if args.require_project_cases:
        reports.extend(
            [
                "verification/situation_to_progress/project_false_green_retrieval_good_report.json",
                "verification/situation_to_progress/project_false_green_retrieval_bad_report.json",
                "verification/situation_to_progress/project_fixture_memory_good_report.json",
                "verification/situation_to_progress/project_fixture_memory_bad_report.json",
            ]
        )

    failures = []
    for report in reports:
        path = Path(report)
        if not path.exists():
            failures.append(f"missing report: {report}")
            continue
        try:
            data = load_json(path)
        except ValueError as exc:
            failures.append(str(exc))
            continue
        failed = data.get("failed")
        if isinstance(failed, int) and failed != 0:
            failures.append(f"{report}: failed={failed}")
        print(f"PASS {report}")

    if failures:
        print("RESULT FAIL")
        for failure in failures:
            print(f"- {failure}")
        return 1

    print("RESULT PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
