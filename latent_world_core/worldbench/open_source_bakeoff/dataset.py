from __future__ import annotations

import argparse
import json
import unicodedata
from collections import Counter
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable

from .canonical import (
    STATE_CHANNELS,
    canonical_state_hash,
    file_sha256,
    sha256_json,
)
from .schema import (
    SCHEMA_VERSION,
    SPLITS,
    DatasetManifest,
    DisturbanceRef,
    ObservationRef,
    StateRef,
    TransitionHashes,
    TransitionRecord,
    TransitionTimestamps,
    candidate_input_from_transition,
    dataclass_to_dict,
    gold_from_transition,
    validate_candidate_input_record,
    validate_gold_record,
    validate_transition_record,
    write_json,
)


MANIFEST_VERSION = "cozmio_transition_dataset_manifest_v1"
CANONICALIZER_VERSION = "open_source_bakeoff_dataset_builder_rp3_v1"
ROLLOUT_HORIZON = 5


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def load_json(path: Path) -> dict[str, Any]:
    with path.open("r", encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, dict):
        raise ValueError(f"{path} must contain a JSON object")
    return data


def iter_jsonl(path: Path) -> Iterable[dict[str, Any]]:
    with path.open("r", encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, start=1):
            text = line.rstrip("\n")
            if text == "":
                continue
            data = json.loads(text)
            if not isinstance(data, dict):
                raise ValueError(f"{path}:{line_number} must contain a JSON object")
            yield data


