from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
import os
import sqlite3
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from latent_world_core.worldbench.predictive_round1.canonical import canonical_state_ref, safe_int, sha256_json
from latent_world_core.worldbench.predictive_round1.dataset import (
    build_observation as round1_build_observation,
    load_ocr_aggregates,
    load_projection_ref,
    select_frame_rows,
)
from latent_world_core.worldbench.predictive_round1.visual_sidecar import Image, ImageFilter, ImageStat, resolve_visual

from .eventful_inventory import write_inventory_outputs
from .eventful_splits import assign_splits
from .eventful_strata import apply_strata, build_strata_report, strata_config
from .input_features import HISTORY_WINDOW
from .schema import (
    SCHEMA_VERSION,
    TransitionHashesV1,
    TransitionRowV1,
    candidate_input_from_transition,
    dataclass_to_dict,
    validate_transition_record,
    write_json,
    write_jsonl,
)
from .sealed_inputs import write_sealed_inputs


DATASET_MANIFEST_VERSION = "cozmio_worldbench_round2_eventful_dataset_manifest_v1"
BUILDER_VERSION = "round2_eventful_external_core_dataset_builder_v1"


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def _round2_observation(observation: dict[str, Any]) -> dict[str, Any]:
    data = dict(observation)
    visual = data.pop("visual_sidecar_ref", None)
    if visual is None:
        frame = data.get("frame_ref", {})
        visual = {
            "visual_ref": frame.get("visual_ref", "") if isinstance(frame, dict) else "",
            "visual_hash": frame.get("visual_hash", "") if isinstance(frame, dict) else "",
            "visual_evidence_present": bool(frame.get("visual_ref", "")) if isinstance(frame, dict) else False,
        }
    data["visual_ref"] = visual
    return data


def _compact_pixel_descriptor(descriptor: dict[str, Any]) -> dict[str, Any]:
    return {
        "descriptor_status": str(descriptor.get("descriptor_status") or "unknown"),
        "file_size_bytes": safe_int(descriptor.get("file_size_bytes")),
        "width": safe_int(descriptor.get("width")),
        "height": safe_int(descriptor.get("height")),
        "mean_rgb": descriptor.get("mean_rgb") if isinstance(descriptor.get("mean_rgb"), list) else [],
        "std_rgb": descriptor.get("std_rgb") if isinstance(descriptor.get("std_rgb"), list) else [],
        "edge_density": descriptor.get("edge_density", 0.0),
        "brightness_bucket": str(descriptor.get("brightness_bucket") or "unknown"),
        "quadrant_mean_rgb": descriptor.get("quadrant_mean_rgb") if isinstance(descriptor.get("quadrant_mean_rgb"), list) else [],
    }


def _fast_edge_density(image: Any) -> float:
    if ImageFilter is None or ImageStat is None:
        return 0.0
    gray = image.convert("L").resize((32, 32))
    edges = gray.filter(ImageFilter.FIND_EDGES)
    stat = ImageStat.Stat(edges)
    mean = stat.mean[0] if stat.mean else 0.0
    return round(min(max(float(mean) / 255.0, 0.0), 1.0), 8)


def _quadrant_means(image: Any) -> list[float]:
    if ImageStat is None:
        return []
    rgb = image.convert("RGB").resize((32, 32))
    w, h = rgb.size
    hw, hh = w // 2, h // 2
    result: list[float] = []
    for y0, y1 in [(0, hh), (hh, h)]:
        for x0, x1 in [(0, hw), (hw, w)]:
            quadrant = rgb.crop((x0, y0, x1, y1))
            stat = ImageStat.Stat(quadrant)
            result.extend(round(float(v), 6) for v in stat.mean[:3])
    return result


