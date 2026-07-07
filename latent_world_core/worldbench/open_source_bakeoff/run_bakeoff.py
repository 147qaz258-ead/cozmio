from __future__ import annotations

import argparse
import importlib
import json
import shutil
import time
import traceback
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .candidate_a import CandidateA, DISPLAY_NAME as CANDIDATE_A_DISPLAY_NAME
from .torchrl_rssm import TorchRLRSSMCandidate, dependency_status


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def read_json(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text(encoding="utf-8"))


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    records = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            line = line.strip()
            if line:
                records.append(json.loads(line))
    return records


def write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def write_jsonl(path: Path, records: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            json.dump(record, handle, sort_keys=True, ensure_ascii=False)
            handle.write("\n")


def split_path(dataset_dir: Path, split: str) -> Path:
    return dataset_dir / "candidate_inputs" / f"{split}.jsonl"


def gold_path(dataset_dir: Path, split: str) -> Path:
    return dataset_dir / "gold" / f"{split}_state_t1.jsonl"


def load_split(dataset_dir: Path, split: str) -> list[dict[str, Any]]:
    return read_jsonl(split_path(dataset_dir, split))


def load_gold(dataset_dir: Path, split: str) -> dict[str, dict[str, Any]]:
    by_id: dict[str, dict[str, Any]] = {}
    for record in read_jsonl(gold_path(dataset_dir, split)):
        transition_id = str(record.get("transition_id", ""))
        if not transition_id:
            continue
        target = record.get("state_t1") if isinstance(record.get("state_t1"), dict) else record.get("state")
        if isinstance(target, dict):
            by_id[transition_id] = target
    return by_id


def attach_targets(inputs: list[dict[str, Any]], targets: dict[str, dict[str, Any]]) -> list[dict[str, Any]]:
    joined = []
    for sample in inputs:
        copied = dict(sample)
        target = targets.get(str(sample.get("transition_id", "")))
        if target is not None:
            copied["target_state"] = target
        joined.append(copied)
    return joined


def write_failure(
    failures_dir: Path,
    candidate_id: str,
    *,
    stage: str,
    error_type: str,
    error_message: str,
    metadata: dict[str, Any] | None = None,
) -> dict[str, Any]:
    payload = {
        "candidate_id": candidate_id,
        "stage": stage,
        "status": "failed",
        "error_type": error_type,
        "error_message": error_message,
        "metadata": metadata or {},
        "created_at": now_iso(),
    }
    write_json(failures_dir / f"{candidate_id}.json", payload)
    return payload


def _registry_candidate(candidate_id: str, seed: int, config: dict[str, Any]) -> Any:
    try:
        registry = importlib.import_module("latent_world_core.worldbench.open_source_bakeoff.registry")
    except ModuleNotFoundError as exc:
        raise RuntimeError("candidate registry is unavailable") from exc
    for function_name in ("create_candidate", "get_candidate", "resolve_candidate"):
        factory = getattr(registry, function_name, None)
        if callable(factory):
            try:
                return factory(candidate_id, seed=seed, config=config)
            except TypeError:
                return factory(candidate_id)
    candidates = getattr(registry, "CANDIDATES", None)
    if isinstance(candidates, dict) and candidate_id in candidates:
        candidate = candidates[candidate_id]
        return candidate(seed=seed, config=config) if callable(candidate) else candidate
    raise RuntimeError(f"candidate {candidate_id} is not registered")


def create_candidate(candidate_id: str, seed: int, config: dict[str, Any]) -> Any:
    if candidate_id == "candidate_a":
        return CandidateA(config=config, seed=seed)
    if candidate_id == "torchrl_rssm":
        return TorchRLRSSMCandidate(config=config, seed=seed)
    return _registry_candidate(candidate_id, seed, config)


def candidate_metadata(candidate: Any, candidate_id: str) -> dict[str, Any]:
    metadata_fn = getattr(candidate, "metadata", None)
    if callable(metadata_fn):
        data = metadata_fn()
        if isinstance(data, dict):
            return data
    return {"candidate_id": candidate_id, "display_name": candidate_id}


def evaluate_candidate(
    candidate_id: str,
    predictions_path: Path,
    gold_file: Path,
    out_dir: Path,
    candidate_inputs_path: Path,
) -> dict[str, Any]:
    try:
        evaluator = importlib.import_module("latent_world_core.worldbench.open_source_bakeoff.evaluator")
    except ModuleNotFoundError:
        score = {
            "candidate_id": candidate_id,
            "failed": True,
            "hard_failures": [{"failure": "official_evaluator_unavailable"}],
            "one_step": {"mean": None},
            "created_at": now_iso(),
        }
        write_json(out_dir / "scores" / f"{candidate_id}.json", score)
        return score
    return evaluator.evaluate_candidate(candidate_id, predictions_path, gold_file, out_dir, candidate_inputs_path)


def run_candidate(
    candidate_id: str,
    *,
    seed: int,
    smoke: bool,
    out_dir: Path,
    train: list[dict[str, Any]],
    validation: list[dict[str, Any]],
    test: list[dict[str, Any]],
    train_with_targets: list[dict[str, Any]],
    validation_with_targets: list[dict[str, Any]],
    test_gold_path: Path,
    test_inputs_path: Path,
) -> dict[str, Any]:
    started = time.perf_counter()
    failures_dir = out_dir / "candidate_failures"
    fit_dir = out_dir / "candidate_fit_reports"
    pred_dir = out_dir / "candidate_predictions"
    scores_dir = out_dir / "scores"
    config = {
        "seed": seed,
        "smoke": smoke,
        "max_steps": 8 if smoke else 64,
        "max_samples": 16 if smoke else 256,
    }
    try:
        if candidate_id == "torchrl_rssm" and not dependency_status()["torchrl_available"]:
            failure = write_failure(
                failures_dir,
                candidate_id,
                stage="availability",
                error_type="CandidateUnavailable",
                error_message="TorchRL is not installed in the experimental environment",
                metadata=dependency_status(),
            )
            return {"candidate_id": candidate_id, "status": "failed", "failure": failure}
        candidate = create_candidate(candidate_id, seed, config)
        metadata = candidate_metadata(candidate, candidate_id)
        fit_train = train if candidate_id == "candidate_a" else train_with_targets
        fit_validation = validation if candidate_id == "candidate_a" else validation_with_targets
        fit_report = candidate.fit(fit_train, fit_validation, config)
        if not isinstance(fit_report, dict):
            fit_report = {"candidate_id": candidate_id, "status": "fit_report_unavailable"}
        fit_report["metadata"] = metadata
        write_json(fit_dir / f"{candidate_id}.json", fit_report)
        predictions = []
        predict_inputs = test[: min(len(test), 32)] if smoke and candidate_id == "torchrl_rssm" else test
        for sample in predict_inputs:
            prediction = candidate.predict_1_step(sample)
            predictions.append(prediction)
        write_jsonl(pred_dir / f"{candidate_id}.jsonl", predictions)
        predictions_path = pred_dir / f"{candidate_id}.jsonl"
        score = evaluate_candidate(candidate_id, predictions_path, test_gold_path, out_dir, test_inputs_path)
        elapsed_ms = round((time.perf_counter() - started) * 1000.0, 3)
        return {
            "candidate_id": candidate_id,
            "status": "failed" if score.get("failed") else "scored",
            "display_name": metadata.get("display_name", candidate_id),
            "prediction_count": len(predictions),
            "score": score,
            "elapsed_ms": elapsed_ms,
        }
    except Exception as exc:
        error_type = type(exc).__name__
        metadata = dependency_status() if candidate_id == "torchrl_rssm" else {}
        failure = write_failure(
            failures_dir,
            candidate_id,
            stage="candidate_run",
            error_type=error_type,
            error_message=str(exc),
            metadata={**metadata, "traceback": traceback.format_exc(limit=8)},
        )
        return {"candidate_id": candidate_id, "status": "failed", "failure": failure}


def write_leaderboard(out_dir: Path, results: list[dict[str, Any]]) -> dict[str, Any]:
    rows = []
    for result in results:
        score = result.get("score") if isinstance(result.get("score"), dict) else {}
        primary = score.get("primary_score")
        if primary is None and isinstance(score.get("one_step"), dict):
            primary = score["one_step"].get("mean")
        rows.append(
            {
                "candidate_id": result.get("candidate_id", ""),
                "display_name": result.get("display_name")
                or (CANDIDATE_A_DISPLAY_NAME if result.get("candidate_id") == "candidate_a" else result.get("candidate_id", "")),
                "status": result.get("status", "unknown"),
                "primary_score": primary,
                "primary_error": primary,
                "prediction_count": result.get("prediction_count", 0),
                "elapsed_ms": result.get("elapsed_ms"),
            }
        )
    scored = [row for row in rows if isinstance(row.get("primary_score"), (int, float))]
    scored.sort(key=lambda row: float(row["primary_score"]))
    failed = [row for row in rows if not isinstance(row.get("primary_score"), (int, float))]
    leaderboard = {
        "generated_at": now_iso(),
        "computed_by": "run_bakeoff",
        "rows": scored + failed,
        "candidate_failures": [row for row in rows if row["status"] == "failed"],
    }
    write_json(out_dir / "leaderboard.json", leaderboard)
    return leaderboard


def run_bakeoff(dataset_manifest: Path, candidates: list[str], out_dir: Path, seed: int, smoke: bool) -> int:
    started = time.perf_counter()
    out_dir.mkdir(parents=True, exist_ok=True)
    for child in ("candidate_fit_reports", "candidate_predictions", "scores", "candidate_failures"):
        child_path = out_dir / child
        if child_path.exists():
            shutil.rmtree(child_path)
        child_path.mkdir(parents=True, exist_ok=True)
    for ref in ("leaderboard.json", "evaluation_trace.jsonl", "efficiency.json", "run_manifest.json"):
        path = out_dir / ref
        if path.exists():
            path.unlink()
    dataset = read_json(dataset_manifest)
    dataset_dir = dataset_manifest.parent
    train = load_split(dataset_dir, "train")
    validation = load_split(dataset_dir, "validation")
    test = load_split(dataset_dir, "test")
    train_gold = load_gold(dataset_dir, "train")
    validation_gold = load_gold(dataset_dir, "validation")
    test_gold_path = gold_path(dataset_dir, "test")
    run_manifest = {
        "run_id": f"bakeoff-{int(time.time())}",
        "dataset_manifest": str(dataset_manifest.as_posix()),
        "dataset_id": dataset.get("dataset_id", ""),
        "candidates": candidates,
        "seed": seed,
        "smoke": smoke,
        "generated_at": now_iso(),
    }
    write_json(out_dir / "run_manifest.json", run_manifest)
    if not test:
        write_failure(
            out_dir / "candidate_failures",
            "run_bakeoff",
            stage="dataset_load",
            error_type="DatasetUnavailable",
            error_message="test candidate input split is empty or missing",
            metadata={"dataset_manifest": str(dataset_manifest.as_posix())},
        )
    train_with_targets = attach_targets(train, train_gold)
    validation_with_targets = attach_targets(validation, validation_gold)
    results = []
    for candidate_id in candidates:
        candidate_id = candidate_id.strip()
        if not candidate_id:
            continue
        results.append(
            run_candidate(
                candidate_id,
                seed=seed,
                smoke=smoke,
                out_dir=out_dir,
                train=train,
                validation=validation,
                test=test,
                train_with_targets=train_with_targets,
                validation_with_targets=validation_with_targets,
                test_gold_path=test_gold_path,
                test_inputs_path=split_path(dataset_dir, "test"),
            )
        )
    leaderboard = write_leaderboard(out_dir, results)
    efficiency = {
        "generated_at": now_iso(),
        "elapsed_ms": round((time.perf_counter() - started) * 1000.0, 3),
        "candidate_count": len(results),
        "scored_count": len([row for row in leaderboard["rows"] if isinstance(row.get("primary_score"), (int, float))]),
        "failure_count": len(leaderboard["candidate_failures"]),
    }
    write_json(out_dir / "efficiency.json", efficiency)
    return 0


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Run the Cozmio open-source world model bakeoff")
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--candidates", required=True, help="Comma-separated candidate ids")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--seed", type=int, default=13)
    parser.add_argument("--smoke", action="store_true")
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    candidates = [item.strip() for item in args.candidates.split(",") if item.strip()]
    raise SystemExit(run_bakeoff(args.dataset, candidates, args.out, args.seed, args.smoke))


if __name__ == "__main__":
    main()
