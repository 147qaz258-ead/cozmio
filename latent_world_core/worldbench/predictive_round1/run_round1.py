from __future__ import annotations

import argparse
import hashlib
import importlib
import json
import os
import shutil
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .candidate import make_failure_record, manifest_payload
from .evaluator import evaluate_run


BASELINES = {"persistence", "markov_window", "nearest_neighbor", "mean_delta"}
LEARNED = {"mlp_delta", "gru_mlp", "online_gru", "torchrl_rssm_real"}
REFRESH_DIRS = (
    "candidate_outputs",
    "candidate_manifests",
    "candidate_failures",
    "candidate_inputs",
    "gold",
    "learning_curves",
    "checkpoints",
)
REFRESH_FILES = (
    "run_manifest.json",
    "source_inventory.json",
    "coverage_report.json",
    "projection_freshness.json",
    "transition_dataset.jsonl",
    "visual_sidecars.jsonl",
    "visual_sidecar_summary.json",
    "provenance_refs.jsonl",
    "splits.json",
    "strata_report.json",
    "dataset_manifest.json",
    "scores.json",
    "strata_scores.json",
    "winner_by_stratum.json",
    "learning_curves.json",
    "coverage_failures.json",
    "failure_findings.json",
    "llm_thinker_gate.json",
    "efficiency.json",
    "verify_round1_report.json",
)


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def write_json(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def write_jsonl(path: Path, rows: list[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for row in rows:
            handle.write(json.dumps(row, sort_keys=True, ensure_ascii=False, separators=(",", ":")))
            handle.write("\n")


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            text = line.strip()
            if text:
                value = json.loads(text)
                if isinstance(value, dict):
                    rows.append(value)
    return rows


def run_id() -> str:
    return "predictive-round1-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")


def git_sha() -> str:
    try:
        return subprocess.check_output(["git", "rev-parse", "--short", "HEAD"], text=True, stderr=subprocess.DEVNULL).strip()
    except Exception:
        return "unknown"


def module_available(name: str) -> bool:
    try:
        return importlib.util.find_spec(f"latent_world_core.worldbench.predictive_round1.{name}") is not None
    except Exception:
        return False


def prepare_out_dir(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    for name in REFRESH_DIRS:
        path = out_dir / name
        if path.exists():
            shutil.rmtree(path, ignore_errors=True)
        path.mkdir(parents=True, exist_ok=True)
    for name in REFRESH_FILES:
        path = out_dir / name
        try:
            if path.exists():
                path.unlink()
        except OSError:
            pass


def write_failure(out_dir: Path, candidate_id: str, stage: str, reason: str, metadata: dict[str, Any] | None = None) -> None:
    failure = make_failure_record(candidate_id, stage, reason, metadata or {})
    write_json(out_dir / "candidate_failures" / f"{candidate_id}.json", failure)
    write_json(out_dir / "candidate_manifests" / f"{candidate_id}.json", manifest_payload(candidate_id=candidate_id, candidate_kind="dependency_unavailable", transition_model_family="unavailable", learned_dynamics=candidate_id in LEARNED, online_update_supported=False, status="failed", extra={"failure_ref": f"candidate_failures/{candidate_id}.json"}))


def join_targets(inputs: list[dict[str, Any]], full_rows: dict[str, dict[str, Any]]) -> list[dict[str, Any]]:
    joined = []
    for row in inputs:
        full = full_rows.get(str(row.get("transition_id", "")))
        if full is None:
            joined.append(row)
            continue
        copy = dict(row)
        copy["actual_state_t1"] = full.get("actual_state_t1")
        copy["actual_observation_t1"] = full.get("actual_observation_t1")
        joined.append(copy)
    return joined


def write_candidate_curve(out_dir: Path, candidate_id: str, rows: list[dict[str, Any]]) -> str:
    if not rows:
        return ""
    ref = f"learning_curves/{candidate_id}.jsonl"
    write_jsonl(out_dir / ref, rows)
    return ref


def run_registry_candidates(out_dir: Path, candidates: list[str]) -> bool:
    if not module_available("registry"):
        return False
    try:
        registry = importlib.import_module("latent_world_core.worldbench.predictive_round1.registry")
    except Exception:
        return False
    transitions = read_jsonl(out_dir / "transition_dataset.jsonl")
    if not transitions:
        return False
    full_rows = {str(row.get("transition_id", "")): row for row in transitions}
    train = join_targets(read_jsonl(out_dir / "candidate_inputs" / "train.jsonl"), full_rows)
    validation = join_targets(read_jsonl(out_dir / "candidate_inputs" / "validation.jsonl"), full_rows)
    test_inputs = read_jsonl(out_dir / "candidate_inputs" / "test.jsonl")
    stress_inputs = read_jsonl(out_dir / "candidate_inputs" / "stress.jsonl")
    eval_inputs = test_inputs + stress_inputs
    config = {"artifact_dir": str(out_dir), "out_dir": str(out_dir), "seed": 17, "epochs": 4, "state_dim": 32}
    for candidate_id in candidates:
        try:
            candidate = registry.resolve_candidate(candidate_id, config=config)
            fit = candidate.fit_offline(train, validation, config) if hasattr(candidate, "fit_offline") else candidate.fit(train, validation, config)
            predictions = []
            for sample in eval_inputs:
                prediction = candidate.predict_before_update(sample) if hasattr(candidate, "predict_before_update") else candidate.predict_1_step(sample)
                predictions.append(prediction)
                if candidate_id == "online_gru":
                    full = full_rows.get(str(sample.get("transition_id", "")))
                    if full is not None and hasattr(candidate, "observe_after_prediction"):
                        candidate.observe_after_prediction(str(sample.get("transition_id", "")), full)
                    if full is not None and hasattr(candidate, "update_online"):
                        candidate.update_online(full)
            write_jsonl(out_dir / "candidate_outputs" / f"{candidate_id}.jsonl", predictions)
            curve_ref = write_candidate_curve(out_dir, candidate_id, candidate.learning_curve() if hasattr(candidate, "learning_curve") else [])
            checkpoint = candidate.export_checkpoint() if hasattr(candidate, "export_checkpoint") else {}
            metadata = candidate.metadata() if hasattr(candidate, "metadata") else fit
            if curve_ref and not metadata.get("learning_curve_ref"):
                metadata["learning_curve_ref"] = curve_ref
            if checkpoint.get("checkpoint_ref") and not metadata.get("checkpoint_ref"):
                metadata["checkpoint_ref"] = checkpoint.get("checkpoint_ref")
            metadata.setdefault("candidate_id", candidate_id)
            metadata.setdefault("status", "available")
            write_json(out_dir / "candidate_manifests" / f"{candidate_id}.json", metadata)
        except BaseException as exc:
            if isinstance(exc, KeyboardInterrupt):
                raise
            write_failure(out_dir, candidate_id, "candidate_run", f"{type(exc).__name__}: {exc}")
    return True


def write_thinker_lock(out_dir: Path) -> None:
    write_json(out_dir / "llm_thinker_gate.json", {"schema_version": "cozmio_predictive_round1_thinker_gate_v2", "locked": True, "reason": "terrain predictive signal has not passed Gate 2 in this runner slice", "llm_calls_made": 0})


def run_dataset_pipeline(data_root: Path, out_dir: Path, max_transitions: int) -> list[dict[str, Any]]:
    if not module_available("dataset"):
        raise RuntimeError("predictive_round1.dataset module is unavailable")
    dataset_mod = importlib.import_module("latent_world_core.worldbench.predictive_round1.dataset")
    dataset_mod.build_dataset(data_root, out_dir, max_transitions)
    if module_available("visual_sidecar"):
        visual_mod = importlib.import_module("latent_world_core.worldbench.predictive_round1.visual_sidecar")
        visual_mod.build_sidecars(data_root, out_dir / "transition_dataset.jsonl", out_dir / "visual_sidecars.jsonl")
    gold_alias = out_dir / "gold" / "test_state_t1.jsonl"
    if not gold_alias.exists() and (out_dir / "gold" / "test.jsonl").exists():
        shutil.copyfile(out_dir / "gold" / "test.jsonl", gold_alias)
    return read_jsonl(out_dir / "transition_dataset.jsonl")


def run_round1(data_root: Path, out_dir: Path, max_transitions: int, candidates: list[str], command: list[str]) -> int:
    prepare_out_dir(out_dir)
    started = time.perf_counter()
    manifest = {"schema_version": "cozmio_predictive_round1_run_manifest_v2", "run_id": run_id(), "generated_at": now_iso(), "git_sha": git_sha(), "data_root": str(data_root), "max_transitions": max_transitions, "candidates": candidates, "command": command, "lab_only": True, "module_coordination": {}}
    manifest["module_coordination"] = {name: module_available(name) for name in ("inventory", "dataset", "visual_sidecar", "strata", "splits", "registry")}
    write_json(out_dir / "run_manifest.json", manifest)
    transitions = run_dataset_pipeline(data_root, out_dir, max_transitions)
    if not run_registry_candidates(out_dir, candidates):
        for candidate_id in candidates:
            write_failure(out_dir, candidate_id, "registry", "predictive_round1.registry module is unavailable")
    eval_result = evaluate_run(out_dir, out_dir)
    write_thinker_lock(out_dir)
    write_json(out_dir / "efficiency.json", {"elapsed_ms": round((time.perf_counter() - started) * 1000.0, 3), "transition_count": len(transitions), "candidate_count": len(candidates), "evaluation": eval_result})
    return 0


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description="Run Cozmio WorldCore Predictive Candidate Round 1")
    parser.add_argument("--data-root", type=Path, default=Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--max-transitions", type=int, default=1000)
    parser.add_argument("--candidates", required=True)
    return parser.parse_args()


def main() -> None:
    args = parse_args()
    candidates = [item.strip() for item in args.candidates.split(",") if item.strip()]
    raise SystemExit(run_round1(args.data_root, args.out, args.max_transitions, candidates, sys.argv[:]))


if __name__ == "__main__":
    main()
