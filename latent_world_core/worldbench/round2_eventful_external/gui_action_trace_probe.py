from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import Any

from .baselines import now_iso, read_jsonl, stable_hash, write_json, write_jsonl


CANDIDATE_ID = "gui_action_trace"
ALLOWED_ACTIONS = {"no_action", "inspect_ref", "read_evidence_ref", "proposed_next_observation_hint"}
DEPENDENCIES = ("openhands", "agent_s", "browser_use")


def _trace_for(row: dict[str, Any]) -> dict[str, Any]:
    visual_ref = row.get("observation_t", {}).get("visual_ref") if isinstance(row.get("observation_t"), dict) else None
    if visual_ref:
        action = "inspect_ref"
        argument = {"ref": visual_ref}
    else:
        action = "no_action"
        argument = {}
    return {
        "candidate_id": CANDIDATE_ID,
        "transition_id": row.get("transition_id"),
        "sealed_input_hash": stable_hash(row),
        "actions": [{"action": action, "argument": argument}],
        "allowed_action_set": sorted(ALLOWED_ACTIONS),
        "desktop_control_executed": False,
    }


def run_probe(sealed_inputs_path: Path, out_dir: Path) -> dict[str, Any]:
    rows = read_jsonl(sealed_inputs_path)
    dependency_status = {}
    for name in DEPENDENCIES:
        spec = importlib.util.find_spec(name)
        dependency_status[name] = {"imported": spec is not None, "origin": str(spec.origin) if spec and spec.origin else ""}
    imported = any(item["imported"] for item in dependency_status.values())
    status = "usable_read_only_trace" if imported else "failed_dependency"
    ready_for_verifier = bool(imported and rows)
    reason = "read-only GUI trace produced without desktop control" if ready_for_verifier else "no supported GUI trace dependency is importable"
    output_path = out_dir / "probe_outputs" / f"{CANDIDATE_ID}.jsonl"
    result_path = out_dir / "probe_results" / f"{CANDIDATE_ID}.json"
    log_path = out_dir / "probe_logs" / f"{CANDIDATE_ID}.log"
    write_jsonl(output_path, [_trace_for(row) for row in rows[:3]])
    log_path.parent.mkdir(parents=True, exist_ok=True)
    log_path.write_text(reason + "\n", encoding="utf-8")
    result = {
        "candidate_id": CANDIDATE_ID,
        "probe_kind": "gui_read_only_action_trace",
        "status": status,
        "integrated": False,
        "ready_for_official_verifier": ready_for_verifier,
        "imported": imported,
        "sealed_input_consumed": bool(rows),
        "artifact_path": str(output_path),
        "result_path": str(result_path),
        "log_path": str(log_path),
        "created_at": now_iso(),
        "reason": reason,
        "dependency_status": dependency_status,
        "allowed_actions": sorted(ALLOWED_ACTIONS),
    }
    write_json(result_path, result)
    return result
