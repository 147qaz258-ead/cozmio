from __future__ import annotations

import argparse
import json
import random
import statistics
from pathlib import Path
from typing import Any

from .candidate import (
    CHANNELS,
    StateShapeError,
    canonical_json,
    read_jsonl,
    stable_hash,
    state_from_record,
    validate_state_shape,
    write_json,
)


def mean(values: list[float]) -> float | None:
    return sum(values) / len(values) if values else None


def percentile(values: list[float], ratio: float) -> float | None:
    if not values:
        return None
    ordered = sorted(values)
    index = min(len(ordered) - 1, max(0, int(round((len(ordered) - 1) * ratio))))
    return ordered[index]


def channel_error(pred: dict[str, Any], actual: dict[str, Any]) -> dict[str, float]:
    pv = validate_state_shape(pred)
    av = validate_state_shape(actual)
    errors: dict[str, float] = {}
    for channel in CHANNELS:
        diffs = [abs(a - b) for a, b in zip(pv[channel], av[channel])]
        scale = max(statistics.fmean(abs(value) for value in av[channel]), 1e-6)
        errors[channel] = statistics.fmean(diffs) / scale
    return errors


def state_is_all_zero(state: dict[str, Any]) -> bool:
    values = validate_state_shape(state)
    return all(all(abs(value) <= 1e-12 for value in values[channel]) for channel in CHANNELS)


def load_by_transition(path: Path, state_key: str) -> dict[str, dict[str, Any]]:
    result: dict[str, dict[str, Any]] = {}
    for record in read_jsonl(path):
        transition_id = str(record.get("transition_id") or record.get("id") or record.get("tick_t") or "")
        if not transition_id:
            continue
        result[transition_id] = record
    return result


def bootstrap_ci(values: list[float], rounds: int = 200, seed: int = 13) -> dict[str, float | None]:
    if not values:
        return {"low": None, "high": None}
    if len(values) == 1:
        return {"low": values[0], "high": values[0]}
    rng = random.Random(seed)
    estimates = []
    for _ in range(rounds):
        sample = [values[rng.randrange(len(values))] for _ in values]
        estimates.append(statistics.fmean(sample))
    return {"low": percentile(estimates, 0.025), "high": percentile(estimates, 0.975)}


def load_inputs(path: Path | None) -> dict[str, dict[str, Any]]:
    if path is None or not path.exists():
        return {}
    return {str(record.get("transition_id", "")): record for record in read_jsonl(path)}


def boundary_flags(inputs: dict[str, dict[str, Any]]) -> dict[str, bool]:
    flags: dict[str, bool] = {}
    previous_source = None
    previous_gap = None
    for transition_id, sample in inputs.items():
        observation = sample.get("observation_t", {})
        timestamps = sample.get("timestamps", {})
        source = observation.get("source_type") if isinstance(observation, dict) else None
        gap = timestamps.get("timestamp_gap_bucket") if isinstance(timestamps, dict) else None
        flags[transition_id] = previous_source is not None and (source != previous_source or gap != previous_gap)
        previous_source = source
        previous_gap = gap
    return flags


def text_bucket(sample: dict[str, Any]) -> str:
    observation = sample.get("observation_t", {})
    text = ""
    if isinstance(observation, dict):
        text = str(observation.get("raw_text_or_event_payload", ""))
    length = len(text)
    if length == 0:
        return "len_0"
    if length == 1:
        return "len_1"
    if length <= 8:
        return "len_2_8"
    if length <= 64:
        return "len_9_64"
    return "len_65_plus"


