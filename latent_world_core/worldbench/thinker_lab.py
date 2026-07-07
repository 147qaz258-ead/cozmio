from __future__ import annotations

import argparse
import json
import os
import subprocess
import time
from pathlib import Path
from typing import Any

from latent_world_core.encoding import EncoderProvider, encode_activity_signal
from latent_world_core.signals import ActivitySignal


def main() -> None:
    parser = argparse.ArgumentParser(description="Worldbench Thinker A/B lab")
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--out", type=Path, default=Path("verification/worldbench/latest"))
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--dry-run", action="store_true")
    mode.add_argument("--live", action="store_true")
    args = parser.parse_args()

    args.out.mkdir(parents=True, exist_ok=True)
    manifest, manifest_status = load_manifest(args.manifest)
    context = build_context(args.manifest, args.out, manifest, manifest_status)
    prompts = build_prompts(context)
    run_id = f"thinker-{int(time.time())}"

    prompt_entries = []
    for condition, prompt in prompts.items():
        entry = {
            "run_id": run_id,
            "condition": condition,
            "prompt_ref": f"thinker_prompt_log.jsonl:{condition}:{run_id}",
            "manifest_ref": str(args.manifest),
            "terrain_snapshot_ref": context.get("terrain_snapshot_ref"),
            "created_at": now(),
            "prompt": prompt,
        }
        append_jsonl(args.out / "thinker_prompt_log.jsonl", entry)
        prompt_entries.append(entry)

    if args.dry_run:
        report = write_dry_run(args.out, run_id, prompt_entries, context)
    else:
        report = write_live_or_blocked(args.out, run_id, prompt_entries, context)

    write_json(args.out / "thinker_ab_report.json", report)
    print(f"status={report['status']}")
    print(f"report={args.out / 'thinker_ab_report.json'}")


def load_manifest(path: Path) -> tuple[dict[str, Any], str]:
    if not path.exists():
        return {"run_id": "manifest-missing", "missing_files": [str(path)]}, "missing"
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:
        return {"run_id": "manifest-unreadable", "manifest_error": f"{type(exc).__name__}: {exc}"}, "unreadable"
    return data if isinstance(data, dict) else {"run_id": "manifest-invalid"}, "present"


def build_context(manifest_path: Path, out_dir: Path, manifest: dict[str, Any], manifest_status: str) -> dict[str, Any]:
    root = artifact_root(manifest_path, out_dir, manifest)
    raw_records = read_jsonl(root / "raw_activity_log.jsonl", 30)
    terrain_path = latest_json(root, "terrain_snapshot_*.json")
    terrain = read_json(terrain_path) if terrain_path else {}
    pressure = terrain.get("pressure_readout", {}) if isinstance(terrain, dict) else {}
    candidates = terrain.get("activity_attractor_candidates", []) if isinstance(terrain, dict) else []
    errors = terrain.get("prediction_error_hotspots", []) if isinstance(terrain, dict) else []
    evidence_refs = terrain.get("evidence_refs", []) if isinstance(terrain, dict) else []
    return {
        "manifest": manifest,
        "manifest_status": manifest_status,
        "artifact_root": str(root),
        "raw_records": raw_records,
        "terrain": terrain,
        "terrain_snapshot_ref": str(terrain_path) if terrain_path else None,
        "pressure_readout": pressure if isinstance(pressure, dict) else {},
        "activity_attractor_candidates": candidates if isinstance(candidates, list) else [],
        "prediction_error_hotspots": errors if isinstance(errors, list) else [],
        "evidence_refs": evidence_refs if isinstance(evidence_refs, list) else [],
        "missing_files": missing_inputs(root, manifest_path, manifest_status, terrain_path),
    }


def build_prompts(context: dict[str, Any]) -> dict[str, str]:
    raw_lines = []
    for idx, rec in enumerate(context["raw_records"][:20], start=1):
        raw_lines.append(json.dumps({"row": idx, "record": rec}, ensure_ascii=False, sort_keys=True))
    if not raw_lines:
        raw_lines.append("No raw activity artifact was available. Treat this as missing evidence.")

    condition_a = "\n".join(
        [
            "Condition A: raw external activity records only.",
            "Use only the records below. Write tentative hypotheses and uncertainty notes.",
            "Do not convert hypotheses into facts, tasks, intentions, or actions.",
            "",
            *raw_lines,
        ]
    )

    world_state = {
        "terrain_snapshot_ref": context["terrain_snapshot_ref"],
        "pressure_readout": context["pressure_readout"],
        "activity_attractor_candidates": context["activity_attractor_candidates"],
        "prediction_error_hotspots": context["prediction_error_hotspots"],
        "evidence_refs": context["evidence_refs"],
        "missing_files": context["missing_files"],
    }
    condition_b = "\n".join(
        [
            "Condition B: world terrain and diagnostic readouts.",
            "Read the world state as evidence references and continuous diagnostics.",
            "Write tentative hypotheses and uncertainty notes only.",
            "Do not create facts, tasks, intentions, or actions.",
            "",
            json.dumps(world_state, ensure_ascii=False, indent=2, sort_keys=True),
        ]
    )
    return {"A": condition_a, "B": condition_b}


