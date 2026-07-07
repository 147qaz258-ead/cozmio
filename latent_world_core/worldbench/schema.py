from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any


REQUIRED_MANIFEST_KEYS = {
    "run_id",
    "artifact_root",
    "created_at",
    "world_config_ref",
    "renderer_config_ref",
    "raw_activity_log_ref",
    "activity_signal_log_ref",
    "encoder_result_log_ref",
    "disturbance_trace_ref",
    "field_snapshot_index",
    "terrain_snapshot_index",
    "thinker_run_index",
    "crash_artifact_index",
    "recovery_marker_index",
}


EMPTY_ARTIFACT_SET: dict[str, Any] = {
    "raw_activity_record": {
        "record_id": "",
        "source_ref": "",
        "timestamp": "",
        "source_type": "",
        "raw_payload": {},
        "arrival_order": 0,
        "capture_metadata": {},
        "ingest_sequence": 0,
    },
    "activity_signal_record": {
        "signal_id": "",
        "source_ref": "",
        "timestamp": "",
        "source_type": "",
        "payload_ref": "",
        "raw_text_or_event_payload": "",
        "provenance": {},
    },
    "encoder_result_record": {
        "signal_id": "",
        "provider": "",
        "raw_dim": 0,
        "encoded_vector_ref": "",
        "status": "",
        "error_ref": "",
        "provenance": {},
    },
    "disturbance_record": {
        "disturbance_id": "",
        "signal_id": "",
        "dimension": 128,
        "vector_ref": "",
        "projection_trace_ref": "",
        "fusion_trace_ref": "",
        "provenance": {},
    },
    "field_snapshot_summary": {
        "tick": 0,
        "cells": 10000,
        "energy_ref": "",
        "activation_ref": "",
        "prediction_error_ref": "",
        "stability_ref": "",
        "context_persistence_ref": "",
        "drift_ref": "",
    },
    "terrain_snapshot_record": {
        "tick": 0,
        "field_snapshot_ref": "",
        "activity_regions": [],
        "terrain_peaks": [],
        "tension_points": [],
        "prediction_error_hotspots": [],
        "activity_attractor_candidates": [],
        "low_friction_paths": [],
        "pressure_readout": {},
        "evidence_refs": [],
        "crash_refs": [],
        "recovery_refs": [],
        "model_hypothesis_refs": [],
    },
    "trace_link_record": {
        "raw_activity_ref": "",
        "activity_signal_ref": "",
        "encoder_result_ref": "",
        "disturbance_ref": "",
        "field_snapshot_ref": "",
        "terrain_snapshot_ref": "",
    },
    "crash_artifact_manifest": {
        "run_id": "",
        "failure_id": "",
        "tick": 0,
        "artifact_root": "",
        "last_tick_snapshot_refs": [],
        "last_disturbance_refs": [],
        "traceback_ref": "",
        "recovery_marker_ref": "",
    },
    "thinker_run_record": {
        "run_id": "",
        "terrain_snapshot_ref": "",
        "prompt_ref": "",
        "output_ref": "",
        "hypothesis_disturbance_ref": "",
        "provenance": {},
    },
    "worldbench_replay_manifest": {
        key: [] if key.endswith("_index") else ""
        for key in sorted(REQUIRED_MANIFEST_KEYS)
    },
}


def load_json(path: Path) -> dict[str, Any]:
    with path.open("r", encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, dict):
        raise ValueError(f"{path} must contain a JSON object")
    return data


def check_manifest(path: Path) -> dict[str, Any]:
    data = load_json(path)
    missing = sorted(REQUIRED_MANIFEST_KEYS - set(data.keys()))
    source_files = data.get("source_files", [])
    if not isinstance(source_files, list):
        raise ValueError("source_files must be a list when present")
    return {
        "checked_path": str(path),
        "missing_required_keys": missing,
        "source_file_count": len(source_files),
        "valid": not missing,
    }


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True, ensure_ascii=False)
        handle.write("\n")


def main() -> None:
    parser = argparse.ArgumentParser(description="Worldbench artifact schema helper")
    parser.add_argument("--emit-empty", action="store_true")
    parser.add_argument("--out", type=Path)
    parser.add_argument("--check", type=Path)
    parser.add_argument("--check-rust-portability", type=Path)
    args = parser.parse_args()

    if args.emit_empty:
        if args.out is None:
            raise SystemExit("--emit-empty requires --out")
        write_json(args.out, EMPTY_ARTIFACT_SET)
        print(f"schema_smoke={args.out}")
        return

    check_path = args.check or args.check_rust_portability
    if check_path is None:
        raise SystemExit("provide --emit-empty or --check")
    result = check_manifest(check_path)
    if args.out:
        write_json(args.out, result)
    print(f"valid={str(result['valid']).lower()}")
    print(f"source_file_count={result['source_file_count']}")
    if not result["valid"]:
        raise SystemExit(f"missing_required_keys={','.join(result['missing_required_keys'])}")


if __name__ == "__main__":
    main()
