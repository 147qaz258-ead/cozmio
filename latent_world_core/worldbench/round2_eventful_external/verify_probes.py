from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

from .baselines import read_jsonl, write_json
from .gui_action_trace_probe import ALLOWED_ACTIONS


FAILURE_STATUSES = {"failed_dependency", "interface_mismatch", "skipped_by_config", "dependency_unavailable"}
SUCCESS_STATUSES = {"usable_read_only_trace", "usable_external_probe"}


def _read_json(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    with path.open("r", encoding="utf-8") as handle:
        value = json.load(handle)
    return value if isinstance(value, dict) else {}


def _artifact_readable(path_text: str) -> tuple[bool, int]:
    path = Path(path_text)
    if not path.exists():
        return False, 0
    rows = read_jsonl(path)
    return True, len(rows)


def _gui_actions_allowed(path_text: str) -> bool:
    path = Path(path_text)
    for row in read_jsonl(path):
        for action in row.get("actions", []):
            if not isinstance(action, dict) or action.get("action") not in ALLOWED_ACTIONS:
                return False
            if action.get("action") in {"click", "type", "file_write", "memory_write", "desktop_control"}:
                return False
        if row.get("desktop_control_executed") is True:
            return False
    return True


def verify_probe_dir(probe_dir: Path) -> dict[str, Any]:
    results: dict[str, Any] = {}
    for result_path in sorted((probe_dir / "probe_results").glob("*.json")):
        raw = _read_json(result_path)
        candidate_id = str(raw.get("candidate_id") or result_path.stem)
        artifact_readable, artifact_rows = _artifact_readable(str(raw.get("artifact_path") or ""))
        status = str(raw.get("status") or "")
        imported = raw.get("imported") is True
        sealed_input_consumed = raw.get("sealed_input_consumed") is True
        verifier_readable = artifact_readable and artifact_rows > 0
        allowed = True
        if candidate_id == "gui_action_trace":
            allowed = _gui_actions_allowed(str(raw.get("artifact_path") or ""))
        integrated = bool(
            status in SUCCESS_STATUSES
            and status not in FAILURE_STATUSES
            and imported
            and sealed_input_consumed
            and verifier_readable
            and allowed
        )
        results[candidate_id] = {
            "status": status,
            "integrated": integrated,
            "imported": imported,
            "sealed_input_consumed": sealed_input_consumed,
            "artifact_readable": artifact_readable,
            "artifact_rows": artifact_rows,
            "official_verifier_read": True,
            "allowed_gui_actions": allowed,
            "reason": raw.get("reason"),
        }
    report = {
        "schema_version": "cozmio_round2_external_probe_verify_report_v1",
        "probe_dir": str(probe_dir),
        "results": results,
        "summary": {
            "candidate_count": len(results),
            "integrated_count": sum(1 for row in results.values() if row.get("integrated") is True),
            "failure_statuses_force_integrated_false": sorted(FAILURE_STATUSES),
        },
    }
    write_json(probe_dir / "verify_probe_report.json", report)
    return report


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--probe-dir", default="verification/worldbench/round2_eventful_external/probes")
    args = parser.parse_args()
    report = verify_probe_dir(Path(args.probe_dir))
    print(json.dumps(report["summary"], sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