def _fast_image_descriptor(path: Path, fallback_hash: str) -> dict[str, Any]:
    try:
        stat = path.stat()
    except OSError:
        return {
            "image_hash": fallback_hash,
            "file_size_bytes": 0,
            "width": 0,
            "height": 0,
            "mean_rgb": [],
            "std_rgb": [],
            "edge_density": 0.0,
            "brightness_bucket": "unknown",
            "quadrant_mean_rgb": [],
            "descriptor_status": "missing_file",
        }
    descriptor: dict[str, Any] = {
        "image_hash": fallback_hash,
        "file_size_bytes": stat.st_size,
        "width": 0,
        "height": 0,
        "mean_rgb": [],
        "std_rgb": [],
        "edge_density": 0.0,
        "brightness_bucket": "unknown",
        "quadrant_mean_rgb": [],
        "descriptor_status": "not_computed",
    }
    if Image is None or ImageStat is None:
        descriptor["descriptor_status"] = "pillow_unavailable"
        return descriptor
    try:
        with Image.open(path) as image:
            try:
                image.draft("RGB", (64, 64))
            except Exception:
                pass
            rgb = image.convert("RGB")
            descriptor["width"], descriptor["height"] = rgb.size
            sample = rgb.resize((32, 32))
            stat_rgb = ImageStat.Stat(sample)
            mean = [round(float(value), 6) for value in stat_rgb.mean[:3]]
            std = [round(float(value), 6) for value in stat_rgb.stddev[:3]]
            descriptor["mean_rgb"] = mean
            descriptor["std_rgb"] = std
            descriptor["edge_density"] = _fast_edge_density(sample)
            descriptor["quadrant_mean_rgb"] = _quadrant_means(sample)
            brightness = sum(mean[:3]) / 3.0 if mean else 0.0
            descriptor["brightness_bucket"] = "dark" if brightness < 64 else "mid" if brightness < 160 else "bright"
            descriptor["descriptor_status"] = "computed"
    except Exception as exc:
        descriptor["descriptor_status"] = f"image_open_failed:{type(exc).__name__}"
    return descriptor


def _refresh_observation_hash(observation: dict[str, Any]) -> None:
    payload = dict(observation)
    payload.pop("observation_hash", None)
    observation["observation_hash"] = sha256_json(payload)


def _attach_visual_pixel_descriptors(data_root: Path, out_dir: Path, observations: list[dict[str, Any]]) -> dict[str, Any]:
    cache: dict[str, dict[str, Any]] = {}
    refs: dict[str, str] = {}
    visual_ref_count = 0
    status_counts: dict[str, int] = {}
    for observation in observations:
        frame = observation.get("frame_ref")
        frame = frame if isinstance(frame, dict) else {}
        visual = observation.get("visual_ref")
        visual = visual if isinstance(visual, dict) else {}
        visual_ref = str(visual.get("visual_ref") or frame.get("visual_ref") or "")
        if not visual_ref:
            _refresh_observation_hash(observation)
            continue
        visual_ref_count += 1
        refs.setdefault(visual_ref, str(frame.get("visual_hash") or sha256_json({"missing_visual_ref": visual_ref})))

    def build_sidecar(item: tuple[str, str]) -> dict[str, Any]:
        visual_ref, fallback_hash = item
        path = resolve_visual(data_root, visual_ref)
        descriptor = _fast_image_descriptor(path, fallback_hash) if path is not None else _fast_image_descriptor(data_root / "__missing_visual__", fallback_hash)
        feature_ref = f"round2_visual:{sha256_json({'visual_ref': visual_ref})[-16:]}"
        return {
            "schema_version": "cozmio_worldbench_round2_visual_sidecar_v1",
            "visual_ref": visual_ref,
            "source_path": visual_ref,
            "visual_hash": descriptor.get("image_hash") or fallback_hash,
            "visual_feature_ref": feature_ref,
            "visual_feature_method": "low_cost_pillow_descriptor_v1",
            "visual_encoder_used": False,
            "descriptor": descriptor,
        }

    workers = min(max(os.cpu_count() or 4, 1), 8)
    with ThreadPoolExecutor(max_workers=workers) as executor:
        for sidecar in executor.map(build_sidecar, refs.items()):
            cache[str(sidecar["visual_ref"])] = sidecar

    for observation in observations:
        frame = observation.get("frame_ref")
        frame = frame if isinstance(frame, dict) else {}
        visual = observation.get("visual_ref")
        visual = visual if isinstance(visual, dict) else {}
        visual_ref = str(visual.get("visual_ref") or frame.get("visual_ref") or "")
        if not visual_ref:
            continue
        sidecar = cache[visual_ref]
        descriptor = sidecar.get("descriptor") if isinstance(sidecar.get("descriptor"), dict) else {}
        status = str(descriptor.get("descriptor_status") or "unknown")
        status_counts[status] = status_counts.get(status, 0) + 1
        visual["visual_feature_ref"] = sidecar["visual_feature_ref"]
        visual["visual_feature_method"] = "low_cost_pillow_descriptor_v1"
        visual["visual_encoder_used"] = False
        visual["pixel_descriptor"] = _compact_pixel_descriptor(descriptor)
        observation["visual_ref"] = visual
        _refresh_observation_hash(observation)
    sidecars = list(cache.values())
    write_jsonl(out_dir / "visual_sidecars.jsonl", sidecars)
    summary = {
        "schema_version": "cozmio_worldbench_round2_visual_sidecar_summary_v1",
        "visual_ref_count": visual_ref_count,
        "unique_visual_ref_count": len(sidecars),
        "visual_feature_method": "low_cost_pillow_descriptor_v1",
        "visual_encoder_used": False,
        "descriptor_status_counts": status_counts,
        "sidecar_ref": "visual_sidecars.jsonl",
        "image_pixels_loaded": True,
    }
    write_json(out_dir / "visual_sidecar_summary.json", summary)
    return summary


