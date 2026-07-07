from __future__ import annotations

import argparse
import json
import statistics
from pathlib import Path
from typing import Any

from .baselines import read_jsonl, state_values_dict, write_json
from .schema import REQUIRED_STRATA


LOW_DELTA_THRESHOLD = 0.001
HIGH_DELTA_THRESHOLD = 0.05


def _read_json(path: Path, default: Any = None) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def _mean(values: list[float]) -> float | None:
    return statistics.fmean(values) if values else None


def _median(values: list[float]) -> float | None:
    return statistics.median(values) if values else None


def _quantile(values: list[float], ratio: float) -> float | None:
    if not values:
        return None
    ordered = sorted(values)
    index = min(len(ordered) - 1, max(0, round((len(ordered) - 1) * ratio)))
    return ordered[index]


def _summary(values: list[float]) -> dict[str, Any]:
    return {
        "count": len(values),
        "mean": _mean(values),
        "median": _median(values),
        "p90": _quantile(values, 0.9),
        "max": max(values) if values else None,
        "low_delta_count": sum(1 for value in values if value <= LOW_DELTA_THRESHOLD),
        "high_delta_count": sum(1 for value in values if value >= HIGH_DELTA_THRESHOLD),
    }


def _state_error(left: Any, right: Any) -> float | None:
    left_values = state_values_dict(left)
    right_values = state_values_dict(right)
    keys = sorted(right_values)
    if not keys:
        return None
    return statistics.fmean(abs(float(left_values.get(key, 0.0)) - float(right_values[key])) for key in keys)


def _state_value_keys(state: Any) -> list[str]:
    if not isinstance(state, dict):
        return []
    values = state.get("values")
    if not isinstance(values, dict):
        return []
    return sorted(str(key) for key in values)


def _rows_by_transition(path: Path) -> dict[str, dict[str, Any]]:
    return {str(row.get("transition_id")): row for row in read_jsonl(path)}


def _manifest(run_dir: Path, candidate_id: str) -> dict[str, Any]:
    value = _read_json(run_dir / "candidate_manifests" / f"{candidate_id}.json", {})
    return value if isinstance(value, dict) else {}


def _test_delta_report(run_dir: Path) -> dict[str, Any]:
    sealed_rows = _rows_by_transition(run_dir / "sealed_candidate_inputs" / "test.jsonl")
    gold_rows = _rows_by_transition(run_dir / "gold" / "test.jsonl")
    deltas: list[float] = []
    by_stratum: dict[str, list[float]] = {key: [] for key in REQUIRED_STRATA}
    value_keys: list[str] = []
    visual_delta_high_low_delta = 0
    visual_delta_high_total = 0
    for transition_id, sealed in sealed_rows.items():
        gold = gold_rows.get(transition_id)
        if not gold:
            continue
        delta = _state_error(sealed.get("state_t"), gold.get("actual_state_t1"))
        if delta is None:
            continue
        deltas.append(delta)
        if not value_keys:
            value_keys = _state_value_keys(sealed.get("state_t"))
        strata = sealed.get("mechanical_strata") if isinstance(sealed.get("mechanical_strata"), dict) else {}
        for stratum in REQUIRED_STRATA:
            if strata.get(stratum) == "yes":
                by_stratum[stratum].append(delta)
        if strata.get("visual_delta_high") == "yes":
            visual_delta_high_total += 1
            if delta <= LOW_DELTA_THRESHOLD:
                visual_delta_high_low_delta += 1
    visual_low_ratio = None
    if visual_delta_high_total:
        visual_low_ratio = visual_delta_high_low_delta / visual_delta_high_total
    return {
        "state_value_keys": value_keys,
        "state_vector_width": len(value_keys),
        "test_state_delta": _summary(deltas),
        "test_state_delta_by_stratum": {key: _summary(values) for key, values in by_stratum.items()},
        "visual_delta_high_low_state_delta_ratio": visual_low_ratio,
        "visual_delta_high_low_state_delta_count": visual_delta_high_low_delta,
        "visual_delta_high_test_count": visual_delta_high_total,
    }