def evaluate_candidate(
    candidate_id: str,
    predictions_path: Path,
    gold_path: Path,
    out_dir: Path,
    candidate_inputs_path: Path | None = None,
) -> dict[str, Any]:
    predictions = load_by_transition(predictions_path, "state_pred")
    actuals = load_by_transition(gold_path, "state_t1")
    inputs = load_inputs(candidate_inputs_path)
    boundary_by_id = boundary_flags(inputs)
    trace_path = out_dir / "evaluation_trace.jsonl"
    out_dir.mkdir(parents=True, exist_ok=True)
    trace_handle = trace_path.open("a", encoding="utf-8")

    per_sample: list[float] = []
    per_channel: dict[str, list[float]] = {channel: [] for channel in CHANNELS}
    hard_failures: list[dict[str, Any]] = []
    pred_hashes: list[str] = []
    actual_hashes: list[str] = []
    boundary_errors: list[float] = []
    non_boundary_errors: list[float] = []
    strata: dict[str, list[float]] = {}

    for transition_id, actual_record in actuals.items():
        prediction = predictions.get(transition_id)
        if prediction is None:
            hard_failures.append({"transition_id": transition_id, "failure": "missing_prediction"})
            continue
        try:
            pred_state = state_from_record(prediction, "state_pred")
            actual_state = state_from_record(actual_record, "state_t1", "state")
            errors = channel_error(pred_state, actual_state)
            sample_error = statistics.fmean(errors.values())
            per_sample.append(sample_error)
            for channel, value in errors.items():
                per_channel[channel].append(value)
            pred_hashes.append(stable_hash(pred_state))
            actual_hashes.append(stable_hash(actual_state))
            if state_is_all_zero(pred_state):
                hard_failures.append({"transition_id": transition_id, "failure": "all_zero_collapse"})
            if boundary_by_id.get(transition_id):
                boundary_errors.append(sample_error)
            elif transition_id in boundary_by_id:
                non_boundary_errors.append(sample_error)
            if transition_id in inputs:
                strata.setdefault(text_bucket(inputs[transition_id]), []).append(sample_error)
            trace_handle.write(canonical_json({
                "candidate_id": candidate_id,
                "transition_id": transition_id,
                "computed_by": "official_evaluator",
                "one_step_error": sample_error,
                "per_channel_error": errors,
                "candidate_self_score_used": False,
            }) + "\n")
        except StateShapeError as exc:
            hard_failures.append({"transition_id": transition_id, "failure": "wrong_shape_or_nonfinite", "detail": str(exc)})
    trace_handle.close()

    if len(set(pred_hashes)) == 1 and len(set(actual_hashes)) > 1 and len(pred_hashes) > 1:
        hard_failures.append({"transition_id": "*", "failure": "constant_output"})

    one_step = {
        "mean": mean(per_sample),
        "median": percentile(per_sample, 0.5),
        "p95": percentile(per_sample, 0.95),
        "max": max(per_sample) if per_sample else None,
        "per_channel_mean": {channel: mean(values) for channel, values in per_channel.items()},
        "bootstrap_ci": bootstrap_ci(per_sample),
        "sample_count": len(per_sample),
    }
    score = {
        "candidate_id": candidate_id,
        "computed_by": "official_evaluator",
        "candidate_self_score_used": False,
        "failed": bool(hard_failures),
        "hard_failures": hard_failures,
        "one_step": one_step,
        "rollout_5_step": {"available": False, "mean": None, "sample_count": 0},
        "event_boundary": {
            "boundary_mean": mean(boundary_errors),
            "non_boundary_mean": mean(non_boundary_errors),
        },
        "repeat_sequence": {"available": False},
        "mechanical_strata": {key: mean(values) for key, values in strata.items()},
        "prediction_count": len(predictions),
        "gold_count": len(actuals),
    }
    write_json(out_dir / "scores" / f"{candidate_id}.json", score)
    return score


def build_leaderboard(scores: list[dict[str, Any]], out_dir: Path) -> dict[str, Any]:
    rows = []
    for score in scores:
        primary = score["one_step"]["mean"]
        rows.append({
            "candidate_id": score["candidate_id"],
            "computed_by": "official_evaluator",
            "candidate_self_score_used": False,
            "failed": score["failed"],
            "primary_score": primary,
            "one_step_mean": primary,
            "rollout_5_step_mean": score["rollout_5_step"]["mean"],
            "hard_failure_count": len(score["hard_failures"]),
            "test_only_primary": True,
        })
    rows.sort(key=lambda row: (row["failed"], float("inf") if row["primary_score"] is None else row["primary_score"]))
    leaderboard = {"computed_by": "official_evaluator", "candidate_self_score_used": False, "rows": rows}
    write_json(out_dir / "leaderboard.json", leaderboard)
    return leaderboard


def evaluate_directory(
    predictions_dir: Path,
    gold_path: Path,
    out_dir: Path,
    candidate_inputs_path: Path | None = None,
) -> dict[str, Any]:
    scores = []
    for path in sorted(predictions_dir.glob("*.jsonl")):
        scores.append(evaluate_candidate(path.stem, path, gold_path, out_dir, candidate_inputs_path))
    return build_leaderboard(scores, out_dir)


def main() -> None:
    parser = argparse.ArgumentParser(description="Official bakeoff evaluator")
    parser.add_argument("--predictions-dir", type=Path)
    parser.add_argument("--predictions", type=Path)
    parser.add_argument("--candidate", type=str)
    parser.add_argument("--gold", type=Path, required=True)
    parser.add_argument("--candidate-inputs", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    if args.predictions:
        if not args.candidate:
            raise SystemExit("--predictions requires --candidate")
        score = evaluate_candidate(args.candidate, args.predictions, args.gold, args.out, args.candidate_inputs)
        leaderboard = build_leaderboard([score], args.out)
    elif args.predictions_dir:
        leaderboard = evaluate_directory(args.predictions_dir, args.gold, args.out, args.candidate_inputs)
    else:
        raise SystemExit("provide --predictions-dir or --predictions")
    print(json.dumps({"leaderboard": str((args.out / "leaderboard.json").as_posix()), "rows": len(leaderboard["rows"])}, sort_keys=True))


if __name__ == "__main__":
    main()