def _state(observation: dict[str, Any], previous_observation: dict[str, Any] | None, index: int, total: int) -> dict[str, Any]:
    state = canonical_state_ref(observation, previous_observation, index, total)
    return {
        "schema_version": "cozmio_worldbench_round2_mechanical_state_v1",
        "projection": state.get("projection", "mechanical_observation_state_v1"),
        "values": state.get("values", {}),
        "state_hash": state.get("state_hash", sha256_json(state)),
    }


def build_transition_record(
    *,
    dataset_id: str,
    sequence_id: str,
    index: int,
    total: int,
    current: dict[str, Any],
    following: dict[str, Any],
    current_obs: dict[str, Any],
    following_obs: dict[str, Any],
    previous_obs: dict[str, Any] | None,
) -> dict[str, Any]:
    state_t = _state(current_obs, previous_obs, index, total)
    state_t1 = _state(following_obs, current_obs, index + 1, total + 1)
    timestamp_gap_ms = max(safe_int(following.get("timestamp_ms")) - safe_int(current.get("timestamp_ms")), 0)
    source_refs = {
        "source_root": "screen_memory",
        "frame_id": current_obs["frame_ref"]["frame_id"],
        "window_event_id": current_obs["window_ref"]["window_event_id"],
        "segment_id": current_obs["frame_ref"]["segment_id"],
        "ocr_line_ids": current_obs["ocr_ref"]["ocr_line_ids"],
        "image_path": current_obs["frame_ref"]["visual_ref"],
        "image_hash": current_obs["frame_ref"]["visual_hash"],
        "session_ref": "sessions/**/*.jsonl",
        "trace_ref": "traces/**/*.jsonl",
        "world_projection_ref": current_obs["projection_ref"].get("world_current_ref", ""),
        "source_timestamp_ms": current_obs["frame_ref"]["timestamp_ms"],
    }
    source_artifact_hash = sha256_json(
        {
            "current_observation_hash": current_obs["observation_hash"],
            "state_t": state_t["state_hash"],
            "source_refs": source_refs,
        }
    )
    gold_hash = sha256_json(
        {
            "actual_observation_t1": following_obs["observation_hash"],
            "actual_state_t1": state_t1["state_hash"],
        }
    )
    record = dataclass_to_dict(
        TransitionRowV1(
            schema_version=SCHEMA_VERSION,
            dataset_id=dataset_id,
            transition_id=f"{sequence_id}:transition-{index:08d}",
            sequence_id=sequence_id,
            sequence_index=index,
            timestamp_ms=safe_int(current.get("timestamp_ms")),
            timestamp_gap_ms=timestamp_gap_ms,
            observation_t=current_obs,  # type: ignore[arg-type]
            state_t=state_t,  # type: ignore[arg-type]
            actual_observation_t1=following_obs,  # type: ignore[arg-type]
            actual_state_t1=state_t1,  # type: ignore[arg-type]
            source_refs=source_refs,
            mechanical_strata={},
            split="train",
            hashes=TransitionHashesV1(source_artifact_hash, sha256_json({"pending": "candidate_input"}), gold_hash),
        )
    )
    record["hashes"]["candidate_input_hash"] = candidate_input_from_transition(record)["hashes"]["candidate_input_hash"]
    return record


