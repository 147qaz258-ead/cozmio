from __future__ import annotations

import argparse
import json
import uuid
from dataclasses import asdict, is_dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.encoding import EncoderProvider, encode_activity_signal, inject_disturbance
from latent_world_core.prediction import AttractorDetector, TransitionTrace
from latent_world_core.signals import ActivitySignal

from .failure import CrashRecorder
from .intake import load_manifest, load_raw_activity_log, replay_records, write_jsonl


class RecordedCrash(Exception):
    def __init__(self, result_path: Path, indexes: dict[str, list[dict[str, Any]]]) -> None:
        super().__init__(str(result_path))
        self.result_path = result_path
        self.indexes = indexes


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def append_jsonl(path: Path, record: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as handle:
        json.dump(record, handle, sort_keys=True, ensure_ascii=False)
        handle.write("\n")


def reset_logs(out_dir: Path) -> None:
    for name in [
        "activity_signal_log.jsonl",
        "encoder_result_log.jsonl",
        "projection_fusion_trace.jsonl",
        "disturbance_trace.jsonl",
        "propagation_trace.jsonl",
        "prediction_error_trace.jsonl",
        "attractor_trace.jsonl",
        "backlog_trace.jsonl",
        "trace_link_log.jsonl",
        "recovery_markers.jsonl",
    ]:
        path = out_dir / name
        if path.exists():
            path.unlink()
    for pattern in ("field_snapshot_*.json", "terrain_snapshot_*.json", "tick_failure_*.json"):
        for path in out_dir.glob(pattern):
            path.unlink()


def raw_to_signal(raw: dict[str, Any]) -> ActivitySignal:
    payload = raw.get("raw_payload", {})
    text = str(raw.get("raw_text_or_event_payload", ""))
    app_name = ""
    window_title = ""
    event_type = str(raw.get("source_type", "external_activity"))
    if isinstance(payload, dict):
        app_name = str(payload.get("app_name", payload.get("process_name", "")) or "")
        window_title = str(payload.get("window_title", "") or "")
        event_type = str(payload.get("event_type", raw.get("source_type", "external_activity")))
    return ActivitySignal(
        signal_id=str(raw.get("record_id", f"raw-{uuid.uuid4().hex[:8]}")),
        timestamp=str(raw.get("timestamp", "")),
        source_type=str(raw.get("source_type", "external_activity")),
        source_ref=str(raw.get("source_ref", raw.get("record_id", ""))),
        text=text,
        event_type=event_type,
        app_name=app_name,
        window_title=window_title,
        metadata={
            "record_id": raw.get("record_id", ""),
            "ingest_sequence": raw.get("ingest_sequence", 0),
            "arrival_order": raw.get("arrival_order", 0),
        },
    )


def tensor_list(values: torch.Tensor) -> list[float]:
    return [round(float(value), 6) for value in values.detach().cpu().tolist()]


def field_summary(world: LatentWorld) -> dict[str, Any]:
    field = world.field
    energy = field.E.detach().cpu()
    activation = field.A.detach().cpu()
    prediction = field.P.detach().cpu()
    return {
        "tick": int(world.t),
        "cells": int(energy.numel()),
        "energy_sum": float(energy.sum().item()),
        "energy_max": float(energy.max().item()),
        "activation_sum": float(activation.sum().item()),
        "activation_max": float(activation.max().item()),
        "prediction_error_sum": float(prediction.sum().item()),
        "prediction_error_max": float(prediction.max().item()),
        "active_cells": int((activation > world.config.noise_floor).sum().item()),
    }


def write_field_snapshot(out_dir: Path, world: LatentWorld, tick: int) -> Path:
    field = world.field
    snapshot = {
        "tick": tick,
        "cells": int(world.config.cells),
        "energy": tensor_list(field.E),
        "activation": tensor_list(field.A),
        "prediction_error": tensor_list(field.P),
        "stability": tensor_list(field.S),
        "context_persistence": tensor_list(field.C),
        "drift": tensor_list(field.Dg),
    }
    path = out_dir / f"field_snapshot_{tick}.json"
    path.write_text(json.dumps(snapshot, separators=(",", ":"), ensure_ascii=False) + "\n", encoding="utf-8")
    return path


def top_cells(values: torch.Tensor, limit: int = 8) -> list[dict[str, Any]]:
    values = values.detach().cpu()
    limit = min(limit, int(values.numel()))
    if limit <= 0:
        return []
    top_values, top_indices = torch.topk(values, limit)
    return [
        {"cell": int(idx), "value": float(value)}
        for idx, value in zip(top_indices.tolist(), top_values.tolist())
        if float(value) > 0.0
    ]


def write_terrain_snapshot(
    out_dir: Path,
    world: LatentWorld,
    tick: int,
    field_ref: Path,
    region: tuple[int, ...],
    attractor: Any | None,
) -> Path:
    field = world.field
    candidates = []
    if attractor is not None:
        candidates.append(
            {
                "candidate_id": attractor.attractor_id,
                "basin_region": list(attractor.basin_region),
                "trajectory_variance_before": attractor.trajectory_variance_before,
                "trajectory_variance_after": attractor.trajectory_variance_after,
                "basin_stability": attractor.basin_stability,
                "observations": attractor.observations,
            }
        )
    terrain = {
        "tick": tick,
        "field_snapshot_ref": str(field_ref.as_posix()),
        "activity_regions": [{"cells": list(region), "cell_count": len(region)}],
        "terrain_peaks": top_cells(field.E, 8),
        "tension_points": top_cells(field.P, 8),
        "prediction_error_hotspots": top_cells(field.P, 8),
        "activity_attractor_candidates": candidates,
        "low_friction_paths": [],
        "pressure_readout": {
            "energy_gradient": float((field.E.max() - field.E.min()).item()),
            "prediction_error_energy": float((field.P * (1.0 + field.E)).mean().item()),
            "active_cells": int((field.A > world.config.noise_floor).sum().item()),
        },
        "evidence_refs": [],
        "crash_refs": [],
        "recovery_refs": [],
        "model_hypothesis_refs": [],
    }
    path = out_dir / f"terrain_snapshot_{tick}.json"
    path.write_text(json.dumps(terrain, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    return path


def compact_dataclass(value: Any) -> dict[str, Any]:
    if value is None:
        return {}
    data = asdict(value) if is_dataclass(value) else dict(value)
    return {
        key: val for key, val in data.items()
        if key in {"active_before", "active_after", "energy_before", "energy_after", "spread_total"}
    }


def run_records(records: list[dict[str, Any]], out_dir: Path, run_id: str, crash_after: int | None) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    reset_logs(out_dir)
    world = LatentWorld(WorldConfig())
    provider = EncoderProvider()
    trace = TransitionTrace()
    detector = AttractorDetector()
    crash = CrashRecorder(out_dir, run_id)
    indexes: dict[str, list[dict[str, Any]]] = {"field": [], "terrain": [], "crash": [], "recovery": []}
    paths = {
        "signal": out_dir / "activity_signal_log.jsonl",
        "encoder": out_dir / "encoder_result_log.jsonl",
        "projection": out_dir / "projection_fusion_trace.jsonl",
        "disturbance": out_dir / "disturbance_trace.jsonl",
        "propagation": out_dir / "propagation_trace.jsonl",
        "prediction": out_dir / "prediction_error_trace.jsonl",
        "attractor": out_dir / "attractor_trace.jsonl",
        "backlog": out_dir / "backlog_trace.jsonl",
        "trace_link": out_dir / "trace_link_log.jsonl",
    }
    for ordinal, raw in enumerate(records, start=1):
        if crash_after is not None and ordinal > crash_after:
            exc = RuntimeError(f"simulated crash after {crash_after} ticks")
            result_path = crash.write_crash(exc, int(world.t))
            indexes["crash"].append({"run_id": run_id, "ref": str(result_path.as_posix())})
            raise RecordedCrash(result_path, indexes)
        signal = raw_to_signal(raw)
        append_jsonl(paths["signal"], {
            "signal_id": signal.signal_id,
            "source_ref": signal.source_ref,
            "timestamp": signal.timestamp,
            "source_type": signal.source_type,
            "payload_ref": str(raw.get("record_id", "")),
            "raw_text_or_event_payload": signal.text,
            "provenance": signal.provenance(),
        })
        tick_failure_path: Path | None = None
        try:
            disturbance = encode_activity_signal(signal, provider)
            disturbance_id = f"disturbance-{ordinal:08d}"
            append_jsonl(paths["encoder"], {
                "signal_id": signal.signal_id,
                "provider": disturbance.encoder_name,
                "raw_dim": disturbance.raw_dim,
                "encoded_vector_ref": f"{disturbance_id}:encoded",
                "status": "encoded",
                "error_ref": "",
                "provenance": disturbance.provenance,
            })
            append_jsonl(paths["projection"], {
                "disturbance_id": disturbance_id,
                "signal_id": signal.signal_id,
                "dimension": disturbance.projected_dim,
                "modality_mix": disturbance.modality_mix,
                "confidence": disturbance.confidence,
            })
            injection = inject_disturbance(world, disturbance)
            metrics = world.tick()
            tick = int(world.t)
            region = trace.observe_state(world.field)
            attractor = detector.observe_trajectory(trace.history)
            field_ref = write_field_snapshot(out_dir, world, tick)
            terrain_ref = write_terrain_snapshot(out_dir, world, tick, field_ref, region, attractor)
            crash.note_snapshot(str(field_ref.as_posix()))
            crash.note_disturbance(disturbance_id)
            crash.note_field_summary(field_summary(world))
            indexes["field"].append({"tick": tick, "ref": str(field_ref.as_posix())})
            indexes["terrain"].append({"tick": tick, "ref": str(terrain_ref.as_posix())})
            append_jsonl(paths["disturbance"], {
                "disturbance_id": disturbance_id,
                "signal_id": signal.signal_id,
                "dimension": disturbance.projected_dim,
                "vector_ref": f"{disturbance_id}:inline_summary",
                "vector_l2": float(torch.linalg.vector_norm(disturbance.z).item()),
                "projection_trace_ref": str(paths["projection"].as_posix()),
                "fusion_trace_ref": str(paths["projection"].as_posix()),
                "injection": asdict(injection),
                "provenance": disturbance.provenance,
            })
            append_jsonl(paths["propagation"], {
                "tick": tick,
                "disturbance_id": disturbance_id,
                "report": compact_dataclass(metrics.propagation),
            })
            append_jsonl(paths["prediction"], {
                "tick": tick,
                "prediction_error_sum": float(world.field.P.sum().item()),
                "prediction_error_max": float(world.field.P.max().item()),
                "hotspots": top_cells(world.field.P, 8),
            })
            append_jsonl(paths["attractor"], {
                "tick": tick,
                "candidate_present": attractor is not None,
                "candidate_ref": attractor.attractor_id if attractor is not None else "",
                "trajectory_observations": len(trace.history),
            })
            append_jsonl(paths["trace_link"], {
                "raw_activity_ref": str(raw.get("record_id", "")),
                "activity_signal_ref": signal.signal_id,
                "encoder_result_ref": str(paths["encoder"].as_posix()),
                "disturbance_ref": disturbance_id,
                "field_snapshot_ref": str(field_ref.as_posix()),
                "terrain_snapshot_ref": str(terrain_ref.as_posix()),
            })
        except Exception as exc:
            tick_failure_path = out_dir / f"tick_failure_{ordinal}.json"
            tick_failure_path.write_text(
                json.dumps(
                    {
                        "tick": ordinal,
                        "signal_id": signal.signal_id,
                        "source_ref": signal.source_ref,
                        "error_type": type(exc).__name__,
                        "error_message": str(exc),
                    },
                    indent=2,
                    sort_keys=True,
                )
                + "\n",
                encoding="utf-8",
            )
            append_jsonl(paths["encoder"], {
                "signal_id": signal.signal_id,
                "provider": "",
                "raw_dim": 0,
                "encoded_vector_ref": "",
                "status": "failed",
                "error_ref": str(tick_failure_path.as_posix()),
                "provenance": signal.provenance(),
            })
        append_jsonl(paths["backlog"], {
            "tick": ordinal,
            "input_count": len(records),
            "processed_count": ordinal,
            "backlog_depth": max(len(records) - ordinal, 0),
            "tick_failure_ref": str(tick_failure_path.as_posix()) if tick_failure_path else "",
        })
    return indexes


def update_manifest(out_dir: Path, manifest: dict[str, Any], indexes: dict[str, list[dict[str, Any]]]) -> None:
    manifest["artifact_root"] = str(out_dir.as_posix())
    manifest["raw_activity_log_ref"] = str((out_dir / "raw_activity_log.jsonl").as_posix())
    manifest["activity_signal_log_ref"] = str((out_dir / "activity_signal_log.jsonl").as_posix())
    manifest["encoder_result_log_ref"] = str((out_dir / "encoder_result_log.jsonl").as_posix())
    manifest["disturbance_trace_ref"] = str((out_dir / "disturbance_trace.jsonl").as_posix())
    manifest["field_snapshot_index"] = indexes["field"]
    manifest["terrain_snapshot_index"] = indexes["terrain"]
    manifest["crash_artifact_index"] = indexes["crash"]
    manifest["recovery_marker_index"] = indexes["recovery"]
    manifest_path = out_dir / "worldbench_replay_manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def build_simulated_records(count: int) -> list[dict[str, Any]]:
    records = []
    for idx in range(count):
        records.append({
            "record_id": f"sim-{idx:08d}",
            "source_ref": f"simulated:{idx}",
            "timestamp": now_iso(),
            "source_type": "simulated_external_activity",
            "raw_payload": {"raw_text": f"simulated activity {idx}"},
            "raw_text_or_event_payload": f"simulated activity {idx}",
            "arrival_order": idx,
            "capture_metadata": {"fixture": "crash"},
            "ingest_sequence": idx,
        })
    return records


def main() -> None:
    parser = argparse.ArgumentParser(description="Worldbench runtime runner")
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--limit", type=int)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--simulate-crash-after", type=int)
    args = parser.parse_args()
    out_dir = args.out
    out_dir.mkdir(parents=True, exist_ok=True)
    if args.manifest:
        manifest = load_manifest(args.manifest)
        raw_path = out_dir / "raw_activity_log.jsonl"
        if raw_path.exists():
            records = load_raw_activity_log(raw_path)
        else:
            records = replay_records(args.manifest)
            write_jsonl(raw_path, records)
    else:
        run_id = f"worldbench-crash-fixture-{uuid.uuid4().hex[:8]}"
        manifest = {
            "run_id": run_id,
            "created_at": now_iso(),
            "world_config_ref": "world_config_v1_cells_10000_dim_128",
            "renderer_config_ref": "worldbench_3d_renderer_contract_v1",
            "source_files": [],
            "source_groups": {},
            "thinker_run_index": [],
        }
        records = build_simulated_records(max((args.simulate_crash_after or 5) + 5, 10))
        write_jsonl(out_dir / "raw_activity_log.jsonl", records)
    if args.limit is not None:
        records = records[: max(args.limit, 0)]
    run_id = str(manifest.get("run_id") or f"worldbench-{uuid.uuid4().hex[:8]}")
    try:
        indexes = run_records(records, out_dir, run_id, args.simulate_crash_after)
    except RecordedCrash as exc:
        update_manifest(out_dir, manifest, exc.indexes)
        print(f"crash_artifact={exc.result_path}")
        raise SystemExit(2)
    update_manifest(out_dir, manifest, indexes)
    print(f"run_id={run_id}")
    print(f"processed_count={len(records)}")
    print(f"artifact_root={out_dir}")


if __name__ == "__main__":
    main()
