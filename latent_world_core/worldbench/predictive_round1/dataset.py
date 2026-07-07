from __future__ import annotations

import argparse
import json
import sqlite3
from collections import defaultdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

from .canonical import (
    blank_or_symbol_bucket,
    bounded_preview_ref,
    canonical_state_ref,
    file_sha256,
    infer_visual_path,
    normalize_path_ref,
    path_fingerprint,
    safe_float,
    safe_int,
    sha256_bytes,
    sha256_json,
    symbol_ratio,
    unicode_profile,
)
from .inventory import write_inventory_outputs
from .schema import (
    SCHEMA_VERSION,
    SPLITS,
    FrameRef,
    OcrRef,
    ObservationBundleV2,
    ProjectionRef,
    TransitionHashesV2,
    TransitionRowV2,
    VisualSidecarRef,
    WindowRef,
    candidate_input_from_transition,
    dataclass_to_dict,
    gold_from_transition,
    validate_candidate_input_record,
    validate_gold_record,
    validate_transition_record,
    write_json,
    write_jsonl,
)
from .splits import assign_splits
from .strata import build_strata_report


DATASET_MANIFEST_VERSION = "cozmio_predictive_round1_dataset_manifest_v1"
BUILDER_VERSION = "predictive_round1_worker_a_dataset_builder_v1"


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def sqlite_rows(conn: sqlite3.Connection, query: str, args: tuple[Any, ...] = ()) -> list[dict[str, Any]]:
    conn.row_factory = sqlite3.Row
    return [dict(row) for row in conn.execute(query, args)]


def load_projection_ref(data_root: Path, inventory: dict[str, Any]) -> dict[str, Any]:
    projection = inventory["projection_freshness"]
    return {
        "world_current_ref": projection["world_current_ref"],
        "freshness_status": projection["freshness_status"],
        "source_range": projection["source_range"],
        "projection_hash": projection["projection_hash"],
    }


def select_frame_rows(conn: sqlite3.Connection, max_transitions: int | None) -> list[dict[str, Any]]:
    limit_clause = ""
    args: tuple[Any, ...] = ()
    if max_transitions is not None:
        limit_clause = "LIMIT ?"
        args = (max_transitions + 1,)
    query = f"""
        SELECT *
        FROM (
            SELECT
                f.frame_id,
                f.timestamp_ms,
                f.video_path,
                f.offset_ms,
                f.segment_id,
                f.window_event_id,
                f.ocr_status,
                f.storage_kind,
                f.ocr_inherited_from_frame_id,
                f.ocr_rect_x,
                f.ocr_rect_y,
                f.ocr_rect_w,
                f.ocr_rect_h,
                f.ocr_rect_reason,
                w.event_id AS joined_window_event_id,
                w.trigger_reason,
                w.window_title,
                w.process_name,
                w.screen_rect_x,
                w.screen_rect_y,
                w.screen_rect_w,
                w.screen_rect_h,
                s.started_at_ms,
                s.ended_at_ms,
                s.main_process_name,
                s.window_titles_json,
                s.frame_count AS segment_frame_count
            FROM frames f
            LEFT JOIN window_events w ON f.window_event_id = w.event_id
            LEFT JOIN segments s ON f.segment_id = s.segment_id
            ORDER BY f.timestamp_ms DESC, f.frame_id DESC
            {limit_clause}
        )
        ORDER BY timestamp_ms ASC, frame_id ASC
    """
    return sqlite_rows(conn, query, args)


def chunked(values: list[str], size: int) -> Iterable[list[str]]:
    for index in range(0, len(values), size):
        yield values[index : index + size]


