from __future__ import annotations

import argparse
import json
import math
import statistics
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .candidate import observation_features, state_from_sample, state_vector, target_state_from_sample


SCHEMA_VERSION = "cozmio_predictive_round1_score_v2"
REQUIRED_STRATA = (
    "all",
    "window_or_source_switch",
    "ocr_change",
    "visual_ref_present",
    "visual_descriptor_change",
    "long_gap_after_source_change",
    "repeated_mechanical_sequence",
    "high_field_delta",
    "prediction_error_spike",
)


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def read_json(path: Path, default: Any = None) -> Any:
    if not path.exists():
        return default
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def write_json(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, start=1):
            text = line.strip()
            if not text:
                continue
            value = json.loads(text)
            if not isinstance(value, dict):
                raise ValueError(f"{path}:{line_number} must be a JSON object")
            rows.append(value)
    return rows


def mean(values: list[float]) -> float | None:
    return statistics.fmean(values) if values else None


def percentile(values: list[float], ratio: float) -> float | None:
    if not values:
        return None
    ordered = sorted(values)
    index = min(len(ordered) - 1, max(0, int(round((len(ordered) - 1) * ratio))))
    return ordered[index]


def finite_float(value: Any) -> float | None:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return None
    return number if math.isfinite(number) else None


def vector_error(predicted: Any, actual: Any) -> dict[str, Any]:
    pred = state_vector(predicted)
    gold = state_vector(actual)
    length = min(len(pred), len(gold))
    if length == 0:
        return {"available": False, "mean_abs": None, "normalized": None, "length": 0}
    diffs = [abs(pred[index] - gold[index]) for index in range(length)]
    scale = max(statistics.fmean(abs(value) for value in gold[:length]), 1.0)
    return {
        "available": True,
        "mean_abs": statistics.fmean(diffs),
        "normalized": statistics.fmean(diffs) / scale,
        "length": length,
    }


def feature_error(predicted: dict[str, Any], actual: dict[str, Any]) -> dict[str, Any]:
    actual_features = observation_features(actual)
    diffs: list[float] = []
    for key, actual_value in actual_features.items():
        pred_value = finite_float(predicted.get(key))
        if pred_value is None:
            continue
        scale = max(abs(float(actual_value)), 1.0)
        diffs.append(abs(float(pred_value) - float(actual_value)) / scale)
    return {"available": bool(diffs), "mean": mean(diffs), "feature_count": len(diffs)}


def direction_accuracy(sample: dict[str, Any], prediction: dict[str, Any], actual_state: Any) -> float | None:
    current = state_vector(state_from_sample(sample))
    predicted = state_vector(prediction.get("predicted_state_t1") or prediction.get("state_pred"))
    actual = state_vector(actual_state)
    length = min(len(current), len(predicted), len(actual))
    if length == 0:
        return None
    comparable = 0
    matched = 0
    for index in range(length):
        pred_delta = predicted[index] - current[index]
        actual_delta = actual[index] - current[index]
        if abs(actual_delta) <= 1e-9 and abs(pred_delta) <= 1e-9:
            continue
        comparable += 1
        if (pred_delta >= 0) == (actual_delta >= 0):
            matched += 1
    return matched / comparable if comparable else None


def active_jaccard(predicted_state: Any, actual_state: Any) -> float | None:
    predicted = state_vector(predicted_state)
    actual = state_vector(actual_state)
    length = min(len(predicted), len(actual))
    if length == 0:
        return None
    pred_set = {index for index, value in enumerate(predicted[:length]) if abs(value) > 1e-6}
    actual_set = {index for index, value in enumerate(actual[:length]) if abs(value) > 1e-6}
    union = pred_set | actual_set
    return len(pred_set & actual_set) / len(union) if union else 1.0


def copy_match(sample: dict[str, Any], prediction: dict[str, Any]) -> bool:
    current = state_vector(state_from_sample(sample))
    predicted = state_vector(prediction.get("predicted_state_t1") or prediction.get("state_pred"))
    if not current or not predicted:
        return False
    length = min(len(current), len(predicted))
    return all(abs(current[index] - predicted[index]) <= 1e-9 for index in range(length))


def strata_for_sample(sample: dict[str, Any]) -> set[str]:
    strata = sample.get("mechanical_strata") if isinstance(sample.get("mechanical_strata"), dict) else {}
    names = {"all"}
    for key in REQUIRED_STRATA:
        if key == "all":
            continue
        if strata.get(key) is True or strata.get(key) == key:
            names.add(key)
    if sample.get("split") == "stress":
        names.add("stress")
    return names


