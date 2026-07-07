from __future__ import annotations

import argparse
import json
import statistics
from pathlib import Path
from typing import Any

from .baselines import read_jsonl, state_values_dict, state_vector, write_json, write_jsonl
from .schema import REQUIRED_STRATA


def _read_json(path: Path, default: Any = None) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def _gold_rows(run_dir: Path) -> dict[str, dict[str, Any]]:
    paths = [run_dir / "gold" / "test.jsonl", run_dir / "gold" / "test_state_t1.jsonl"]
    rows: dict[str, dict[str, Any]] = {}
    for path in paths:
        for row in read_jsonl(path):
            rows[str(row.get("transition_id"))] = row
    return rows


def _transition_rows(run_dir: Path) -> dict[str, dict[str, Any]]:
    return {str(row.get("transition_id")): row for row in read_jsonl(run_dir / "eventful_transition_dataset.jsonl")}


def _prediction_rows(run_dir: Path, candidate_id: str) -> dict[str, dict[str, Any]]:
    return {str(row.get("transition_id")): row for row in read_jsonl(run_dir / "candidate_outputs" / f"{candidate_id}.jsonl")}


def _manifest(run_dir: Path, candidate_id: str) -> dict[str, Any]:
    value = _read_json(run_dir / "candidate_manifests" / f"{candidate_id}.json", {})
    return value if isinstance(value, dict) else {}


def _recursive_error(predicted: Any, actual: Any) -> float | None:
    pred = state_vector(predicted)
    gold = state_vector(actual)
    width = min(len(pred), len(gold))
    if width == 0:
        return None
    return statistics.fmean(abs(pred[index] - gold[index]) for index in range(width))


def _feature_errors(predicted: Any, actual: Any) -> dict[str, float]:
    pred = state_values_dict(predicted)
    gold = state_values_dict(actual)
    return {key: abs(float(pred.get(key, 0.0)) - float(gold[key])) for key in sorted(gold)}


def _error(predicted: Any, actual: Any) -> float | None:
    errors = list(_feature_errors(predicted, actual).values())
    return statistics.fmean(errors) if errors else None


def _mean(values: list[float]) -> float | None:
    return statistics.fmean(values) if values else None


def _max(values: list[float]) -> float | None:
    return max(values) if values else None


def _finding(finding_id: str, detail: str, severity: str = "research") -> dict[str, Any]:
    return {"finding_id": finding_id, "severity": severity, "detail": detail}


def _feature_summary(values: list[float]) -> dict[str, Any]:
    return {"count": len(values), "mean_abs_error": _mean(values), "max_abs_error": _max(values)}