def load_ocr_aggregates(conn: sqlite3.Connection, frame_ids: list[str]) -> dict[str, dict[str, Any]]:
    aggregates: dict[str, dict[str, Any]] = {}
    for frame_id in frame_ids:
        aggregates[frame_id] = {
            "line_ids": [],
            "texts": [],
            "confidences": [],
            "bbox_area_sum": 0,
            "bbox_count": 0,
            "bbox_min_x": None,
            "bbox_min_y": None,
            "bbox_max_x": None,
            "bbox_max_y": None,
        }
    for batch in chunked(frame_ids, 600):
        placeholders = ",".join("?" for _ in batch)
        query = f"""
            SELECT source_rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence
            FROM ocr_lines
            WHERE frame_id IN ({placeholders})
            ORDER BY frame_id ASC, source_rowid ASC
        """
        for row in sqlite_rows(conn, query, tuple(batch)):
            item = aggregates.setdefault(str(row["frame_id"]), {
                "line_ids": [],
                "texts": [],
                "confidences": [],
                "bbox_area_sum": 0,
                "bbox_count": 0,
                "bbox_min_x": None,
                "bbox_min_y": None,
                "bbox_max_x": None,
                "bbox_max_y": None,
            })
            item["line_ids"].append(safe_int(row.get("source_rowid")))
            text = str(row.get("text") or "")
            item["texts"].append(text)
            confidence = row.get("confidence")
            if confidence is not None:
                item["confidences"].append(safe_float(confidence))
            x1 = safe_int(row.get("bbox_x1"))
            y1 = safe_int(row.get("bbox_y1"))
            x2 = safe_int(row.get("bbox_x2"))
            y2 = safe_int(row.get("bbox_y2"))
            width = max(x2 - x1, 0)
            height = max(y2 - y1, 0)
            if width > 0 and height > 0:
                item["bbox_area_sum"] += width * height
                item["bbox_count"] += 1
                item["bbox_min_x"] = x1 if item["bbox_min_x"] is None else min(item["bbox_min_x"], x1)
                item["bbox_min_y"] = y1 if item["bbox_min_y"] is None else min(item["bbox_min_y"], y1)
                item["bbox_max_x"] = x2 if item["bbox_max_x"] is None else max(item["bbox_max_x"], x2)
                item["bbox_max_y"] = y2 if item["bbox_max_y"] is None else max(item["bbox_max_y"], y2)
    return aggregates


def confidence_stats(values: list[float]) -> dict[str, float | int]:
    if not values:
        return {"count": 0, "mean": 0.0, "min": 0.0, "max": 0.0}
    return {
        "count": len(values),
        "mean": round(sum(values) / len(values), 8),
        "min": round(min(values), 8),
        "max": round(max(values), 8),
    }


def bbox_stats(aggregate: dict[str, Any]) -> dict[str, float | int]:
    return {
        "count": safe_int(aggregate.get("bbox_count")),
        "area_sum": safe_int(aggregate.get("bbox_area_sum")),
        "min_x": safe_int(aggregate.get("bbox_min_x")),
        "min_y": safe_int(aggregate.get("bbox_min_y")),
        "max_x": safe_int(aggregate.get("bbox_max_x")),
        "max_y": safe_int(aggregate.get("bbox_max_y")),
    }


def visual_ref_for_frame(data_root: Path, row: dict[str, Any]) -> tuple[str, str, int]:
    video_path = str(row.get("video_path") or "")
    storage_kind = str(row.get("storage_kind") or "")
    offset_ms = safe_int(row.get("offset_ms"))
    path = infer_visual_path(data_root, video_path, storage_kind, offset_ms)
    if path is None:
        return "", sha256_json({"visual_ref": "", "frame_id": row.get("frame_id", "")}), 0
    ref = normalize_path_ref(path, data_root)
    try:
        size = path.stat().st_size
    except OSError:
        size = 0
    return ref, path_fingerprint(ref), size