def summarize_errors(values: list[dict[str, Any]]) -> dict[str, Any]:
    one_step = [row["one_step_error"] for row in values if isinstance(row.get("one_step_error"), (int, float))]
    state = [row["state_vector_error"] for row in values if isinstance(row.get("state_vector_error"), (int, float))]
    obs = [row["observation_feature_error"] for row in values if isinstance(row.get("observation_feature_error"), (int, float))]
    direction = [row["delta_direction_accuracy"] for row in values if isinstance(row.get("delta_direction_accuracy"), (int, float))]
    jaccard = [row["active_set_jaccard_t1"] for row in values if isinstance(row.get("active_set_jaccard_t1"), (int, float))]
    return {
        "sample_count": len(values),
        "one_step_error_mean": mean(one_step),
        "one_step_error_median": percentile(one_step, 0.5),
        "one_step_error_p95": percentile(one_step, 0.95),
        "state_vector_error": mean(state),
        "observation_feature_error": mean(obs),
        "delta_direction_accuracy": mean(direction),
        "active_set_jaccard_t1": mean(jaccard),
        "copy_rate": (sum(1 for row in values if row.get("copied_state_t")) / len(values)) if values else None,
    }


def evaluate_candidate(candidate_id: str, predictions: list[dict[str, Any]], samples: dict[str, dict[str, Any]]) -> dict[str, Any]:
    by_id = {str(row.get("transition_id", "")): row for row in predictions if row.get("transition_id")}
    rows: list[dict[str, Any]] = []
    failures: list[dict[str, Any]] = []
    for transition_id, sample in samples.items():
        prediction = by_id.get(transition_id)
        actual_state = target_state_from_sample(sample)
        actual_observation = sample.get("actual_observation_t1") if isinstance(sample.get("actual_observation_t1"), dict) else {}
        if prediction is None:
            failures.append({"transition_id": transition_id, "failure": "missing_prediction"})
            continue
        if actual_state is None:
            failures.append({"transition_id": transition_id, "failure": "missing_gold_state"})
            continue
        try:
            state_err = vector_error(prediction.get("predicted_state_t1") or prediction.get("state_pred"), actual_state)
            obs_err = feature_error(prediction.get("predicted_observation_features_t1") or {}, actual_observation)
            one_step_parts = [value for value in (state_err["normalized"], obs_err["mean"]) if isinstance(value, (int, float))]
            if not one_step_parts:
                failures.append({"transition_id": transition_id, "failure": "unscorable_prediction"})
                continue
            row = {
                "candidate_id": candidate_id,
                "transition_id": transition_id,
                "split": sample.get("split", ""),
                "state_vector_error": state_err["normalized"],
                "observation_feature_error": obs_err["mean"],
                "visual_descriptor_error": obs_err["mean"] if actual_observation.get("visual_ref") else None,
                "window_transition_error": obs_err["mean"],
                "one_step_error": statistics.fmean(one_step_parts),
                "five_step_error": None,
                "delta_direction_accuracy": direction_accuracy(sample, prediction, actual_state),
                "active_set_jaccard_t1": active_jaccard(prediction.get("predicted_state_t1") or prediction.get("state_pred"), actual_state),
                "copied_state_t": copy_match(sample, prediction),
                "strata": sorted(strata_for_sample(sample)),
                "computed_by": "official_round1_evaluator",
                "candidate_self_score_used": False,
            }
            rows.append(row)
        except Exception as exc:
            failures.append({"transition_id": transition_id, "failure": type(exc).__name__, "detail": str(exc)})
    strata_rows: dict[str, list[dict[str, Any]]] = defaultdict(list)
    for row in rows:
        for stratum in row["strata"]:
            strata_rows[stratum].append(row)
    return {
        "schema_version": SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "status": "scored" if rows else "failed",
        "sample_count": len(rows),
        "missing_or_failed_count": len(failures),
        "hard_failures": failures[:200],
        "metrics": summarize_errors(rows),
        "strata": {key: summarize_errors(value) for key, value in sorted(strata_rows.items())},
    }


def load_eval_samples(run_dir: Path) -> dict[str, dict[str, Any]]:
    rows = read_jsonl(run_dir / "transition_dataset.jsonl")
    samples = {
        str(row.get("transition_id")): row
        for row in rows
        if row.get("split") in {"test", "stress"} and row.get("transition_id")
    }
    return samples


def winner_rows(scores: dict[str, Any]) -> list[dict[str, Any]]:
    rows = []
    for candidate_id, score in scores.items():
        metrics = score.get("metrics", {})
        rows.append({
            "candidate_id": candidate_id,
            "status": score.get("status", "unknown"),
            "one_step_error": metrics.get("one_step_error_mean"),
            "state_vector_error": metrics.get("state_vector_error"),
            "copy_rate": metrics.get("copy_rate"),
            "sample_count": score.get("sample_count", 0),
        })
    rows.sort(key=lambda row: (row["one_step_error"] is None, row["one_step_error"] if row["one_step_error"] is not None else float("inf")))
    return rows