def write_jsonl(path: Path, records: Iterable[dict[str, Any]]) -> int:
    path.parent.mkdir(parents=True, exist_ok=True)
    count = 0
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            json.dump(record, handle, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
            handle.write("\n")
            count += 1
    return count


def resolve_ref(ref: str, manifest_path: Path) -> Path:
    path = Path(ref)
    if path.is_absolute() and path.exists():
        return path
    cwd_path = Path.cwd() / path
    if cwd_path.exists():
        return cwd_path
    manifest_relative = manifest_path.parent / path.name
    if manifest_relative.exists():
        return manifest_relative
    return cwd_path


def safe_int(value: Any, default: int = 0) -> int:
    try:
        return int(value)
    except (TypeError, ValueError):
        return default


def parse_timestamp_ms(value: Any) -> int | None:
    if value is None or value == "":
        return None
    try:
        number = float(value)
    except (TypeError, ValueError):
        return None
    if number > 10_000_000_000:
        return int(number)
    return int(number * 1000)


def timestamp_gap_bucket(previous: Any, current: Any) -> str:
    prev_ms = parse_timestamp_ms(previous)
    curr_ms = parse_timestamp_ms(current)
    if prev_ms is None or curr_ms is None:
        return "unknown"
    gap = max(curr_ms - prev_ms, 0)
    if gap == 0:
        return "zero"
    if gap < 1000:
        return "lt_1s"
    if gap < 10_000:
        return "1s_10s"
    if gap < 60_000:
        return "10s_60s"
    return "gte_60s"


def text_length_bucket(text: str) -> str:
    length = len(text)
    if length == 0:
        return "len_0"
    if length == 1:
        return "len_1"
    if length <= 8:
        return "len_2_8"
    if length <= 32:
        return "len_9_32"
    if length <= 128:
        return "len_33_128"
    return "len_gt_128"


def unicode_category_counts(text: str) -> dict[str, int]:
    counts: Counter[str] = Counter()
    for char in text:
        counts[unicodedata.category(char)] += 1
    return dict(sorted(counts.items()))


def state_channel_stats(values: list[Any]) -> dict[str, float | int]:
    numbers = [float(value) for value in values]
    if not numbers:
        return {"sum": 0.0, "max": 0.0, "nonzero_count": 0}
    return {
        "sum": round(sum(numbers), 8),
        "max": round(max(numbers), 8),
        "nonzero_count": sum(1 for value in numbers if value != 0.0),
    }


def snapshot_channel_values(snapshot: dict[str, Any]) -> dict[str, list[float]]:
    values: dict[str, list[float]] = {}
    for channel in STATE_CHANNELS:
        raw = snapshot.get(channel)
        if not isinstance(raw, list):
            raise ValueError(f"state snapshot missing channel {channel}")
        values[channel] = [round(float(value), 8) for value in raw]
    return values


def build_state_ref(snapshot_path: Path, tick: int) -> StateRef:
    snapshot = load_json(snapshot_path)
    state_hash, channel_hashes = canonical_state_hash(snapshot)
    channel_values = snapshot_channel_values(snapshot)
    channel_stats = {
        channel: state_channel_stats(channel_values[channel])
        for channel in STATE_CHANNELS
    }
    return StateRef(
        state_ref=f"sealed_field_snapshot:{tick}:{state_hash[-12:]}",
        projection="full_field_v1",
        channels=list(STATE_CHANNELS),
        cells=safe_int(snapshot.get("cells")),
        state_hash=state_hash,
        channel_hashes=channel_hashes,
        channel_stats=channel_stats,
        channel_values=channel_values,
    )


def split_for_index(index: int, total: int) -> str:
    if total <= 0:
        return "train"
    train_end = max(1, int(total * 0.60))
    validation_end = max(train_end, int(total * 0.75))
    test_end = max(validation_end, int(total * 0.90))
    if index < train_end:
        return "train"
    if index < validation_end:
        return "validation"
    if index < test_end:
        return "test"
    return "stress"


def split_ranges(records: list[dict[str, Any]]) -> dict[str, dict[str, Any]]:
    ranges: dict[str, dict[str, Any]] = {}
    for split in SPLITS:
        indices = [idx for idx, record in enumerate(records) if record["split"] == split]
        if not indices:
            ranges[split] = {
                "count": 0,
                "start_index": None,
                "end_index": None,
                "transition_id_start": "",
                "transition_id_end": "",
                "rollout_horizon": ROLLOUT_HORIZON,
                "rollout_start_indices": [],
            }
            continue
        start = min(indices)
        end = max(indices)
        rollout_starts = [
            idx for idx in indices
            if idx + ROLLOUT_HORIZON - 1 <= end
        ]
        ranges[split] = {
            "count": len(indices),
            "start_index": start,
            "end_index": end,
            "transition_id_start": records[start]["transition_id"],
            "transition_id_end": records[end]["transition_id"],
            "rollout_horizon": ROLLOUT_HORIZON,
            "rollout_start_indices": rollout_starts,
        }
    return ranges


def load_field_index(manifest: dict[str, Any], manifest_path: Path) -> dict[int, Path]:
    field_index: dict[int, Path] = {}
    for entry in manifest.get("field_snapshot_index", []):
        if not isinstance(entry, dict):
            continue
        tick = safe_int(entry.get("tick"), -1)
        ref = str(entry.get("ref", ""))
        if tick >= 0 and ref:
            field_index[tick] = resolve_ref(ref, manifest_path)
    return field_index


def load_disturbances(manifest: dict[str, Any], manifest_path: Path) -> list[dict[str, Any]]:
    ref = str(manifest.get("disturbance_trace_ref", ""))
    if not ref:
        return []
    path = resolve_ref(ref, manifest_path)
    if not path.exists():
        return []
    return list(iter_jsonl(path))


def load_raw_rows(manifest: dict[str, Any], manifest_path: Path) -> list[dict[str, Any]]:
    ref = str(manifest.get("raw_activity_log_ref", ""))
    if not ref:
        return []
    path = resolve_ref(ref, manifest_path)
    if not path.exists():
        return []
    return list(iter_jsonl(path))


def build_transition(
    *,
    dataset_id: str,
    sequence_id: str,
    created_at: str,
    tick_t: int,
    raw: dict[str, Any],
    previous_raw: dict[str, Any] | None,
    disturbance: dict[str, Any],
    state_t: StateRef,
    state_t1: StateRef,
    split: str,
    manifest_hash: str,
) -> dict[str, Any]:
    raw_ref = str(raw.get("record_id") or raw.get("source_ref") or f"raw:{tick_t + 1}")
    source_type = str(raw.get("source_type", ""))
    raw_text = str(raw.get("raw_text_or_event_payload", ""))
    raw_payload = raw.get("raw_payload", {})
    if not isinstance(raw_payload, dict):
        raw_payload = {"value": raw_payload}
    capture_metadata = raw.get("capture_metadata", {})
    if not isinstance(capture_metadata, dict):
        capture_metadata = {"value": capture_metadata}
    observation_hash = sha256_json(
        {
            "raw_activity_ref": raw_ref,
            "source_type": source_type,
            "raw_payload": raw_payload,
            "raw_text_or_event_payload": raw_text,
            "capture_metadata": capture_metadata,
        }
    )
    disturbance_hash = sha256_json(
        {
            "disturbance_id": disturbance.get("disturbance_id", ""),
            "dimension": disturbance.get("dimension", 0),
            "signal_id": disturbance.get("signal_id", ""),
            "vector_l2": disturbance.get("vector_l2", ""),
            "source_ref": raw.get("source_ref", ""),
        }
    )
    source_artifact_hash = sha256_json(
        {
            "manifest_hash": manifest_hash,
            "raw_ref": raw_ref,
            "state_t": state_t.state_hash,
            "state_t1": state_t1.state_hash,
            "disturbance": disturbance_hash,
        }
    )
    record = dataclass_to_dict(
        TransitionRecord(
            schema_version=SCHEMA_VERSION,
            dataset_id=dataset_id,
            sequence_id=sequence_id,
            transition_id=f"{sequence_id}:tick-{tick_t:08d}",
            tick_t=tick_t,
            observation_t=ObservationRef(
                raw_activity_ref=raw_ref,
                source_type=source_type,
                raw_payload=raw_payload,
                raw_text_or_event_payload=raw_text,
                capture_metadata=capture_metadata,
                observation_hash=observation_hash,
            ),
            disturbance_t=DisturbanceRef(
                disturbance_id=str(disturbance.get("disturbance_id", "")),
                input_vector_ref=str(disturbance.get("vector_ref", "")),
                dimension=safe_int(disturbance.get("dimension")),
                source_ref=str(raw.get("source_ref", raw_ref)),
                encoder_ref=str(disturbance.get("provenance", {}).get("encoders", {})),
                disturbance_hash=disturbance_hash,
            ),
            state_t=state_t,
            state_t1=state_t1,
            source_refs={
                "raw": raw_ref,
                "activity_signal": str(disturbance.get("signal_id", raw_ref)),
                "encoder": str(disturbance.get("signal_id", raw_ref)),
                "disturbance": str(disturbance.get("disturbance_id", "")),
            },
            timestamps=TransitionTimestamps(
                source_timestamp=str(raw.get("timestamp", "")),
                ingest_sequence=safe_int(raw.get("ingest_sequence")),
                arrival_order=safe_int(raw.get("arrival_order")),
                dataset_created_at=created_at,
            ),
            split=split,  # type: ignore[arg-type]
            hashes=TransitionHashes(
                source_artifact_hash=source_artifact_hash,
                candidate_input_hash="sha256:" + ("0" * 64),
                gold_hash=state_t1.state_hash,
            ),
        )
    )
    candidate = candidate_input_from_transition(record)
    record["hashes"]["candidate_input_hash"] = candidate["hashes"]["candidate_input_hash"]
    record["mechanical_strata"] = {
        "text_length_bucket": text_length_bucket(raw_text),
        "timestamp_gap_bucket": timestamp_gap_bucket(
            previous_raw.get("timestamp") if previous_raw else None,
            raw.get("timestamp"),
        ),
        "source_type": source_type,
        "unicode_category_counts": unicode_category_counts(raw_text),
    }
    validate_transition_record(record)
    return record


def build_strata_report(records: list[dict[str, Any]]) -> dict[str, Any]:
    text_buckets: Counter[str] = Counter()
    gap_buckets: Counter[str] = Counter()
    source_types: Counter[str] = Counter()
    unicode_counts: Counter[str] = Counter()
    duplicate_runs: Counter[str] = Counter()
    previous_text: str | None = None
    run_length = 0
    for record in records:
        strata = record.get("mechanical_strata", {})
        text = str(record.get("observation_t", {}).get("raw_text_or_event_payload", ""))
        text_buckets[str(strata.get("text_length_bucket", "unknown"))] += 1
        gap_buckets[str(strata.get("timestamp_gap_bucket", "unknown"))] += 1
        source_types[str(strata.get("source_type", "unknown"))] += 1
        for category, count in strata.get("unicode_category_counts", {}).items():
            unicode_counts[str(category)] += safe_int(count)
        if previous_text is None:
            previous_text = text
            run_length = 1
        elif text == previous_text:
            run_length += 1
        else:
            duplicate_runs[str(run_length)] += 1
            previous_text = text
            run_length = 1
    if previous_text is not None:
        duplicate_runs[str(run_length)] += 1
    return {
        "schema_version": "cozmio_transition_strata_report_v1",
        "transition_count": len(records),
        "text_length_bucket_counts": dict(sorted(text_buckets.items())),
        "timestamp_gap_bucket_counts": dict(sorted(gap_buckets.items())),
        "source_type_counts": dict(sorted(source_types.items())),
        "unicode_category_counts": dict(sorted(unicode_counts.items())),
        "duplicate_run_length_counts": dict(sorted(duplicate_runs.items(), key=lambda item: int(item[0]))),
        "retention_policy": "all_complete_adjacent_transitions_retained_no_text_filter",
    }


def write_outputs(
    *,
    out_dir: Path,
    manifest_path: Path,
    manifest: dict[str, Any],
    records: list[dict[str, Any]],
    skipped_counts: dict[str, int],
    created_at: str,
    dataset_id: str,
) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    candidate_dir = out_dir / "candidate_inputs"
    gold_dir = out_dir / "gold"
    transition_path = out_dir / "transition_dataset.jsonl"
    write_jsonl(transition_path, records)

    candidate_refs: dict[str, str] = {}
    gold_refs: dict[str, str] = {}
    for split in SPLITS:
        split_records = [record for record in records if record["split"] == split]
        candidate_records = [candidate_input_from_transition(record) for record in split_records]
        gold_records = [gold_from_transition(record) for record in split_records]
        for candidate_record in candidate_records:
            validate_candidate_input_record(candidate_record)
        for gold_record in gold_records:
            validate_gold_record(gold_record)
        candidate_path = candidate_dir / f"{split}.jsonl"
        gold_path = gold_dir / f"{split}_state_t1.jsonl"
        write_jsonl(candidate_path, candidate_records)
        write_jsonl(gold_path, gold_records)
        candidate_refs[split] = candidate_path.relative_to(out_dir).as_posix()
        gold_refs[split] = gold_path.relative_to(out_dir).as_posix()

    splits_path = out_dir / "splits.json"
    split_payload = {
        "schema_version": "cozmio_transition_splits_v1",
        "split_names": list(SPLITS),
        "contiguous_by_sequence": True,
        "rollout_window_policy": "start indices are split-local and cannot cross split boundaries",
        "splits": split_ranges(records),
    }
    write_json(splits_path, split_payload)

    strata_path = out_dir / "strata_report.json"
    write_json(strata_path, build_strata_report(records))

    canaries = [
        {
            "transition_id": record["transition_id"],
            "split": record["split"],
            "candidate_input_hash": record["hashes"]["candidate_input_hash"],
        }
        for record in records
        if record["split"] in {"test", "stress"}
    ][: min(8, len(records))]
    dataset_manifest = dataclass_to_dict(
        DatasetManifest(
            schema_version=MANIFEST_VERSION,
            dataset_id=dataset_id,
            run_id=str(manifest.get("run_id", "")),
            source_manifest_ref=manifest_path.as_posix(),
            transition_dataset_ref=transition_path.relative_to(out_dir).as_posix(),
            splits_ref=splits_path.relative_to(out_dir).as_posix(),
            strata_report_ref=strata_path.relative_to(out_dir).as_posix(),
            candidate_input_refs=candidate_refs,
            gold_refs=gold_refs,
            transition_count=len(records),
            skipped_counts=skipped_counts,
            held_out_canaries=canaries,
            created_at=created_at,
        )
    )
    manifest_out = out_dir / "dataset_manifest.json"
    write_json(manifest_out, dataset_manifest)
    return dataset_manifest


def build_dataset(manifest_path: Path, out_dir: Path, max_transitions: int | None) -> dict[str, Any]:
    manifest = load_json(manifest_path)
    created_at = now_iso()
    manifest_hash = file_sha256(manifest_path)
    dataset_id = sha256_json(
        {
            "schema_version": SCHEMA_VERSION,
            "canonicalizer": CANONICALIZER_VERSION,
            "source_manifest_hash": manifest_hash,
            "max_transitions": max_transitions,
        }
    )
    sequence_id = str(manifest.get("run_id") or f"manifest-{manifest_hash[-12:]}")
    raw_rows = load_raw_rows(manifest, manifest_path)
    disturbances = load_disturbances(manifest, manifest_path)
    field_index = load_field_index(manifest, manifest_path)
    ticks = sorted(field_index)
    state_cache: dict[int, StateRef] = {}
    records: list[dict[str, Any]] = []
    skipped = {
        "raw_rows_total": len(raw_rows),
        "disturbance_rows_total": len(disturbances),
        "field_snapshots_total": len(ticks),
        "skipped_missing_state_t": 0,
        "skipped_missing_state_t1": 0,
        "skipped_missing_observation": 0,
        "skipped_missing_disturbance": 0,
        "skipped_non_adjacent_state": 0,
        "skipped_after_max_transitions": 0,
        "raw_rows_without_complete_transition": 0,
    }
    for tick in ticks:
        if max_transitions is not None and len(records) >= max_transitions:
            skipped["skipped_after_max_transitions"] += 1
            continue
        next_tick = tick + 1
        if tick not in field_index:
            skipped["skipped_missing_state_t"] += 1
            continue
        if next_tick not in field_index:
            skipped["skipped_missing_state_t1"] += 1
            continue
        raw_index = next_tick - 1
        if raw_index < 0 or raw_index >= len(raw_rows):
            skipped["skipped_missing_observation"] += 1
            continue
        if raw_index < 0 or raw_index >= len(disturbances):
            skipped["skipped_missing_disturbance"] += 1
            continue
        if tick not in state_cache:
            state_cache[tick] = build_state_ref(field_index[tick], tick)
        if next_tick not in state_cache:
            state_cache[next_tick] = build_state_ref(field_index[next_tick], next_tick)
        split = split_for_index(len(records), max_transitions or max(len(ticks) - 1, 1))
        previous_raw = raw_rows[raw_index - 1] if raw_index > 0 else None
        records.append(
            build_transition(
                dataset_id=dataset_id,
                sequence_id=sequence_id,
                created_at=created_at,
                tick_t=tick,
                raw=raw_rows[raw_index],
                previous_raw=previous_raw,
                disturbance=disturbances[raw_index],
                state_t=state_cache[tick],
                state_t1=state_cache[next_tick],
                split=split,
                manifest_hash=manifest_hash,
            )
        )
    used_arrivals = {
        safe_int(record["timestamps"]["arrival_order"])
        for record in records
        if safe_int(record["timestamps"]["arrival_order"]) > 0
    }
    skipped["raw_rows_without_complete_transition"] = max(len(raw_rows) - len(used_arrivals), 0)
    dataset_manifest = write_outputs(
        out_dir=out_dir,
        manifest_path=manifest_path,
        manifest=manifest,
        records=records,
        skipped_counts=skipped,
        created_at=created_at,
        dataset_id=dataset_id,
    )
    if not records:
        raise SystemExit("no complete adjacent state_t/state_t1 transitions were generated")
    return dataset_manifest


def main() -> None:
    parser = argparse.ArgumentParser(description="Build a sealed Worldbench transition dataset")
    parser.add_argument("--manifest", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--max-transitions", type=int)
    args = parser.parse_args()

    dataset_manifest = build_dataset(args.manifest, args.out, args.max_transitions)
    print(f"dataset_id={dataset_manifest['dataset_id']}")
    print(f"transition_count={dataset_manifest['transition_count']}")
    print(f"dataset_manifest={args.out / 'dataset_manifest.json'}")
    print(f"skipped_counts={json.dumps(dataset_manifest['skipped_counts'], sort_keys=True)}")


if __name__ == "__main__":
    main()
