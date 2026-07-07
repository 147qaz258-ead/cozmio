from __future__ import annotations

import argparse
import json
import time
from pathlib import Path
from typing import Any


REQUIRED_ARTIFACTS = (
    "run_manifest.json",
    "source_inventory.json",
    "coverage_report.json",
    "projection_freshness.json",
    "transition_dataset.jsonl",
    "visual_sidecars.jsonl",
    "provenance_refs.jsonl",
    "splits.json",
    "dataset_manifest.json",
    "candidate_inputs/test.jsonl",
    "gold/test_state_t1.jsonl",
    "scores.json",
    "strata_scores.json",
    "winner_by_stratum.json",
    "learning_curves.json",
    "coverage_failures.json",
    "failure_findings.json",
    "llm_thinker_gate.json",
)
BASELINES = {"persistence", "markov_window", "nearest_neighbor", "mean_delta"}
LEARNED = {"mlp_delta", "gru_mlp", "online_gru"}
BOUNDARY_FORBIDDEN = (
    "cozmio/src-tauri/src/recall_agent",
    "cozmio/src-tauri/src/memory_curator",
    "cozmio/src-tauri/src/main.rs",
    "cozmio/src-tauri/src/agent_query_api",
)


def read_json(path: Path, default: Any = None) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def read_jsonl(path: Path, limit: int | None = None) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    rows = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            text = line.strip()
            if not text:
                continue
            value = json.loads(text)
            if isinstance(value, dict):
                rows.append(value)
            if limit is not None and len(rows) >= limit:
                break
    return rows


def write_json(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def candidate_ids(run_dir: Path) -> tuple[set[str], set[str], set[str]]:
    manifests = {path.stem for path in (run_dir / "candidate_manifests").glob("*.json")}
    outputs = {path.stem for path in (run_dir / "candidate_outputs").glob("*.jsonl")}
    failures = {path.stem for path in (run_dir / "candidate_failures").glob("*.json")}
    return manifests, outputs, failures


def failure_findings_complete(value: dict[str, Any]) -> bool:
    if value.get("status") != "complete_reproducible_findings":
        return False
    findings = value.get("findings")
    reproduction = value.get("reproduction")
    return isinstance(findings, list) and len(findings) > 0 and isinstance(reproduction, dict) and bool(reproduction.get("commands"))


def learned_signal_passed(scores: dict[str, Any]) -> bool:
    candidates = scores.get("candidates") if isinstance(scores.get("candidates"), dict) else {}
    persistence = candidates.get("persistence", {}).get("metrics", {}).get("one_step_error_mean")
    if not isinstance(persistence, (int, float)):
        return False
    for candidate_id in LEARNED:
        score = candidates.get(candidate_id, {}).get("metrics", {}).get("one_step_error_mean")
        if isinstance(score, (int, float)) and score <= persistence * 0.85:
            return True
    return False


def has_visual_refs(rows: list[dict[str, Any]]) -> bool:
    for row in rows:
        observation = row.get("observation_t") if isinstance(row.get("observation_t"), dict) else {}
        refs = row.get("source_refs") if isinstance(row.get("source_refs"), dict) else {}
        if observation.get("visual_ref") or refs.get("visual_ref"):
            return True
    return False


def verify_round1(run_dir: Path, max_age_hours: float | None = None) -> dict[str, Any]:
    root = run_dir.resolve()
    failures: list[str] = []
    warnings: list[str] = []
    missing = [ref for ref in REQUIRED_ARTIFACTS if not (root / ref).exists()]
    failures.extend(f"missing_required_artifact:{ref}" for ref in missing)
    if max_age_hours is not None and (root / "run_manifest.json").exists():
        age = (time.time() - (root / "run_manifest.json").stat().st_mtime) / 3600.0
        if age > max_age_hours:
            warnings.append(f"run_manifest_age_hours:{age:.2f}")

    manifest = read_json(root / "run_manifest.json", {})
    inventory = read_json(root / "source_inventory.json", {})
    coverage = read_json(root / "coverage_report.json", {})
    scores = read_json(root / "scores.json", {})
    findings = read_json(root / "failure_findings.json", {})
    thinker = read_json(root / "llm_thinker_gate.json", {})
    transitions = read_jsonl(root / "transition_dataset.jsonl", limit=256)
    manifests, outputs, candidate_failures = candidate_ids(root)

    changed_paths = manifest.get("changed_files") if isinstance(manifest.get("changed_files"), list) else []
    for path in changed_paths:
        normalized = str(path).replace("\\", "/")
        if any(normalized.startswith(prefix) for prefix in BOUNDARY_FORBIDDEN):
            failures.append(f"boundary_violation:{normalized}")
    boundary_report = read_json(root / "boundary_violation.json", {})
    if boundary_report.get("violations"):
        failures.append("boundary_violation_artifact_present")

    source_classes = set(coverage.get("source_classes") or [])
    if coverage.get("smoke_only") is not True and source_classes and source_classes <= {"ocr_lines", "ocr_text"}:
        failures.append("ocr_only_full_run_false_success")
    if int(inventory.get("visual_files") or coverage.get("local_visual_files") or 0) > 0:
        if int(coverage.get("visual_ref_count") or 0) <= 0 or not has_visual_refs(transitions):
            failures.append("no_visual_refs_when_local_visual_files_exist")

    missing_baselines = sorted(BASELINES - outputs)
    if missing_baselines:
        failures.append("missing_or_unscored_baselines:" + ",".join(missing_baselines))
    missing_learned = sorted(LEARNED - manifests)
    if missing_learned:
        failures.append("missing_learned_candidates:" + ",".join(missing_learned))
    for candidate_id in candidate_failures:
        if not (root / "candidate_failures" / f"{candidate_id}.json").exists():
            failures.append(f"{candidate_id}:failure_record_missing")

    if not failure_findings_complete(findings):
        failures.append("absent_or_incomplete_failure_findings")
    if thinker.get("locked") is not True:
        failures.append("thinker_gate_not_locked")

    if not learned_signal_passed(scores) and not failure_findings_complete(findings):
        failures.append("learned_candidates_lost_without_reproducible_findings")

    report = {
        "schema_version": "cozmio_predictive_round1_verify_report_v2",
        "status": "pass" if not failures else "fail",
        "run_dir": str(root),
        "required_artifacts_checked": list(REQUIRED_ARTIFACTS),
        "baseline_outputs": sorted(outputs & BASELINES),
        "learned_manifests": sorted(manifests & LEARNED),
        "candidate_failure_records": sorted(candidate_failures),
        "learned_signal_passed": learned_signal_passed(scores),
        "failure_findings_complete": failure_findings_complete(findings),
        "failures": failures,
        "warnings": warnings,
    }
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Strict verifier for WorldCore Predictive Candidate Round 1")
    parser.add_argument("--run", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    parser.add_argument("--max-age-hours", type=float)
    args = parser.parse_args()
    report = verify_round1(args.run, args.max_age_hours)
    if args.out:
        write_json(args.out, report)
    print(json.dumps(report, sort_keys=True, ensure_ascii=False))
    raise SystemExit(0 if report["status"] == "pass" else 1)


if __name__ == "__main__":
    main()