def build_observation(
    *,
    data_root: Path,
    row: dict[str, Any],
    previous_row: dict[str, Any] | None,
    ocr: dict[str, Any],
    projection_ref: dict[str, Any],
    fact_stream_available: bool,
) -> dict[str, Any]:
    text = "\n".join(str(value) for value in ocr.get("texts", []))
    text_hash = sha256_bytes(text.encode("utf-8", errors="replace"))
    visual_ref, visual_hash, visual_size = visual_ref_for_frame(data_root, row)
    title = str(row.get("window_title") or "")
    previous_title = str(previous_row.get("window_title") or "") if previous_row else ""
    frame = FrameRef(
        frame_id=str(row.get("frame_id") or ""),
        timestamp_ms=safe_int(row.get("timestamp_ms")),
        segment_id=str(row.get("segment_id") or ""),
        window_event_id=str(row.get("window_event_id") or ""),
        video_path_ref=str(row.get("video_path") or ""),
        offset_ms=safe_int(row.get("offset_ms")),
        storage_kind=str(row.get("storage_kind") or ""),
        visual_ref=visual_ref,
        visual_hash=visual_hash,
        file_size_bytes=visual_size,
    )
    window = WindowRef(
        window_event_id=str(row.get("joined_window_event_id") or row.get("window_event_id") or ""),
        trigger_reason=str(row.get("trigger_reason") or ""),
        window_title_hash=sha256_bytes(title.encode("utf-8", errors="replace")),
        window_title_length=len(title),
        process_name=str(row.get("process_name") or row.get("main_process_name") or ""),
        screen_rect=[
            row.get("screen_rect_x"),
            row.get("screen_rect_y"),
            row.get("screen_rect_w"),
            row.get("screen_rect_h"),
        ],
        previous_window_event_id=str(previous_row.get("joined_window_event_id") or previous_row.get("window_event_id") or "") if previous_row else "",
        previous_window_title_hash=sha256_bytes(previous_title.encode("utf-8", errors="replace")) if previous_row else "",
        previous_process_name=str(previous_row.get("process_name") or previous_row.get("main_process_name") or "") if previous_row else "",
    )
    ocr_ref = OcrRef(
        frame_id=str(row.get("frame_id") or ""),
        inherited_from_frame_id=str(row.get("ocr_inherited_from_frame_id") or ""),
        ocr_line_ids=[safe_int(value) for value in ocr.get("line_ids", [])],
        line_count=len(ocr.get("line_ids", [])),
        char_count=len(text),
        text_hash=text_hash,
        text_preview_ref=bounded_preview_ref(text),
        bbox_stats=bbox_stats(ocr),
        confidence_stats=confidence_stats([safe_float(value) for value in ocr.get("confidences", [])]),
        symbol_ratio=symbol_ratio(text),
        unicode_profile=unicode_profile(text),
    )
    visual_sidecar = VisualSidecarRef(
        visual_ref=visual_ref,
        visual_hash=visual_hash,
        visual_feature_ref="visual_sidecars.jsonl",
        visual_feature_method="predictive_round1_low_cost_image_descriptor_v1" if visual_ref else "not_available",
        visual_evidence_present=bool(visual_ref),
    )
    projection = ProjectionRef(**projection_ref)
    fact_ref = {
        "available": fact_stream_available,
        "snapshot_ref": "fact_stream/**/*.jsonl" if fact_stream_available else "",
        "visual_ref": "",
    }
    observation_payload = {
        "frame_ref": dataclass_to_dict(frame),
        "window_ref": dataclass_to_dict(window),
        "ocr_ref": dataclass_to_dict(ocr_ref),
        "visual_sidecar_ref": dataclass_to_dict(visual_sidecar),
        "fact_stream_ref": fact_ref,
        "projection_ref": dataclass_to_dict(projection),
    }
    observation_hash = sha256_json(observation_payload)
    return dataclass_to_dict(ObservationBundleV2(**observation_payload, observation_hash=observation_hash))