def evaluate_run(run_dir: Path) -> dict[str, Any]:
    gold_rows = _gold_rows(run_dir)
    transition_rows = _transition_rows(run_dir)
    value_keys = sorted(
        {
            key
            for gold in gold_rows.values()
            for key in state_values_dict(gold.get("actual_state_t1")).keys()
        }
    )
    persistence_predictions = _prediction_rows(run_dir, "persistence")
    candidates: dict[str, Any] = {}
    entries: list[dict[str, Any]] = []
    strata_entries: list[dict[str, Any]] = []
    metric_variant_entries: list[dict[str, Any]] = []
    per_feature_entries: list[dict[str, Any]] = []
    value_diff_entries: list[dict[str, Any]] = []
    trace_rows: list[dict[str, Any]] = []
    for output_path in sorted((run_dir / "candidate_outputs").glob("*.jsonl")):
        candidate_id = output_path.stem
        manifest = _manifest(run_dir, candidate_id)
        if manifest.get("candidate_kind") == "external_gui_trace":
            continue
        errors: list[float] = []
        recursive_errors: list[float] = []
        first_transition_id: str | None = None
        strata_errors: dict[str, list[float]] = {key: [] for key in REQUIRED_STRATA}
        feature_errors: dict[str, list[float]] = {key: [] for key in value_keys}
        diff_from_persistence: dict[str, list[float]] = {key: [] for key in value_keys}
        for row in read_jsonl(output_path):
            gold = gold_rows.get(str(row.get("transition_id")))
            if not gold:
                continue
            if first_transition_id is None:
                first_transition_id = str(row.get("transition_id"))
            value = _error(row.get("predicted_state_t1"), gold.get("actual_state_t1"))
            recursive_value = _recursive_error(row.get("predicted_state_t1"), gold.get("actual_state_t1"))
            if recursive_value is not None:
                recursive_errors.append(recursive_value)
            if value is not None:
                errors.append(value)
                feature_values = _feature_errors(row.get("predicted_state_t1"), gold.get("actual_state_t1"))
                for key, feature_value in feature_values.items():
                    feature_errors.setdefault(key, []).append(feature_value)
                persistence = persistence_predictions.get(str(row.get("transition_id")))
                if persistence:
                    persistence_diff = _feature_errors(row.get("predicted_state_t1"), persistence.get("predicted_state_t1"))
                    for key, diff_value in persistence_diff.items():
                        diff_from_persistence.setdefault(key, []).append(diff_value)
                transition = transition_rows.get(str(row.get("transition_id")), {})
                mechanical = transition.get("mechanical_strata") if isinstance(transition.get("mechanical_strata"), dict) else {}
                for stratum in REQUIRED_STRATA:
                    if mechanical.get(stratum) == "yes":
                        strata_errors[stratum].append(value)
                trace_rows.append(
                    {
                        "candidate_id": candidate_id,
                        "transition_id": row.get("transition_id"),
                        "one_step_error": value,
                        "mechanical_strata": mechanical,
                        "error_decomposition": {
                            "state_values_l1_mean": value,
                            "recursive_state_object_l1_mean": recursive_value,
                            "feature_abs_errors": feature_values,
                        },
                    }
                )
        stratum_means = {key: _mean(values) for key, values in strata_errors.items()}
        non_stable_values = [value for key, value in stratum_means.items() if key != "stable_no_change" and value is not None]
        eventful_primary_score = _mean(non_stable_values)
        one_step = _mean(errors)
        candidates[candidate_id] = {
            "prediction_count": len(errors),
            "metrics": {
                "one_step_error_mean": one_step,
                "one_step_error_max": max(errors) if errors else None,
                "eventful_primary_score": eventful_primary_score,
                "recursive_state_object_one_step_error_mean": _mean(recursive_errors),
            },
        }
        entry = {
            "candidate_id": candidate_id,
            "status": str(manifest.get("status") or "available"),
            "dependency_status": str(manifest.get("dependency_status") or manifest.get("status") or "available"),
            "integrated": bool(manifest.get("integrated")),
            "candidate_kind": manifest.get("candidate_kind"),
            "transition_model_family": manifest.get("transition_model_family"),
            "transition_id": first_transition_id,
            "prediction_count": len(errors),
            "one_step_error": one_step,
            "recursive_state_object_one_step_error": _mean(recursive_errors),
            "eventful_primary_score": eventful_primary_score,
            "primary_score": eventful_primary_score if eventful_primary_score is not None else one_step,
        }
        entries.append(entry)
        strata_entries.append({"candidate_id": candidate_id, **stratum_means})
        metric_variant_entries.append(
            {
                "candidate_id": candidate_id,
                "values_only_one_step_error": one_step,
                "values_only_eventful_primary_score": eventful_primary_score,
                "recursive_state_object_one_step_error": _mean(recursive_errors),
            }
        )
        per_feature_entries.append(
            {
                "candidate_id": candidate_id,
                "features": {key: _feature_summary(values) for key, values in sorted(feature_errors.items())},
            }
        )
        diff_values = [value for values in diff_from_persistence.values() for value in values]
        value_diff_entries.append(
            {
                "candidate_id": candidate_id,
                "mean_abs_delta_from_persistence": _mean(diff_values),
                "copy_like_prediction_ratio": (
                    sum(1 for value in diff_values if value <= 0.001) / len(diff_values)
                    if diff_values
                    else None
                ),
                "features": {
                    key: {
                        "count": len(values),
                        "changed_count": sum(1 for value in values if value > 0.001),
                        "mean_abs_delta_from_persistence": _mean(values),
                        "max_abs_delta_from_persistence": _max(values),
                    }
                    for key, values in sorted(diff_from_persistence.items())
                },
            }
        )
    probe_report = _read_json(run_dir / "external_probe_report.json", {})
    persistence_score = next((entry.get("eventful_primary_score") for entry in entries if entry["candidate_id"] == "persistence"), None)
    persistence_overall = next((entry.get("one_step_error") for entry in entries if entry["candidate_id"] == "persistence"), None)
    challengers = [
        entry
        for entry in entries
        if entry["candidate_id"] not in {"persistence", "mean_delta"}
        and entry.get("eventful_primary_score") is not None
        and persistence_score is not None
        and float(entry["eventful_primary_score"]) <= float(persistence_score) * 0.9
    ]
    predictive_gate_status = "round2_predictive_gate_passed" if challengers else "round2_predictive_gate_failed"
    findings: list[dict[str, Any]] = []
    if not challengers:
        findings.append(_finding("learned_or_external_candidates_did_not_beat_persistence_on_eventful_primary_score", "No learned or external candidate beat persistence by >= 10% on the non-stable eventful macro score."))
    external_results = probe_report.get("results") if isinstance(probe_report.get("results"), dict) else {}
    usable_external_predictive = [
        candidate_id
        for candidate_id in ("torchrl_rssm", "torchrl_rssm_real", "pretrained_embedding_sequence")
        if isinstance(external_results.get(candidate_id), dict) and external_results[candidate_id].get("integrated") is True
    ]
    if not usable_external_predictive:
        findings.append(_finding("external_predictive_candidates_unusable", "No external predictive candidate passed RP-0 usability."))
    for entry in entries:
        if entry["candidate_id"] == "persistence":
            continue
        overall = entry.get("one_step_error")
        eventful = entry.get("eventful_primary_score")
        if (
            persistence_score is not None
            and persistence_overall is not None
            and overall is not None
            and eventful is not None
            and float(overall) < float(persistence_overall)
            and float(eventful) >= float(persistence_score)
        ):
            findings.append(_finding("stable_rows_masked_failure", f"{entry['candidate_id']} looks better overall but not on eventful strata."))
    entries.sort(key=lambda item: float(item.get("primary_score") if item.get("primary_score") is not None else 999999.0))
    report = {
        "schema_version": "cozmio_round2_eventful_external_scores_v1",
        "run_id": run_dir.name,
        "candidates": candidates,
        "external_probe_summary": probe_report.get("summary", {}),
        "predictive_gate_status": predictive_gate_status,
    }
    write_json(run_dir / "scores.json", report)
    write_json(
        run_dir / "leaderboard.json",
        {
            "schema_version": "cozmio_round2_eventful_external_leaderboard_v1",
            "run_id": run_dir.name,
            "predictive_gate_status": predictive_gate_status,
            "primary_score": "eventful_primary_score",
            "entries": entries,
            "thinker_gate": {"locked": True, "reason": "Round 2 does not unlock Thinker A/B.", "llm_calls_made": 0},
            "llm_calls_made": 0,
        },
    )
    write_json(
        run_dir / "evaluation_vector_schema.json",
        {
            "schema_version": "cozmio_round2_evaluation_vector_schema_v1",
            "primary_vector_source": "state.values",
            "primary_value_keys": value_keys,
            "excluded_auxiliary_paths": ["round2_vector", "round2_vector_hash"],
            "diagnostic_metric_variants_ref": "metric_variant_scores.json",
        },
    )
    write_json(
        run_dir / "metric_variant_scores.json",
        {
            "schema_version": "cozmio_round2_metric_variant_scores_v1",
            "primary_metric": "values_only_eventful_primary_score",
            "entries": metric_variant_entries,
        },
    )
    write_json(
        run_dir / "per_feature_error_by_candidate.json",
        {
            "schema_version": "cozmio_round2_per_feature_error_by_candidate_v1",
            "primary_vector_source": "state.values",
            "entries": per_feature_entries,
        },
    )
    write_json(
        run_dir / "candidate_value_diff_summary.json",
        {
            "schema_version": "cozmio_round2_candidate_value_diff_summary_v1",
            "baseline_candidate_id": "persistence",
            "entries": value_diff_entries,
        },
    )
    write_json(
        run_dir / "strata_scores.json",
        {
            "schema_version": "cozmio_round2_eventful_external_strata_scores_v1",
            "run_id": run_dir.name,
            "required_strata": list(REQUIRED_STRATA),
            "entries": strata_entries,
        },
    )
    write_json(run_dir / "failure_findings.json", {"schema_version": "cozmio_round2_failure_findings_v1", "findings": findings})
    write_jsonl(run_dir / "evaluation_trace.jsonl", trace_rows)
    return report


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", required=True)
    args = parser.parse_args()
    evaluate_run(Path(args.run_dir))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