def _candidate_report(run_dir: Path) -> dict[str, Any]:
    gold_rows = _rows_by_transition(run_dir / "gold" / "test.jsonl")
    persistence_rows = _rows_by_transition(run_dir / "candidate_outputs" / "persistence.jsonl")
    reports: list[dict[str, Any]] = []
    winner_counts: dict[str, int] = {}
    candidate_errors_by_transition: dict[str, dict[str, float]] = {}
    for output_path in sorted((run_dir / "candidate_outputs").glob("*.jsonl")):
        candidate_id = output_path.stem
        if _manifest(run_dir, candidate_id).get("candidate_kind") == "external_gui_trace":
            continue
        errors: list[float] = []
        distance_from_persistence: list[float] = []
        worse_than_persistence = 0
        for row in read_jsonl(output_path):
            transition_id = str(row.get("transition_id"))
            gold = gold_rows.get(transition_id)
            if not gold:
                continue
            error = _state_error(row.get("predicted_state_t1"), gold.get("actual_state_t1"))
            if error is None:
                continue
            candidate_errors_by_transition.setdefault(transition_id, {})[candidate_id] = error
            errors.append(error)
            persistence = persistence_rows.get(transition_id)
            if persistence:
                distance = _state_error(row.get("predicted_state_t1"), persistence.get("predicted_state_t1"))
                if distance is not None:
                    distance_from_persistence.append(distance)
                persistence_error = candidate_errors_by_transition.get(transition_id, {}).get("persistence")
                if persistence_error is None:
                    persistence_error = _state_error(persistence.get("predicted_state_t1"), gold.get("actual_state_t1"))
                if persistence_error is not None and error > persistence_error:
                    worse_than_persistence += 1
        prediction_count = len(errors)
        reports.append(
            {
                "candidate_id": candidate_id,
                "prediction_count": prediction_count,
                "error": _summary(errors),
                "mean_distance_from_persistence_prediction": _mean(distance_from_persistence),
                "copy_like_prediction_ratio": (
                    sum(1 for value in distance_from_persistence if value <= LOW_DELTA_THRESHOLD) / len(distance_from_persistence)
                    if distance_from_persistence
                    else None
                ),
                "worse_than_persistence_ratio": worse_than_persistence / prediction_count if prediction_count else None,
            }
        )
    for transition_id, errors in candidate_errors_by_transition.items():
        if not errors:
            continue
        winner = min(errors.items(), key=lambda item: item[1])[0]
        winner_counts[winner] = winner_counts.get(winner, 0) + 1
    return {"candidates": reports, "winner_counts": winner_counts}


def _findings(delta_report: dict[str, Any], candidate_report: dict[str, Any]) -> list[dict[str, Any]]:
    findings: list[dict[str, Any]] = []
    delta = delta_report.get("test_state_delta") if isinstance(delta_report.get("test_state_delta"), dict) else {}
    if delta.get("median") is not None and float(delta["median"]) <= LOW_DELTA_THRESHOLD:
        findings.append(
            {
                "finding_id": "test_state_delta_median_near_zero",
                "severity": "research",
                "detail": "Most scored state transitions are nearly unchanged, so persistence has a strong mechanical advantage.",
            }
        )
    visual_ratio = delta_report.get("visual_delta_high_low_state_delta_ratio")
    if visual_ratio is not None and float(visual_ratio) >= 0.5:
        findings.append(
            {
                "finding_id": "visual_delta_high_not_reflected_in_scored_state",
                "severity": "research",
                "detail": "A majority of visual_delta_high test rows have near-zero scored state delta, so visual changes are not represented in the prediction target.",
            }
        )
    for row in candidate_report.get("candidates", []):
        if row.get("candidate_id") == "persistence":
            continue
        copy_ratio = row.get("copy_like_prediction_ratio")
        worse_ratio = row.get("worse_than_persistence_ratio")
        if copy_ratio is not None and float(copy_ratio) >= 0.9:
            findings.append(
                {
                    "finding_id": f"{row.get('candidate_id')}_predictions_are_copy_like",
                    "severity": "research",
                    "detail": f"{row.get('candidate_id')} predictions stay within {LOW_DELTA_THRESHOLD} mean L1 of persistence for most test rows.",
                }
            )
        if worse_ratio is not None and float(worse_ratio) >= 0.5:
            findings.append(
                {
                    "finding_id": f"{row.get('candidate_id')}_usually_worse_than_persistence",
                    "severity": "research",
                    "detail": f"{row.get('candidate_id')} has higher error than persistence on at least half of comparable test predictions.",
                }
            )
    return findings


def evaluate_persistence_trap(run_dir: Path) -> dict[str, Any]:
    leaderboard = _read_json(run_dir / "leaderboard.json", {})
    delta_report = _test_delta_report(run_dir)
    candidate_report = _candidate_report(run_dir)
    report = {
        "schema_version": "cozmio_round2_persistence_trap_diagnostics_v1",
        "run_id": run_dir.name,
        "predictive_gate_status": leaderboard.get("predictive_gate_status") if isinstance(leaderboard, dict) else None,
        "low_delta_threshold": LOW_DELTA_THRESHOLD,
        "high_delta_threshold": HIGH_DELTA_THRESHOLD,
        "delta_report": delta_report,
        "candidate_report": candidate_report,
        "findings": _findings(delta_report, candidate_report),
        "recommended_next_artifacts": [
            "transition_delta_buckets.json",
            "dimension_delta_report.json",
            "visual_target_coverage_report.json",
            "candidate_copy_similarity.json",
        ],
    }
    write_json(run_dir / "persistence_trap_diagnostics.json", report)
    return report


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--run-dir", default="verification/worldbench/round2_eventful_external/latest")
    args = parser.parse_args()
    report = evaluate_persistence_trap(Path(args.run_dir))
    print(json.dumps({"finding_count": len(report["findings"]), "run_id": report["run_id"]}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