def build_transition_record(
    *,
    dataset_id: str,
    sequence_id: str,
    index: int,
    total: int,
    current: dict[str, Any],
    following: dict[str, Any],
    previous: dict[str, Any] | None,
    current_obs: dict[str, Any],
    following_obs: dict[str, Any],
    previous_obs: dict[str, Any] | None,
) -> dict[str, Any]:
    state_t = canonical_state_ref(current_obs, previous_obs, index, total)
    state_t1 = canonical_state_ref(following_obs, current_obs, index + 1, total + 1)
    timestamp_gap_ms = max(safe_int(following.get("timestamp_ms")) - safe_int(current.get("timestamp_ms")), 0)
    source_refs = {
        "source_root": "screen_memory",
        "frame_id": current_obs["frame_ref"]["frame_id"],
        "next_frame_id": following_obs["frame_ref"]["frame_id"],
        "window_event_id": current_obs["window_ref"]["window_event_id"],
        "next_window_event_id": following_obs["window_ref"]["window_event_id"],
        "segment_id": current_obs["frame_ref"]["segment_id"],
        "next_segment_id": following_obs["frame_ref"]["segment_id"],
        "ocr_line_ids": current_obs["ocr_ref"]["ocr_line_ids"],
        "image_path": current_obs["frame_ref"]["visual_ref"],
        "image_hash": current_obs["frame_ref"]["visual_hash"],
        "session_ref": "sessions/**/*.jsonl",
        "trace_ref": "traces/**/*.jsonl",
        "world_projection_ref": current_obs["projection_ref"]["world_current_ref"],
        "source_timestamp_ms": current_obs["frame_ref"]["timestamp_ms"],
    }
    source_artifact_hash = sha256_json(
        {
            "current_observation_hash": current_obs["observation_hash"],
            "following_observation_hash": following_obs["observation_hash"],
            "state_t": state_t["state_hash"],
            "state_t1": state_t1["state_hash"],
            "source_refs": source_refs,
        }
    )
    record = dataclass_to_dict(
        TransitionRowV2(
            schema_version=SCHEMA_VERSION,
            dataset_id=dataset_id,
            transition_id=f"{sequence_id}:transition-{index:08d}",
            sequence_id=sequence_id,
            sequence_index=index,
            timestamp_ms=safe_int(current.get("timestamp_ms")),
            timestamp_gap_ms=timestamp_gap_ms,
            observation_t=ObservationBundleV2(**current_obs),
            state_t=state_t,  # type: ignore[arg-type]
            actual_observation_t1=ObservationBundleV2(**following_obs),
            actual_state_t1=state_t1,  # type: ignore[arg-type]
            source_refs=source_refs,
            mechanical_strata={
                "all": "all",
                "blank_or_symbol_bucket": blank_or_symbol_bucket(
                    "" if current_obs["ocr_ref"]["char_count"] == 0 else "x" * current_obs["ocr_ref"]["char_count"]
                ),
            },
            split="train",
            hashes=TransitionHashesV2(
                source_artifact_hash=source_artifact_hash,
                candidate_input_hash=sha256_json({"pending": "candidate_input_hash"}),
                gold_hash=sha256_json(
                    {
                        "actual_observation_t1": following_obs["observation_hash"],
                        "actual_state_t1": state_t1["state_hash"],
                    }
                ),
            ),
        )
    )
    candidate = candidate_input_from_transition(record)
    record["hashes"]["candidate_input_hash"] = candidate["hashes"]["candidate_input_hash"]
    validate_transition_record(record)
    return record


def write_provenance(out_dir: Path, records: list[dict[str, Any]]) -> None:
    rows = []
    for record in records:
        refs = record["source_refs"]
        rows.append(
            {
                "schema_version": "cozmio_predictive_round1_provenance_ref_v1",
                "transition_id": record["transition_id"],
                "frame_id": refs.get("frame_id", ""),
                "next_frame_id": refs.get("next_frame_id", ""),
                "window_event_id": refs.get("window_event_id", ""),
                "segment_id": refs.get("segment_id", ""),
                "image_path": refs.get("image_path", ""),
                "image_hash": refs.get("image_hash", ""),
                "world_projection_ref": refs.get("world_projection_ref", ""),
                "source_timestamp_ms": refs.get("source_timestamp_ms", 0),
            }
        )
    write_jsonl(out_dir / "provenance_refs.jsonl", rows)


def split_artifacts(out_dir: Path, records: list[dict[str, Any]]) -> tuple[dict[str, str], dict[str, str]]:
    candidate_refs: dict[str, str] = {}
    gold_refs: dict[str, str] = {}
    for split in SPLITS:
        split_records = [record for record in records if record["split"] == split]
        candidates = [candidate_input_from_transition(record) for record in split_records]
        gold = [gold_from_transition(record) for record in split_records]
        for candidate in candidates:
            validate_candidate_input_record(candidate)
        for item in gold:
            validate_gold_record(item)
        candidate_path = out_dir / "candidate_inputs" / f"{split}.jsonl"
        gold_path = out_dir / "gold" / f"{split}.jsonl"
        write_jsonl(candidate_path, candidates)
        write_jsonl(gold_path, gold)
        candidate_refs[split] = candidate_path.relative_to(out_dir).as_posix()
        gold_refs[split] = gold_path.relative_to(out_dir).as_posix()
    return candidate_refs, gold_refs


