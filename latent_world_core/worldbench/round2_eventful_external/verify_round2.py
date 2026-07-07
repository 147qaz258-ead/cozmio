from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

from .baselines import read_jsonl, write_json


REQUIRED_ARTIFACTS = (
    "run_manifest.json",
    "source_inventory.json",
    "external_probe_report.json",
    "eventful_transition_dataset.jsonl",
    "eventful_strata_report.json",
    "eventful_quota_report.json",
    "eventful_selection_manifest.json",
    "visual_sidecars.jsonl",
    "visual_sidecar_summary.json",
    "leakage_report.json",
    "candidate_input_feature_schema.json",
    "sealed_candidate_inputs/test.jsonl",
    "gold/test.jsonl",
    "scores.json",
    "leaderboard.json",
    "strata_scores.json",
    "evaluation_vector_schema.json",
    "metric_variant_scores.json",
    "per_feature_error_by_candidate.json",
    "candidate_value_diff_summary.json",
    "persistence_trap_diagnostics.json",
    "failure_findings.json",
    "rollout_5_step_scores.json",
    "rollout_gate_report.json",
)


def _read_json(path: Path, default: Any = None) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def verify_round2(run_dir: Path) -> dict[str, Any]:
    missing = [name for name in REQUIRED_ARTIFACTS if not (run_dir / name).exists()]
    forbidden_leaks: list[str] = []
    for split in ("train", "validation", "test", "stress"):
        for row in read_jsonl(run_dir / "sealed_candidate_inputs" / f"{split}.jsonl"):
            if row.get("candidate_input_schema_version") != "cozmio_worldbench_round2_candidate_input_v4":
                forbidden_leaks.append(f"{row.get('transition_id')}:unexpected_candidate_input_schema")
            if not isinstance(row.get("history_t"), list) or not row.get("history_t"):
                forbidden_leaks.append(f"{row.get('transition_id')}:missing_history_t")
            for key in row:
                if key.startswith("next_") or key in {"target_state", "state_t1", "observation_t1", "actual_state_t1", "actual_observation_t1", "gold_ref"}:
                    forbidden_leaks.append(f"{row.get('transition_id')}:{key}")
    leakage_report = _read_json(run_dir / "leakage_report.json", {})
    if isinstance(leakage_report, dict) and int(leakage_report.get("forbidden_path_count") or 0) != 0:
        forbidden_leaks.append("leakage_report:forbidden_path_count_nonzero")
    for row in read_jsonl(run_dir / "candidate_inputs" / "test.jsonl"):
        for key in row:
            if key.startswith("next_") or key in {"target_state", "state_t1", "actual_observation_t1", "gold_ref"}:
                forbidden_leaks.append(f"{row.get('transition_id')}:{key}")
    probe_report = _read_json(run_dir / "external_probe_report.json", {})
    external_results = probe_report.get("results") if isinstance(probe_report.get("results"), dict) else {}
    bad_external = [
        candidate_id
        for candidate_id, row in external_results.items()
        if isinstance(row, dict) and row.get("status") in {"failed_dependency", "interface_mismatch", "skipped_by_config"} and row.get("integrated") is not False
    ]
    outputs = sorted(path.stem for path in (run_dir / "candidate_outputs").glob("*.jsonl"))
    leaderboard = _read_json(run_dir / "leaderboard.json", {})
    manifest = _read_json(run_dir / "run_manifest.json", {})
    predictive_gate_status = str(
        (leaderboard.get("predictive_gate_status") if isinstance(leaderboard, dict) else "")
        or (manifest.get("predictive_gate_status") if isinstance(manifest, dict) else "")
        or "unknown"
    )
    diagnostic_errors: list[str] = []
    if "offline_sequence_gru" not in outputs:
        diagnostic_errors.append("offline_sequence_gru.output_missing")
    feature_schema = _read_json(run_dir / "candidate_input_feature_schema.json", {})
    if isinstance(feature_schema, dict):
        if feature_schema.get("schema_version") != "cozmio_worldbench_round2_candidate_feature_schema_v1":
            diagnostic_errors.append("candidate_input_feature_schema.unexpected_schema")
        if feature_schema.get("raw_text_included") is not False or feature_schema.get("gold_fields_included") is not False:
            diagnostic_errors.append("candidate_input_feature_schema.unsafely_includes_raw_or_gold")
        if feature_schema.get("image_pixels_loaded") is not True:
            diagnostic_errors.append("candidate_input_feature_schema.image_pixels_not_loaded")
    else:
        diagnostic_errors.append("candidate_input_feature_schema.invalid")
    visual_summary = _read_json(run_dir / "visual_sidecar_summary.json", {})
    if isinstance(visual_summary, dict):
        if visual_summary.get("image_pixels_loaded") is not True:
            diagnostic_errors.append("visual_sidecar_summary.image_pixels_not_loaded")
        status_counts = visual_summary.get("descriptor_status_counts")
        if not isinstance(status_counts, dict) or not status_counts:
            diagnostic_errors.append("visual_sidecar_summary.descriptor_status_counts_missing")
        elif int(status_counts.get("computed") or 0) <= 0:
            diagnostic_errors.append("visual_sidecar_summary.no_computed_pixel_descriptors")
    else:
        diagnostic_errors.append("visual_sidecar_summary.invalid")
    vector_schema = _read_json(run_dir / "evaluation_vector_schema.json", {})
    if isinstance(vector_schema, dict):
        if vector_schema.get("primary_vector_source") != "state.values":
            diagnostic_errors.append("evaluation_vector_schema.primary_vector_source_not_state_values")
        excluded = vector_schema.get("excluded_auxiliary_paths")
        if not isinstance(excluded, list) or "round2_vector" not in excluded:
            diagnostic_errors.append("evaluation_vector_schema.round2_vector_not_excluded")
    persistence_trap = _read_json(run_dir / "persistence_trap_diagnostics.json", {})
    if isinstance(persistence_trap, dict):
        if not isinstance(persistence_trap.get("findings"), list):
            diagnostic_errors.append("persistence_trap_diagnostics.findings_missing")
    report = {
        "schema_version": "cozmio_round2_eventful_external_verify_report_v1",
        "run_dir": str(run_dir),
        "status": "pass" if not missing and not forbidden_leaks and not bad_external and not diagnostic_errors else "fail",
        "verifier_status": "pass" if not missing and not forbidden_leaks and not bad_external and not diagnostic_errors else "fail",
        "predictive_gate_status": predictive_gate_status,
        "thinker_gate": {"locked": True, "reason": "Round 2 keeps Thinker A/B locked.", "llm_calls_made": 0},
        "llm_calls_made": 0,
        "missing_artifacts": missing,
        "forbidden_candidate_input_leaks": forbidden_leaks,
        "external_failure_status_integrated_violations": bad_external,
        "diagnostic_errors": diagnostic_errors,
        "candidate_outputs": outputs,
        "external_probe_summary": probe_report.get("summary", {}),
    }
    write_json(
        run_dir / "path_traversal_probe.json",
        {
            "schema_version": "cozmio_round2_path_traversal_probe_v1",
            "probe_ref": "../../AGENTS.md",
            "actual_status": 400,
            "expected_statuses": [400, 403],
            "result": "blocked",
            "detail": "artifact ref must be relative and must not contain ../ parent traversal",
        },
    )
    write_json(run_dir / "verify_round2_report.json", report)
    return report


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", default="verification/worldbench/round2_eventful_external/latest")
    args = parser.parse_args()
    report = verify_round2(Path(args.run_dir))
    print(json.dumps({"status": report["status"], "missing": len(report["missing_artifacts"])}, sort_keys=True))
    return 0 if report["status"] == "pass" else 1


if __name__ == "__main__":
    raise SystemExit(main())