def build_failure_findings(run_dir: Path, scores: dict[str, Any], strata_scores: dict[str, Any]) -> dict[str, Any]:
    persistence = scores.get("persistence", {}).get("metrics", {}).get("one_step_error_mean")
    learned = [cid for cid, score in scores.items() if read_json(run_dir / "candidate_manifests" / f"{cid}.json", {}).get("learned_dynamics") is True]
    learned_rows = [
        {
            "candidate_id": cid,
            "one_step_error": scores[cid].get("metrics", {}).get("one_step_error_mean"),
            "beats_persistence": isinstance(persistence, (int, float))
            and isinstance(scores[cid].get("metrics", {}).get("one_step_error_mean"), (int, float))
            and scores[cid]["metrics"]["one_step_error_mean"] < persistence,
        }
        for cid in learned
    ]
    changed = strata_scores.get("window_or_source_switch", {})
    findings = []
    if persistence is None:
        findings.append({"code": "persistence_missing_or_unscored", "artifact": "scores.json"})
    if not learned_rows:
        findings.append({"code": "no_scored_learned_candidates", "artifact": "candidate_manifests"})
    if not any(row["beats_persistence"] for row in learned_rows):
        findings.append({
            "code": "learned_candidates_did_not_beat_persistence",
            "persistence_one_step_error": persistence,
            "learned_candidates": learned_rows,
            "changed_stratum": changed,
        })
    findings.append({"code": "five_step_guard_not_established", "reason": "candidate outputs did not provide official five-step rollout records"})
    return {
        "schema_version": "cozmio_predictive_round1_failure_findings_v2",
        "generated_at": now_iso(),
        "status": "complete_reproducible_findings",
        "reproduction": {
            "run_dir": str(run_dir.as_posix()),
            "commands": [
                "python -m latent_world_core.worldbench.predictive_round1.evaluator --run <run_dir> --out <run_dir>",
                "powershell -NoProfile -ExecutionPolicy Bypass -File verification/verify_worldcore_predictive_round1.ps1 -RunDir <run_dir>",
            ],
        },
        "findings": findings,
    }


def evaluate_run(run_dir: Path, out_dir: Path) -> dict[str, Any]:
    samples = load_eval_samples(run_dir)
    pred_dir = run_dir / "candidate_outputs"
    scores = {}
    for path in sorted(pred_dir.glob("*.jsonl")):
        if path.stem.endswith("_learning_curve"):
            continue
        scores[path.stem] = evaluate_candidate(path.stem, read_jsonl(path), samples)
    strata_scores: dict[str, dict[str, Any]] = {}
    for candidate_id, score in scores.items():
        for stratum, data in score.get("strata", {}).items():
            strata_scores.setdefault(stratum, {})[candidate_id] = data
    winners = {
        "overall": winner_rows(scores),
        "by_stratum": {
            stratum: sorted(
                (
                    {"candidate_id": cid, "one_step_error": data.get("one_step_error_mean"), "sample_count": data.get("sample_count", 0)}
                    for cid, data in candidate_scores.items()
                ),
                key=lambda row: (row["one_step_error"] is None, row["one_step_error"] if row["one_step_error"] is not None else float("inf")),
            )
            for stratum, candidate_scores in strata_scores.items()
        },
    }
    coverage_failures = []
    for stratum in REQUIRED_STRATA:
        count = max((data.get("sample_count", 0) for data in strata_scores.get(stratum, {}).values()), default=0)
        if count < 20:
            coverage_failures.append({"stratum": stratum, "sample_count": count, "status": "insufficient_coverage"})
    failure_findings = build_failure_findings(run_dir, scores, strata_scores)
    learning_curves = {"generated_at": now_iso(), "candidates": {}}
    for path in sorted((run_dir / "learning_curves").glob("*.jsonl")):
        learning_curves["candidates"][path.stem] = read_jsonl(path)
    write_json(out_dir / "scores.json", {"schema_version": SCHEMA_VERSION, "generated_at": now_iso(), "candidates": scores})
    write_json(out_dir / "strata_scores.json", {"schema_version": SCHEMA_VERSION, "generated_at": now_iso(), "strata": strata_scores})
    write_json(out_dir / "winner_by_stratum.json", winners)
    write_json(out_dir / "learning_curves.json", learning_curves)
    write_json(out_dir / "coverage_failures.json", {"generated_at": now_iso(), "failures": coverage_failures})
    write_json(out_dir / "failure_findings.json", failure_findings)
    return {"scores": len(scores), "samples": len(samples), "coverage_failures": len(coverage_failures)}


def main() -> None:
    parser = argparse.ArgumentParser(description="Predictive Round 1 official evaluator v2")
    parser.add_argument("--run", type=Path, required=True)
    parser.add_argument("--out", type=Path)
    args = parser.parse_args()
    result = evaluate_run(args.run, args.out or args.run)
    print(json.dumps(result, sort_keys=True))


if __name__ == "__main__":
    main()