def _load_frames(data_root: Path, max_transitions: int | None) -> tuple[list[dict[str, Any]], dict[str, dict[str, Any]]]:
    db_path = data_root / "screen_memory" / "screen_memory.db"
    if not db_path.exists():
        raise SystemExit(f"missing screen memory database: {db_path}")
    conn = sqlite3.connect(db_path)
    conn.row_factory = sqlite3.Row
    try:
        frame_rows = select_frame_rows(conn, max_transitions)
        if len(frame_rows) < 2:
            raise SystemExit("need at least two frame rows to build transitions")
        ocr_aggregates = load_ocr_aggregates(conn, [str(row["frame_id"]) for row in frame_rows])
    finally:
        conn.close()
    return frame_rows, ocr_aggregates


def build_dataset(data_root: Path, out_dir: Path, max_transitions: int | None = None) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    inventory = write_inventory_outputs(data_root, out_dir)
    frame_rows, ocr_aggregates = _load_frames(data_root, max_transitions)
    run_limit = {
        "max_transitions": max_transitions,
        "selected_frame_rows": len(frame_rows),
        "selection_policy": "latest_chronological_slice_preserve_all_rows" if max_transitions is not None else "all_frame_rows",
    }
    dataset_id = sha256_json(
        {
            "schema_version": SCHEMA_VERSION,
            "builder": BUILDER_VERSION,
            "data_root": str(data_root),
            "first_frame": frame_rows[0]["frame_id"],
            "last_frame": frame_rows[-1]["frame_id"],
            "run_limit": run_limit,
        }
    )
    sequence_id = f"round2-{dataset_id[-12:]}"
    projection_ref = load_projection_ref(data_root, inventory)
    fact_available = bool(inventory["coverage_report"].get("fact_stream_rows", 0))
    observations: list[dict[str, Any]] = []
    for index, row in enumerate(frame_rows):
        previous = frame_rows[index - 1] if index > 0 else None
        observations.append(
            _round2_observation(
                round1_build_observation(
                    data_root=data_root,
                    row=row,
                    previous_row=previous,
                    ocr=ocr_aggregates.get(str(row["frame_id"]), {}),
                    projection_ref=projection_ref,
                    fact_stream_available=fact_available,
                )
            )
        )
    visual_sidecar_summary = _attach_visual_pixel_descriptors(data_root, out_dir, observations)

    transition_total = len(frame_rows) - 1
    records = []
    for index in range(transition_total):
        record = build_transition_record(
            dataset_id=dataset_id,
            sequence_id=sequence_id,
            index=index,
            total=transition_total,
            current=frame_rows[index],
            following=frame_rows[index + 1],
            current_obs=observations[index],
            following_obs=observations[index + 1],
            previous_obs=observations[index - 1] if index > 0 else None,
        )
        records.append(record)

    apply_strata(records)
    split_audit = assign_splits(records)
    for index, record in enumerate(records):
        history = records[max(0, index - HISTORY_WINDOW + 1) : index + 1]
        record["hashes"]["candidate_input_hash"] = candidate_input_from_transition(record, history_records=history)["hashes"]["candidate_input_hash"]
        validate_transition_record(record)
    transition_path = out_dir / "eventful_transition_dataset.jsonl"
    write_jsonl(transition_path, records)
    sealed_manifest = write_sealed_inputs(out_dir, records)
    strata_report = build_strata_report(records)
    write_json(out_dir / "eventful_strata_config.json", strata_config())
    write_json(out_dir / "eventful_strata_report.json", strata_report)
    write_json(out_dir / "split_audit.json", split_audit)

    retention_counts = {
        "blank_ocr_transitions": sum(1 for record in records if safe_int(record["observation_t"]["ocr_ref"]["line_count"]) == 0),
        "visual_ref_transitions": sum(1 for record in records if record["observation_t"]["frame_ref"].get("visual_ref")),
        "visual_only_empty_ocr": sum(1 for record in records if record["mechanical_strata"].get("visual_only_empty_ocr") == "yes"),
        "repeated_mechanical_sequence": sum(1 for record in records if record["mechanical_strata"].get("repeated_mechanical_sequence") == "yes"),
    }
    quota_report = {
        "schema_version": "cozmio_worldbench_round2_eventful_quota_report_v1",
        "transition_count": len(records),
        "retention_counts": retention_counts,
        "strata_yes_counts": {
            key: sum(1 for record in records if record["mechanical_strata"].get(key) == "yes")
            for key in strata_report["required_strata"]
        },
        "selection_policy": run_limit["selection_policy"],
        "dropped_rows": 0,
    }
    selection_manifest = {
        "schema_version": "cozmio_worldbench_round2_eventful_selection_manifest_v1",
        "dataset_id": dataset_id,
        "selected_frame_rows": len(frame_rows),
        "transition_count": len(records),
        "no_filtering_or_downsampling": True,
        "blank_ocr_visual_only_repeated_rows_retained": True,
    }
    write_json(out_dir / "eventful_quota_report.json", quota_report)
    write_json(out_dir / "eventful_selection_manifest.json", selection_manifest)
    manifest = {
        "schema_version": DATASET_MANIFEST_VERSION,
        "dataset_id": dataset_id,
        "sequence_id": sequence_id,
        "builder_version": BUILDER_VERSION,
        "created_at": now_iso(),
        "data_root": str(data_root),
        "lab_only": True,
        "run_limit": run_limit,
        "transition_count": len(records),
        "transition_dataset_ref": transition_path.relative_to(out_dir).as_posix(),
        "source_inventory_ref": "source_inventory.json",
        "visual_sidecars_ref": "visual_sidecars.jsonl",
        "visual_sidecar_summary_ref": "visual_sidecar_summary.json",
        "visual_sidecar_summary": visual_sidecar_summary,
        "eventful_strata_config_ref": "eventful_strata_config.json",
        "eventful_strata_report_ref": "eventful_strata_report.json",
        "eventful_quota_report_ref": "eventful_quota_report.json",
        "eventful_selection_manifest_ref": "eventful_selection_manifest.json",
        "split_audit_ref": "split_audit.json",
        **sealed_manifest,
    }
    write_json(out_dir / "run_manifest.json", manifest)
    return manifest


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Round 2 eventful transition dataset")
    parser.add_argument("--data-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--max-transitions", type=int)
    args = parser.parse_args()
    manifest = build_dataset(args.data_root, args.out, args.max_transitions)
    print(f"run_manifest={args.out / 'run_manifest.json'}")
    print(f"transition_count={manifest['transition_count']}")
    print(f"run_limit={json.dumps(manifest['run_limit'], sort_keys=True)}")


if __name__ == "__main__":
    main()
