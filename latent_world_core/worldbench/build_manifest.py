from __future__ import annotations

import argparse
import json
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .inventory import build_inventory


OPTIONAL_PATHS = [
    "verification/raw_text_export.jsonl",
    "verification/batch_inject_report.json",
    "verification/activity_terrain_packet.json",
    "verification/rollout_thinker_report.json",
    "verification/long_run_report.json",
    "verification/prediction_error_report.json",
    "verification/pressure_report.json",
    "verification/cozmio_live_workbench.png",
    "verification/cozmio_live_workbench_topmost.png",
]


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def build_manifest(repo_root: Path, out_path: Path) -> dict[str, Any]:
    repo_root = repo_root.resolve()
    inventory = build_inventory(repo_root)
    run_id = f"worldbench-{datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')}-{uuid.uuid4().hex[:8]}"
    artifact_root = out_path.parent
    source_files = []
    for item in inventory["files"]:
        if item["exists"]:
            source_files.append(item)
    missing = [
        path for path in OPTIONAL_PATHS
        if not (repo_root / path).exists()
    ]
    raw_ref = artifact_root / "raw_activity_log.jsonl"
    signal_ref = artifact_root / "activity_signal_log.jsonl"
    encoder_ref = artifact_root / "encoder_result_log.jsonl"
    disturbance_ref = artifact_root / "disturbance_trace.jsonl"
    manifest = {
        "run_id": run_id,
        "artifact_root": str(artifact_root.as_posix()),
        "created_at": now_iso(),
        "repo_root": str(repo_root),
        "world_config_ref": "world_config_v1_cells_10000_dim_128",
        "renderer_config_ref": "worldbench_3d_renderer_contract_v1",
        "raw_activity_log_ref": str(raw_ref.as_posix()),
        "activity_signal_log_ref": str(signal_ref.as_posix()),
        "encoder_result_log_ref": str(encoder_ref.as_posix()),
        "disturbance_trace_ref": str(disturbance_ref.as_posix()),
        "source_groups": {
            "existing_verification": [
                item for item in source_files if item["group"] == "existing_verification"
            ],
            "flywheel": [item for item in source_files if item["group"] == "flywheel"],
            "desktop_live_candidate": [],
        },
        "source_files": source_files,
        "missing_files": missing,
        "field_snapshot_index": [],
        "terrain_snapshot_index": [],
        "thinker_run_index": [],
        "crash_artifact_index": [],
        "recovery_marker_index": [],
    }
    return manifest


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True, ensure_ascii=False)
        handle.write("\n")


def main() -> None:
    parser = argparse.ArgumentParser(description="Build a Worldbench replay manifest")
    parser.add_argument("--repo-root", type=Path, default=Path("."))
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    manifest = build_manifest(args.repo_root, args.out)
    write_json(args.out, manifest)
    print(f"manifest_out={args.out}")
    print(f"source_file_count={len(manifest['source_files'])}")
    print(f"missing_file_count={len(manifest['missing_files'])}")


if __name__ == "__main__":
    main()