def write_dry_run(out_dir: Path, run_id: str, prompts: list[dict[str, Any]], context: dict[str, Any]) -> dict[str, Any]:
    outputs = []
    for prompt in prompts:
        output = {
            "run_id": run_id,
            "condition": prompt["condition"],
            "source_prompt_ref": prompt["prompt_ref"],
            "created_at": now(),
            "output_status": "model_not_called_dry_run",
            "raw_output": "",
            "blocked_reason": "dry_run_preflight_only",
        }
        append_jsonl(out_dir / "thinker_output_log.jsonl", output)
        outputs.append(output)
    append_jsonl(
        out_dir / "model_hypothesis_disturbance_trace.jsonl",
        {
            "run_id": run_id,
            "status": "not_written",
            "reason": "dry_run_preflight_only",
            "created_at": now(),
            "hypothesis_disturbance_is_fact": False,
            "hypothesis_disturbance_is_action": False,
        },
    )
    return report(run_id, "dry_run_preflight", prompts, outputs, context, "dry_run_is_not_completion")


def write_live_or_blocked(out_dir: Path, run_id: str, prompts: list[dict[str, Any]], context: dict[str, Any]) -> dict[str, Any]:
    discovery = discover_project_provider()
    if not discovery["callable_prompt_entrypoint_found"]:
        outputs = []
        for prompt in prompts:
            output = {
                "run_id": run_id,
                "condition": prompt["condition"],
                "source_prompt_ref": prompt["prompt_ref"],
                "created_at": now(),
                "output_status": "blocked_provider_unavailable",
                "raw_output": "",
                "blocked_reason": discovery["blocked_reason"],
                "provider_discovery": discovery,
            }
            append_jsonl(out_dir / "thinker_output_log.jsonl", output)
            outputs.append(output)
        append_jsonl(
            out_dir / "model_hypothesis_disturbance_trace.jsonl",
            {
                "run_id": run_id,
                "status": "blocked",
                "reason": discovery["blocked_reason"],
                "provider_discovery": discovery,
                "created_at": now(),
                "hypothesis_disturbance_is_fact": False,
                "hypothesis_disturbance_is_action": False,
            },
        )
        return report(run_id, "blocked_provider_unavailable", prompts, outputs, context, discovery["blocked_reason"])

    outputs = call_provider_command(discovery["provider_command"], prompts)
    for output in outputs:
        append_jsonl(out_dir / "thinker_output_log.jsonl", output)
        if output.get("raw_output"):
            append_jsonl(out_dir / "model_hypothesis_disturbance_trace.jsonl", encode_hypothesis(run_id, output, context))
    return report(run_id, "live_completed", prompts, outputs, context, "live_model_outputs_logged")


def discover_project_provider() -> dict[str, Any]:
    repo = Path.cwd()
    project_paths = [
        repo / "cozmio" / "src-tauri" / "src" / "recall_agent" / "provider.rs",
        repo / "cozmio" / "src-tauri" / "src" / "agent_model_router.rs",
        repo / "cozmio" / "src-tauri" / "src" / "model_call_coordinator.rs",
    ]
    found = [str(path) for path in project_paths if path.exists()]
    command = os.environ.get("COZMIO_WORLDBENCH_THINKER_PROVIDER_CMD", "").strip()
    if command:
        return {
            "project_provider_paths_found": found,
            "callable_prompt_entrypoint_found": True,
            "provider_command": command,
        }
    return {
        "project_provider_paths_found": found,
        "callable_prompt_entrypoint_found": False,
        "blocked_reason": "no_callable_project_model_provider_entrypoint_discovered_for_python_worldbench",
    }


def call_provider_command(command: str, prompts: list[dict[str, Any]]) -> list[dict[str, Any]]:
    outputs = []
    for prompt in prompts:
        payload = json.dumps({"prompt": prompt["prompt"], "condition": prompt["condition"]}, ensure_ascii=False)
        proc = subprocess.run(command, input=payload, capture_output=True, text=True, shell=True, timeout=180)
        outputs.append(
            {
                "run_id": prompt["run_id"],
                "condition": prompt["condition"],
                "source_prompt_ref": prompt["prompt_ref"],
                "created_at": now(),
                "output_status": "model_returned" if proc.returncode == 0 else "provider_error",
                "raw_output": proc.stdout.strip() if proc.returncode == 0 else "",
                "provider_stderr": proc.stderr.strip(),
                "provider_returncode": proc.returncode,
            }
        )
    return outputs