def build_dataset(data_root: Path, out_dir: Path, max_transitions: int | None) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    inventory = write_inventory_outputs(data_root, out_dir)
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

    created_at = now_iso()
    run_limit = {
        "max_transitions": max_transitions,
        "selected_frame_rows": len(frame_rows),
        "selection_policy": "latest_chronological_slice" if max_transitions is not None else "all_frame_rows",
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
    sequence_id = f"round1-{dataset_id[-12:]}"
    projection_ref = load_projection_ref(data_root, inventory)
    fact_available = bool(inventory["coverage_report"].get("fact_stream_rows", 0))
    observations: list[dict[str, Any]] = []
    for index, row in enumerate(frame_rows):
        previous = frame_rows[index - 1] if index > 0 else None
        observations.append(
            build_observation(
                data_root=data_root,
                row=row,
                previous_row=previous,
                ocr=ocr_aggregates.get(str(row["frame_id"]), {}),
                projection_ref=projection_ref,
                fact_stream_available=fact_available,
            )
        )

    transition_total = len(frame_rows) - 1
    records = []
    for index in range(transition_total):
        previous_obs = observations[index - 1] if index > 0 else None
        record = build_transition_record(
            dataset_id=dataset_id,
            sequence_id=sequence_id,
            index=index,
            total=transition_total,
            current=frame_rows[index],
            following=frame_rows[index + 1],
            previous=frame_rows[index - 1] if index > 0 else None,
            current_obs=observations[index],
            following_obs=observations[index + 1],
            previous_obs=previous_obs,
        )
        records.append(record)

    split_report = assign_splits(records)
    strata_report = build_strata_report(records)
    transition_path = out_dir / "transition_dataset.jsonl"
    write_jsonl(transition_path, records)
    candidate_refs, gold_refs = split_artifacts(out_dir, records)
    write_provenance(out_dir, records)
    write_json(out_dir / "splits.json", split_report)
    write_json(out_dir / "strata_report.json", strata_report)

    retention_counts = {
        "ocr_empty_transitions": sum(1 for record in records if safe_int(record["observation_t"]["ocr_ref"]["line_count"]) == 0),
        "symbol_or_one_unit_transitions": sum(
            1
            for record in records
            if record["mechanical_strata"].get("blank_or_symbol_bucket") in {"mostly_symbolic", "one_visible_unit"}
        ),
        "visual_ref_transitions": sum(1 for record in records if record["observation_t"]["frame_ref"]["visual_ref"]),
        "visual_only_transitions": sum(
            1
            for record in records
            if record["observation_t"]["frame_ref"]["visual_ref"] and safe_int(record["observation_t"]["ocr_ref"]["line_count"]) == 0
        ),
    }
    coverage = dict(inventory["coverage_report"])
    coverage.update(
        {
            "transition_count": len(records),
            "selected_frame_rows": len(frame_rows),
            "run_limit": run_limit,
            "retention_counts": retention_counts,
            "smoke_only": split_report["smoke_only"],
            "winner_claim_allowed": split_report["winner_claim_allowed"],
        }
    )
    write_json(out_dir / "coverage_report.json", coverage)
    manifest = {
        "schema_version": DATASET_MANIFEST_VERSION,
        "dataset_id": dataset_id,
        "sequence_id": sequence_id,
        "builder_version": BUILDER_VERSION,
        "created_at": created_at,
        "data_root": str(data_root),
        "run_limit": run_limit,
        "transition_count": len(records),
        "transition_dataset_ref": transition_path.relative_to(out_dir).as_posix(),
        "candidate_input_refs": candidate_refs,
        "gold_refs": gold_refs,
        "source_inventory_ref": "source_inventory.json",
        "coverage_report_ref": "coverage_report.json",
        "projection_freshness_ref": "projection_freshness.json",
        "visual_sidecar_ref": "visual_sidecars.jsonl",
        "splits_ref": "splits.json",
        "strata_report_ref": "strata_report.json",
        "provenance_refs": "provenance_refs.jsonl",
        "retention_counts": retention_counts,
    }
    write_json(out_dir / "dataset_manifest.json", manifest)
    return manifest


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Predictive Round 1 transition dataset")
    parser.add_argument("--data-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--max-transitions", type=int)
    args = parser.parse_args()
    manifest = build_dataset(args.data_root, args.out, args.max_transitions)
    print(f"dataset_manifest={args.out / 'dataset_manifest.json'}")
    print(f"transition_dataset={args.out / 'transition_dataset.jsonl'}")
    print(f"transition_count={manifest['transition_count']}")
    print(f"run_limit={json.dumps(manifest['run_limit'], sort_keys=True)}")
    print(f"retention_counts={json.dumps(manifest['retention_counts'], sort_keys=True)}")


if __name__ == "__main__":
    main()
