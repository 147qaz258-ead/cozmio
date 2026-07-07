from __future__ import annotations

import argparse
import json
import os
import shutil
from pathlib import Path
from typing import Any

from .baselines import now_iso, read_jsonl, write_json, write_jsonl
from .candidate_registry import build_candidate, candidate_ids
from .diagnostics import evaluate_persistence_trap
from .evaluator import evaluate_run
from .eventful_dataset import build_dataset
from .input_features import HISTORY_WINDOW
from .rollout import evaluate_rollouts
from .run_probes import run_all_probes
from .schema import candidate_input_from_transition, iter_jsonl
from .verify_probes import verify_probe_dir


def prepare_out_dir(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    for name in ("candidate_inputs", "candidate_outputs", "candidate_manifests", "candidate_failures", "candidate_logs"):
        path = out_dir / name
        if path.exists():
            shutil.rmtree(path)
        path.mkdir(parents=True, exist_ok=True)


def _external_predictive_usable(probe_report: dict[str, Any]) -> bool:
    results = probe_report.get("results") if isinstance(probe_report.get("results"), dict) else {}
    for candidate_id in ("torchrl_rssm", "torchrl_rssm_real", "pretrained_embedding_sequence"):
        row = results.get(candidate_id)
        if isinstance(row, dict) and row.get("integrated") is True:
            return True
    return False


def _train_rows(records: list[dict[str, Any]]) -> list[dict[str, Any]]:
    rows = []
    for index, record in enumerate(records):
        if record.get("split") not in {"train", "validation"}:
            continue
        history = records[max(0, index - HISTORY_WINDOW + 1) : index + 1]
        row = candidate_input_from_transition(record, history_records=history)
        row["target_state"] = record.get("actual_state_t1")
        rows.append(row)
    return rows


def _test_inputs(out_dir: Path) -> list[dict[str, Any]]:
    rows = read_jsonl(out_dir / "sealed_candidate_inputs" / "test.jsonl")
    if rows:
        return rows
    return read_jsonl(out_dir / "sealed_candidate_inputs" / "validation.jsonl")


def _reuse_dataset_manifest(out_dir: Path, records: list[dict[str, Any]]) -> dict[str, Any]:
    return {
        "schema_version": "cozmio_round2_reused_built_dataset_manifest_v1",
        "reuse_source": str(out_dir),
        "dataset_id": records[0].get("dataset_id") if records else "",
        "sequence_id": records[0].get("sequence_id") if records else "",
        "transition_count": len(records),
        "transition_dataset_ref": "eventful_transition_dataset.jsonl",
        "sealed_candidate_input_refs": {split: f"sealed_candidate_inputs/{split}.jsonl" for split in ("train", "validation", "test", "stress")},
        "gold_refs": {split: f"gold/{split}.jsonl" for split in ("train", "validation", "test", "stress")},
    }


def run_round2(
    out_dir: Path,
    *,
    data_root: Path,
    max_transitions: int,
    requested_candidates: list[str] | None = None,
    require_usable_external_predictive: bool = False,
    reuse_built_dataset: bool = False,
) -> dict[str, Any]:
    prepare_out_dir(out_dir)
    probe_dir = Path("verification/worldbench/round2_eventful_external/probes")
    run_all_probes(probe_dir)
    probe_report = verify_probe_dir(probe_dir)
    write_json(out_dir / "external_probe_report.json", probe_report)

    if reuse_built_dataset:
        if not (out_dir / "eventful_transition_dataset.jsonl").exists():
            raise SystemExit("reuse_built_dataset requested but eventful_transition_dataset.jsonl is missing")
        dataset_manifest = {}
    else:
        dataset_manifest = build_dataset(data_root, out_dir, max_transitions=max_transitions)
    records = list(iter_jsonl(out_dir / "eventful_transition_dataset.jsonl"))
    if reuse_built_dataset:
        dataset_manifest = _reuse_dataset_manifest(out_dir, records)
    train = _train_rows(records)
    candidate_inputs = _test_inputs(out_dir)
    if not candidate_inputs:
        raise SystemExit("Round 2 dataset produced no test or validation candidate inputs")
    if require_usable_external_predictive and not _external_predictive_usable(probe_report):
        blocked = {
            "schema_version": "cozmio_round2_blocked_report_v1",
            "status": "blocked_external_predictive_candidate_unusable",
            "created_at": now_iso(),
            "reason": "No external predictive candidate passed RP-0 usability.",
            "probe_report_ref": "external_probe_report.json",
        }
        write_json(out_dir / "blocked_report.json", blocked)
        raise SystemExit("blocked_external_predictive_candidate_unusable")

    selected = requested_candidates or candidate_ids(include_external=True)
    for candidate_id in selected:
        candidate = build_candidate(candidate_id, artifact_dir=out_dir, probe_report=probe_report)
        manifest = candidate.fit_offline(train, [])
        write_json(out_dir / "candidate_manifests" / f"{candidate_id}.json", manifest)
        failure = getattr(candidate, "failure", lambda: None)()
        if failure is not None:
            write_json(out_dir / "candidate_failures" / f"{candidate_id}.json", failure)
            continue
        outputs = []
        for sample in candidate_inputs:
            try:
                outputs.append(candidate.predict_before_update(sample))
            except Exception as exc:
                write_json(out_dir / "candidate_failures" / f"{candidate_id}.json", {"candidate_id": candidate_id, "status": "runtime_failure", "integrated": False, "reason": str(exc)})
                outputs = []
                break
        if outputs:
            write_jsonl(out_dir / "candidate_outputs" / f"{candidate_id}.jsonl", outputs)
    scores = evaluate_run(out_dir)
    persistence_trap = evaluate_persistence_trap(out_dir)
    rollout = evaluate_rollouts(out_dir)
    manifest = {
        "schema_version": "cozmio_round2_eventful_external_run_manifest_v1",
        "created_at": now_iso(),
        "generated_at": now_iso(),
        "run_id": out_dir.name,
        "run_dir": str(out_dir),
        "data_root": str(data_root),
        "transition_count": len(records),
        "test_count": len(candidate_inputs),
        "candidate_ids": selected,
        "rp0_probe_report": str(out_dir / "external_probe_report.json"),
        "dataset_manifest": dataset_manifest,
        "thinker_locked": True,
        "thinker": {"locked": True},
        "thinker_gate": {"locked": True, "reason": "Round 2 does not run Thinker A/B.", "llm_calls_made": 0},
        "llm_calls_made": 0,
        "predictive_gate_status": scores.get("predictive_gate_status"),
        "persistence_trap_finding_count": len(persistence_trap.get("findings", [])),
    }
    write_json(out_dir / "run_manifest.json", manifest)
    return {"manifest": manifest, "scores": scores, "rollout": rollout}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="verification/worldbench/round2_eventful_external/latest")
    parser.add_argument("--data-root", default=str(Path(os.environ.get("LOCALAPPDATA", "")) / "cozmio"))
    parser.add_argument("--max-transitions", type=int, default=24)
    parser.add_argument("--candidates", default="")
    parser.add_argument("--require-usable-external-predictive", action="store_true")
    parser.add_argument("--reuse-built-dataset", action="store_true")
    parser.add_argument("--max-source-transitions", type=int)
    args = parser.parse_args()
    selected = [item.strip() for item in args.candidates.split(",") if item.strip()] or None
    max_transitions = args.max_source_transitions if args.max_source_transitions is not None else args.max_transitions
    result = run_round2(
        Path(args.out),
        data_root=Path(args.data_root),
        max_transitions=max_transitions,
        requested_candidates=selected,
        require_usable_external_predictive=args.require_usable_external_predictive,
        reuse_built_dataset=args.reuse_built_dataset,
    )
    print(json.dumps({"run_dir": result["manifest"]["run_dir"], "candidate_count": len(result["manifest"]["candidate_ids"])}, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