def encode_hypothesis(run_id: str, output: dict[str, Any], context: dict[str, Any]) -> dict[str, Any]:
    text = output.get("raw_output", "")
    signal = ActivitySignal(
        signal_id=f"{run_id}:{output['condition']}:hypothesis",
        timestamp=now(),
        source_type="model_hypothesis",
        source_ref=output["source_prompt_ref"],
        text=text,
        event_type="hypothesis_disturbance",
        metadata={"terrain_snapshot_ref": context.get("terrain_snapshot_ref")},
    )
    disturbance = encode_activity_signal(signal, EncoderProvider())
    return {
        "run_id": run_id,
        "status": "written",
        "condition": output["condition"],
        "hypothesis_id": signal.signal_id,
        "source_prompt_ref": output["source_prompt_ref"],
        "source_output_ref": f"thinker_output_log.jsonl:{run_id}:{output['condition']}",
        "terrain_snapshot_ref": context.get("terrain_snapshot_ref"),
        "evidence_refs": context.get("evidence_refs", []),
        "hypothesis_text": text,
        "hypothesis_vector_ref": f"inline:{signal.signal_id}:disturbance_vector",
        "disturbance_vector": disturbance.z.detach().cpu().tolist(),
        "confidence_as_model_claim": None,
        "created_at": now(),
        "provenance": disturbance.to_report(),
        "hypothesis_disturbance_is_fact": False,
        "hypothesis_disturbance_is_action": False,
    }


def report(
    run_id: str,
    status: str,
    prompts: list[dict[str, Any]],
    outputs: list[dict[str, Any]],
    context: dict[str, Any],
    conclusion: str,
) -> dict[str, Any]:
    prompt_by_condition = {item["condition"]: item["prompt"] for item in prompts}
    output_by_condition = {item["condition"]: item.get("raw_output", "") for item in outputs}
    run = {
        "run_id": run_id,
        "terrain_snapshot_ref": context.get("terrain_snapshot_ref") or "",
        "condition_a_prompt": prompt_by_condition.get("A", ""),
        "condition_a_output": output_by_condition.get("A", ""),
        "condition_b_prompt": prompt_by_condition.get("B", ""),
        "condition_b_output": output_by_condition.get("B", ""),
        "conclusion": conclusion,
        "provenance": {
            "artifact_root": context.get("artifact_root"),
            "manifest_status": context.get("manifest_status"),
            "missing_files": context.get("missing_files", []),
        },
    }
    return {
        "status": status,
        "run_id": run_id,
        "created_at": now(),
        "dry_run_is_completion": False,
        "thinker_output_is_fact": False,
        "thinker_output_is_task": False,
        "thinker_output_is_action": False,
        "hypothesis_disturbance_only": True,
        "no_if_pressure_then_say_rule": True,
        "runs": [run],
        "outputs": outputs,
    }


def artifact_root(manifest_path: Path, out_dir: Path, manifest: dict[str, Any]) -> Path:
    root = manifest.get("artifact_root")
    if isinstance(root, str) and root:
        path = Path(root)
        return path if path.is_absolute() else (Path.cwd() / path).resolve()
    if manifest_path.exists():
        return manifest_path.parent.resolve()
    return out_dir.resolve()


def missing_inputs(root: Path, manifest_path: Path, manifest_status: str, terrain_path: Path | None) -> list[str]:
    missing = []
    if manifest_status != "present":
        missing.append(str(manifest_path))
    if not (root / "raw_activity_log.jsonl").exists():
        missing.append(str(root / "raw_activity_log.jsonl"))
    if terrain_path is None:
        missing.append(str(root / "terrain_snapshot_<tick>.json"))
    return missing


def latest_json(root: Path, pattern: str) -> Path | None:
    files = sorted(root.glob(pattern), key=lambda p: p.stat().st_mtime)
    return files[-1] if files else None


def read_json(path: Path | None) -> Any:
    if path is None or not path.exists():
        return {}
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except Exception:
        return {}


def read_jsonl(path: Path, max_rows: int) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    rows = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            if len(rows) >= max_rows:
                break
            text = line.strip()
            if not text:
                continue
            try:
                value = json.loads(text)
            except json.JSONDecodeError:
                value = {"status": "json_decode_error", "line": len(rows) + 1}
            if isinstance(value, dict):
                rows.append(value)
    return rows


def append_jsonl(path: Path, value: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        handle.write(json.dumps(value, ensure_ascii=False, sort_keys=True) + "\n")


def write_json(path: Path, value: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


if __name__ == "__main__":
    main()
