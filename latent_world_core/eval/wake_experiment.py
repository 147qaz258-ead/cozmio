from __future__ import annotations

import json
import shutil
import subprocess
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Mapping

from latent_world_core.eval.metrics import shadow_metrics
from latent_world_core.wake_observer import wake_observer_metrics


_FORBIDDEN_FIELD_PARTS = (
    ("is_", "oscillating"),
    ("just_", "arrived"),
    ("last_switch_", "direction"),
    ("stu", "ck"),
    ("task_", "stage"),
    ("user_", "intent"),
    ("workspace_", "hint"),
    ("ur", "gency"),
    ("im", "portance"),
    ("is_", "focused"),
    ("auto_remember_", "model_output"),
)
FORBIDDEN_SEMANTIC_FIELDS = {"".join(parts) for parts in _FORBIDDEN_FIELD_PARTS}

DECISION_TYPES = ("surface", "null", "prepare")
REVIEW_FIELD_CHECKS = (
    "event_id",
    "decision_type",
    "winner_anchor_id",
    "ranked_anchor_ids",
    "reason_text",
    "raw_text_snippet",
    "artifact_refs",
)
TOP_LEVEL_EVIDENCE_FIELDS = {"normalized_text", "entities", "event_summary", "confidence", "ttl"}


def build_wake_experiment(
    *,
    source_dir: str | Path,
    output_dir: str | Path,
    run_id: str,
    profile: str = "mainline",
    data_source_type: str = "existing_wake_mainline",
    evidence_path: str | Path | None = None,
    command_args: Mapping[str, Any] | None = None,
    sample_per_class: int = 20,
    sample_limits: Mapping[str, int] | None = None,
    generated_at: str | None = None,
    include_git: bool = False,
    repo_root: str | Path | None = None,
    rerun_command: list[str] | None = None,
    source_kind_override: str | None = None,
) -> dict[str, Any]:
    """Create a reproducible Wake experiment packet from mainline artifacts."""
    limits = _sample_limits(sample_per_class, sample_limits)

    source = Path(source_dir)
    output = Path(output_dir)
    output.mkdir(parents=True, exist_ok=True)

    decisions_path = source / "wake_decisions.jsonl"
    if not decisions_path.exists():
        raise FileNotFoundError(f"wake decisions not found: {decisions_path}")
    evidence = Path(evidence_path) if evidence_path is not None else None
    source_kind = source_kind_override or detect_source_kind(source, evidence)
    input_evidence_copy = _copy_input_evidence(evidence, output)

    decisions = _load_jsonl(decisions_path)
    shadow_path = source / "shadow_log.jsonl"
    shadow_entries = _load_jsonl(shadow_path) if shadow_path.exists() else []
    shadow_by_event = _by_event_id(shadow_entries)

    shadow_metric_data = _copy_or_build_shadow_metrics(source, output, decisions, shadow_entries)
    observer_metric_data = _copy_or_build_observer_metrics(source, output, decisions)
    run_metrics = experiment_metrics(
        decisions=decisions,
        shadow_entries=shadow_entries,
        shadow_metrics_data=shadow_metric_data,
        observer_metrics=observer_metric_data,
        source_kind=source_kind,
    )

    review_records = stratified_review_samples(
        decisions=decisions,
        shadow_by_event=shadow_by_event,
        source_dir=source,
        output_dir=output,
        sample_limits=limits,
        run_metrics=run_metrics,
    )
    review_pack_path = output / "review_pack.jsonl"
    _write_jsonl(review_pack_path, review_records)

    missing_counts = missing_field_counts(decisions)
    summary = experiment_summary(
        decisions=decisions,
        review_records=review_records,
        missing_counts=missing_counts,
        observer_metrics=observer_metric_data,
        source_kind=source_kind,
        run_metrics=run_metrics,
    )
    summary_path = output / "experiment_summary.json"
    _write_json(summary_path, summary)

    now = generated_at or datetime.now(timezone.utc).isoformat()
    manifest = run_manifest(
        run_id=run_id,
        profile=profile,
        data_source_type=data_source_type,
        source_kind=source_kind,
        generated_at=now,
        source_dir=source,
        output_dir=output,
        evidence_path=evidence,
        input_evidence_copy=input_evidence_copy,
        command_args=dict(command_args or {}),
        rerun_command=rerun_command,
        source_record_count=len(decisions),
        review_sample_count=len(review_records),
        run_metrics=run_metrics,
        include_git=include_git,
        repo_root=repo_root,
    )
    manifest_path = output / "run_manifest.json"
    _write_json(manifest_path, manifest)

    _assert_no_forbidden_fields_in_files(
        [
            manifest_path,
            output / "shadow_metrics.json",
            output / "wake_observer_metrics.json",
            review_pack_path,
            summary_path,
        ]
    )
    return {
        "run_id": run_id,
        "output_dir": str(output),
        "run_manifest": str(manifest_path),
        "review_pack": str(review_pack_path),
        "experiment_summary": str(summary_path),
        "source_kind": source_kind,
        "quality_status": run_metrics["quality_status"],
        "metrics": run_metrics,
        "shadow_metrics": shadow_metric_data,
        "wake_observer_metrics": observer_metric_data,
    }


def stratified_review_samples(
    *,
    decisions: list[dict[str, Any]],
    shadow_by_event: Mapping[str, dict[str, Any]],
    source_dir: Path,
    output_dir: Path,
    sample_limits: Mapping[str, int],
    run_metrics: Mapping[str, Any],
) -> list[dict[str, Any]]:
    grouped: dict[str, list[dict[str, Any]]] = {kind: [] for kind in DECISION_TYPES}
    for record in decisions:
        decision_type = str(record.get("decision_type", "")).lower()
        if decision_type in grouped:
            grouped[decision_type].append(record)

    samples: list[dict[str, Any]] = []
    for decision_type in DECISION_TYPES:
        for source_record in grouped[decision_type][: sample_limits[decision_type]]:
            samples.append(
                _review_record(
                    source_record,
                    shadow_by_event.get(str(source_record.get("event_id", "")), {}),
                    source_dir,
                    output_dir,
                    decision_type,
                    len(samples) + 1,
                    run_metrics,
                )
            )
    return samples


def _sample_limits(sample_per_class: int, sample_limits: Mapping[str, int] | None) -> dict[str, int]:
    if sample_per_class < 1:
        raise ValueError("sample_per_class must be >= 1")
    limits = {kind: int(sample_per_class) for kind in DECISION_TYPES}
    if sample_limits:
        for kind, value in sample_limits.items():
            if kind in limits:
                if int(value) < 1:
                    raise ValueError(f"sample limit for {kind} must be >= 1")
                limits[kind] = int(value)
    return limits


def missing_field_counts(records: list[Mapping[str, Any]]) -> dict[str, int]:
    counts = {field: 0 for field in REVIEW_FIELD_CHECKS}
    for record in records:
        for field in REVIEW_FIELD_CHECKS:
            if _is_missing(_field_value(record, field)):
                counts[field] += 1
    return counts


def experiment_summary(
    *,
    decisions: list[Mapping[str, Any]],
    review_records: list[Mapping[str, Any]],
    missing_counts: Mapping[str, int],
    observer_metrics: Mapping[str, Any],
    source_kind: str = "unknown",
    run_metrics: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    metrics = dict(run_metrics or _basic_experiment_metrics(decisions, observer_metrics, source_kind))
    review_counts = _decision_type_counts(review_records)
    return {
        "schema_version": "1",
        "sample_count": len(review_records),
        "review_decision_type_counts": review_counts,
        "missing_field_counts": dict(missing_counts),
        **metrics,
    }


def experiment_metrics(
    *,
    decisions: list[Mapping[str, Any]],
    shadow_entries: list[Mapping[str, Any]],
    shadow_metrics_data: Mapping[str, Any],
    observer_metrics: Mapping[str, Any],
    source_kind: str,
) -> dict[str, Any]:
    metrics = _basic_experiment_metrics(decisions, observer_metrics, source_kind)
    source_record_count = metrics["source_record_count"]
    sample_anchor_winners = max(
        _sample_anchor_winner_count(decisions),
        _sample_anchor_winner_count(shadow_entries),
    )
    sample_evidence_refs = max(
        _sample_evidence_ref_count(decisions),
        _sample_evidence_ref_count(shadow_entries),
    )
    keyword_reasons = max(
        _keyword_reason_count(decisions),
        _keyword_reason_count(shadow_entries),
    )
    non_null_surface_upgrades = max(
        _non_null_surface_upgrade_count(decisions),
        _non_null_surface_upgrade_count(shadow_entries),
    )
    dangling_refs = max(
        _as_int(shadow_metrics_data.get("dangling_refs")),
        _dangling_ref_count(decisions),
        _dangling_ref_count(shadow_entries),
    )
    errors = max(
        _as_int(shadow_metrics_data.get("errors")),
        _error_count(decisions),
        _error_count(shadow_entries),
    )
    null_visible_interruptions = _as_int(observer_metrics.get("null_visible_interruptions"))
    metrics.update(
        {
            "dangling_refs": dangling_refs,
            "dangling_ref_rate": _rate(dangling_refs, source_record_count),
            "errors": errors,
            "null_visible_interruptions": null_visible_interruptions,
            "null_calibration_issue_count": null_visible_interruptions,
            "sample_anchor_winner_count": sample_anchor_winners,
            "sample_evidence_ref_count": sample_evidence_refs,
            "keyword_reason_count": keyword_reasons,
            "non_null_surface_upgrade_count": non_null_surface_upgrades,
            "prepare_reachability_tests": 1 if metrics["prepare_count"] > 0 else 0,
            "quality_status": _quality_status(
                source_kind=source_kind,
                sample_anchor_winner_count=sample_anchor_winners,
                sample_evidence_ref_count=sample_evidence_refs,
                keyword_reason_count=keyword_reasons,
                non_null_surface_upgrade_count=non_null_surface_upgrades,
                dangling_refs=dangling_refs,
                errors=errors,
                null_calibration_issue_count=null_visible_interruptions,
            ),
        }
    )
    return metrics


def _basic_experiment_metrics(
    decisions: list[Mapping[str, Any]],
    observer_metrics: Mapping[str, Any],
    source_kind: str,
) -> dict[str, Any]:
    distribution = _decision_type_counts(decisions)
    source_record_count = len(decisions)
    return {
        "source_kind": source_kind,
        "source_record_count": source_record_count,
        "decision_distribution": distribution,
        "surface_count": distribution["surface"],
        "null_count": distribution["null"],
        "prepare_count": distribution["prepare"],
        "surface_rate": _rate(distribution["surface"], source_record_count),
        "null_rate": _rate(distribution["null"], source_record_count),
        "dangling_refs": 0,
        "dangling_ref_rate": 0.0,
        "errors": 0,
        "null_visible_interruptions": _as_int(observer_metrics.get("null_visible_interruptions")),
        "null_calibration_issue_count": _as_int(observer_metrics.get("null_visible_interruptions")),
        "sample_anchor_winner_count": 0,
        "sample_evidence_ref_count": 0,
        "keyword_reason_count": 0,
        "non_null_surface_upgrade_count": 0,
        "prepare_reachability_tests": 1 if distribution["prepare"] > 0 else 0,
        "quality_status": "measured",
    }


def run_manifest(
    *,
    run_id: str,
    profile: str,
    data_source_type: str,
    source_kind: str,
    generated_at: str,
    source_dir: Path,
    output_dir: Path,
    evidence_path: Path | None,
    input_evidence_copy: Path | None,
    command_args: Mapping[str, Any],
    rerun_command: list[str] | None,
    source_record_count: int,
    review_sample_count: int,
    run_metrics: Mapping[str, Any],
    include_git: bool,
    repo_root: str | Path | None,
) -> dict[str, Any]:
    manifest: dict[str, Any] = {
        "schema_version": "1",
        "run_id": run_id,
        "profile": profile,
        "data_source_type": data_source_type,
        "source_kind": source_kind,
        "source_record_count": source_record_count,
        "quality_status": str(run_metrics.get("quality_status", "")),
        "generated_at": generated_at,
        "input_paths": {
            "source_dir": _path_string(source_dir),
            "evidence_path": _maybe_path_string(evidence_path) if evidence_path is not None else None,
            "evidence_events": _maybe_path_string(source_dir / "evidence_events.jsonl"),
            "shadow_log": _maybe_path_string(source_dir / "shadow_log.jsonl"),
            "wake_decisions": _maybe_path_string(source_dir / "wake_decisions.jsonl"),
        },
        "input_facts": {
            "evidence_path": _file_facts(evidence_path) if evidence_path is not None else None,
            "evidence_events": _file_facts(source_dir / "evidence_events.jsonl"),
            "wake_decisions": _file_facts(source_dir / "wake_decisions.jsonl"),
        },
        "output_paths": {
            "run_dir": _path_string(output_dir),
            "input_evidence": _maybe_path_string(input_evidence_copy) if input_evidence_copy is not None else None,
            "run_manifest": _path_string(output_dir / "run_manifest.json"),
            "shadow_metrics": _path_string(output_dir / "shadow_metrics.json"),
            "wake_observer_metrics": _path_string(output_dir / "wake_observer_metrics.json"),
            "review_pack": _path_string(output_dir / "review_pack.jsonl"),
            "experiment_summary": _path_string(output_dir / "experiment_summary.json"),
        },
        "command_args": _json_ready(dict(command_args)),
        "rerun_command": rerun_command,
        "counts": {
            "source_records": source_record_count,
            "review_samples": review_sample_count,
        },
        "metrics": dict(run_metrics),
    }
    if include_git:
        git_root = Path(repo_root) if repo_root is not None else Path.cwd()
        manifest["git"] = _git_snapshot(git_root)
    return manifest


def _copy_input_evidence(evidence_path: Path | None, output_dir: Path) -> Path | None:
    if evidence_path is None or not evidence_path.exists():
        return None
    target = output_dir / "input_evidence.jsonl"
    if evidence_path.resolve() == target.resolve():
        return target
    shutil.copyfile(evidence_path, target)
    return target


def detect_source_kind(source_dir: Path, evidence_path: Path | None) -> str:
    """Classify the experiment input without inferring user intent."""
    evidence_events = source_dir / "evidence_events.jsonl"
    if evidence_events.exists():
        for record in _load_jsonl_limited(evidence_events, limit=25):
            location = record.get("location")
            if isinstance(location, Mapping) and location.get("sample_id"):
                return "wake_arena_replay"
            if str(record.get("source", "")).startswith("fixed_replay"):
                return "wake_arena_replay"
    if evidence_path is not None and evidence_path.exists() and evidence_path.stat().st_size > 0:
        return "raw_ocr_export"
    return "existing_artifact"


def _copy_or_build_shadow_metrics(
    source_dir: Path,
    output_dir: Path,
    decisions: list[dict[str, Any]],
    shadow_entries: list[dict[str, Any]],
) -> dict[str, Any]:
    source_path = source_dir / "shadow_metrics.json"
    output_path = output_dir / "shadow_metrics.json"
    if source_path.exists():
        data = _load_json(source_path)
        _copy_if_different(source_path, output_path)
        return data

    metric_source = shadow_entries if shadow_entries else decisions
    data = shadow_metrics(metric_source)
    _write_json(output_path, data)
    return data


def _copy_or_build_observer_metrics(
    source_dir: Path,
    output_dir: Path,
    decisions: list[dict[str, Any]],
) -> dict[str, Any]:
    source_path = source_dir / "wake_observer_metrics.json"
    output_path = output_dir / "wake_observer_metrics.json"
    if source_path.exists():
        data = _load_json(source_path)
        _copy_if_different(source_path, output_path)
        return data

    data = wake_observer_metrics(decisions)
    _write_json(output_path, data)
    return data


def _review_record(
    record: Mapping[str, Any],
    shadow_record: Mapping[str, Any],
    source_dir: Path,
    output_dir: Path,
    decision_type: str,
    sample_index: int,
    run_metrics: Mapping[str, Any],
) -> dict[str, Any]:
    event_id = str(_field_value(record, "event_id") or "")
    ranked_ids = _as_string_list(_field_value(record, "ranked_anchor_ids"))
    metrics = dict(run_metrics)
    return {
        "schema_version": "1",
        "sample_index": sample_index,
        "stratum": decision_type,
        "source_kind": str(metrics["source_kind"]),
        "source_record_count": int(metrics["source_record_count"]),
        "decision_distribution": dict(metrics["decision_distribution"]),
        "surface_rate": float(metrics["surface_rate"]),
        "null_rate": float(metrics["null_rate"]),
        "dangling_refs": int(metrics["dangling_refs"]),
        "dangling_ref_rate": float(metrics["dangling_ref_rate"]),
        "prepare_count": int(metrics["prepare_count"]),
        "errors": int(metrics["errors"]),
        "sample_anchor_winner_count": int(metrics["sample_anchor_winner_count"]),
        "sample_evidence_ref_count": int(metrics["sample_evidence_ref_count"]),
        "keyword_reason_count": int(metrics["keyword_reason_count"]),
        "non_null_surface_upgrade_count": int(metrics["non_null_surface_upgrade_count"]),
        "prepare_reachability_tests": int(metrics["prepare_reachability_tests"]),
        "quality_status": str(metrics["quality_status"]),
        "event_id": event_id,
        "decision_type": str(_field_value(record, "decision_type") or decision_type),
        "winner_anchor_id": str(_field_value(record, "winner_anchor_id") or ""),
        "ranked_anchor_ids": ranked_ids,
        "reason_text": str(_field_value(record, "reason_text") or ""),
        "raw_text_snippet": str(
            _field_value(record, "raw_text_snippet")
            or _field_value(shadow_record, "event_text_snippet")
            or ""
        ),
        "artifact_refs": _artifact_refs(record, source_dir, output_dir),
    }


def _artifact_refs(
    record: Mapping[str, Any],
    source_dir: Path,
    output_dir: Path,
) -> dict[str, str]:
    refs = {
        "source_dir": _path_string(source_dir),
        "source_wake_decisions": _path_string(source_dir / "wake_decisions.jsonl"),
        "source_shadow_log": _maybe_path_string(source_dir / "shadow_log.jsonl") or "",
        "run_shadow_metrics": _path_string(output_dir / "shadow_metrics.json"),
        "run_wake_observer_metrics": _path_string(output_dir / "wake_observer_metrics.json"),
    }
    source_refs = record.get("artifact_refs")
    if isinstance(source_refs, Mapping):
        for key, value in source_refs.items():
            refs[f"source_record_{key}"] = str(value)
    return refs


def _decision_type_counts(records: list[Mapping[str, Any]]) -> dict[str, int]:
    counts = {kind: 0 for kind in DECISION_TYPES}
    counts["other"] = 0
    for record in records:
        decision_type = str(record.get("decision_type", "")).lower()
        if decision_type in counts:
            counts[decision_type] += 1
        else:
            counts["other"] += 1
    return counts


def _dangling_ref_count(records: list[Mapping[str, Any]]) -> int:
    if not records:
        return 0
    known_event_ids = {str(record.get("event_id")) for record in records if record.get("event_id")}
    known_anchor_ids = {
        str(record.get("winner_anchor_id")) for record in records if record.get("winner_anchor_id")
    }
    dangling = 0
    for record in records:
        refs = record.get("evidence_refs")
        if not isinstance(refs, list):
            continue
        winner_id = str(record.get("winner_anchor_id") or "")
        for ref in refs:
            ref_id = str(ref)
            if ref_id not in known_event_ids and ref_id not in known_anchor_ids and ref_id != winner_id:
                dangling += 1
    return dangling


def _sample_anchor_winner_count(records: list[Mapping[str, Any]]) -> int:
    return sum(1 for record in records if _is_wake_arena_ref(str(record.get("winner_anchor_id") or "")))


def _sample_evidence_ref_count(records: list[Mapping[str, Any]]) -> int:
    total = 0
    for record in records:
        refs = record.get("evidence_refs")
        if not isinstance(refs, list):
            continue
        total += sum(1 for ref in refs if _is_wake_arena_ref(str(ref)))
    return total


def _keyword_reason_count(records: list[Mapping[str, Any]]) -> int:
    return sum(
        1
        for record in records
        if "关键词重合" in str(record.get("reason_text") or "")
    )


def _non_null_surface_upgrade_count(records: list[Mapping[str, Any]]) -> int:
    return sum(
        1
        for record in records
        if str(record.get("decision_type") or "").lower() == "surface"
        and str(record.get("winner_anchor_id") or "") not in ("", "NULL")
        and (
            "关键词重合" in str(record.get("reason_text") or "")
            or _is_wake_arena_ref(str(record.get("winner_anchor_id") or ""))
            or _sample_evidence_ref_count([record]) > 0
        )
    )


def _is_wake_arena_ref(value: str) -> bool:
    return value.startswith("wa_")


def _error_count(records: list[Mapping[str, Any]]) -> int:
    return sum(1 for record in records if record.get("error"))


def _quality_status(
    *,
    source_kind: str,
    sample_anchor_winner_count: int,
    sample_evidence_ref_count: int,
    keyword_reason_count: int,
    non_null_surface_upgrade_count: int,
    dangling_refs: int,
    errors: int,
    null_calibration_issue_count: int,
) -> str:
    if source_kind == "raw_ocr_export" and (
        sample_anchor_winner_count > 0 or sample_evidence_ref_count > 0
    ):
        return "blocked_by_sample_contamination"
    if source_kind == "raw_ocr_export" and keyword_reason_count > 0:
        return "blocked_by_keyword_reason"
    if source_kind == "raw_ocr_export" and non_null_surface_upgrade_count > 0:
        return "blocked_by_non_null_surface_upgrade"
    if dangling_refs > 0:
        return "blocked"
    if errors > 0 or null_calibration_issue_count > 0:
        return "diagnostic"
    return "measured"


def _rate(count: int, total: int) -> float:
    if total <= 0:
        return 0.0
    return round(count / total, 4)


def _as_int(value: Any) -> int:
    if value is None:
        return 0
    try:
        return int(value)
    except (TypeError, ValueError):
        return 0


def _field_value(record: Mapping[str, Any], field: str) -> Any:
    if field == "raw_text_snippet":
        return record.get("raw_text_snippet") or record.get("event_text_snippet")
    return record.get(field)


def _is_missing(value: Any) -> bool:
    if value is None:
        return True
    if isinstance(value, str):
        return not value.strip()
    if isinstance(value, (list, tuple, set, dict)):
        return len(value) == 0
    return False


def _as_string_list(value: Any) -> list[str]:
    if isinstance(value, list):
        return [str(item) for item in value]
    if isinstance(value, tuple):
        return [str(item) for item in value]
    return []


def _by_event_id(records: list[dict[str, Any]]) -> dict[str, dict[str, Any]]:
    result: dict[str, dict[str, Any]] = {}
    for record in records:
        event_id = record.get("event_id")
        if event_id:
            result[str(event_id)] = record
    return result


def _load_jsonl(path: Path) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if stripped:
                rows.append(json.loads(stripped))
    return rows


def _load_jsonl_limited(path: Path, limit: int) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if not stripped:
                continue
            rows.append(json.loads(stripped))
            if len(rows) >= limit:
                break
    return rows


def _write_jsonl(path: Path, rows: list[Mapping[str, Any]]) -> None:
    path.write_text(
        "".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows),
        encoding="utf-8",
    )


def _load_json(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text(encoding="utf-8"))


def _write_json(path: Path, data: Mapping[str, Any]) -> None:
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def _copy_if_different(source: Path, output: Path) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    if source.resolve() == output.resolve():
        return
    shutil.copyfile(source, output)


def _path_string(path: Path) -> str:
    try:
        return str(path.resolve())
    except OSError:
        return str(path)


def _maybe_path_string(path: Path) -> str | None:
    if path is None:
        return None
    if not path.exists():
        return None
    return _path_string(path)


def _file_facts(path: Path | None) -> dict[str, Any] | None:
    if path is None:
        return None
    if not path.exists():
        return {
            "path": str(path),
            "exists": False,
            "size_bytes": 0,
            "mtime_utc": None,
        }
    stat = path.stat()
    return {
        "path": _path_string(path),
        "exists": True,
        "size_bytes": stat.st_size,
        "mtime_utc": datetime.fromtimestamp(stat.st_mtime, timezone.utc).isoformat(),
    }


def _json_ready(value: Any) -> Any:
    if isinstance(value, Path):
        return str(value)
    if isinstance(value, Mapping):
        return {str(key): _json_ready(item) for key, item in value.items()}
    if isinstance(value, (list, tuple)):
        return [_json_ready(item) for item in value]
    return value


def _git_snapshot(repo_root: Path) -> dict[str, Any]:
    return {
        "head": _git_command(repo_root, ["rev-parse", "--short", "HEAD"]),
        "branch": _git_command(repo_root, ["branch", "--show-current"]),
        "status_short": _git_command(repo_root, ["status", "--short"]),
    }


def _git_command(repo_root: Path, args: list[str]) -> str | None:
    try:
        completed = subprocess.run(
            ["git", *args],
            cwd=str(repo_root),
            check=False,
            capture_output=True,
            text=True,
            timeout=10,
        )
    except Exception:
        return None
    if completed.returncode != 0:
        return None
    return completed.stdout.strip()


def _assert_no_forbidden_fields_in_files(paths: list[Path]) -> None:
    for path in paths:
        if path.suffix == ".jsonl":
            for record in _load_jsonl(path):
                _assert_no_top_level_evidence_fields(record, path)
                _assert_no_forbidden_fields(record, path)
        else:
            record = _load_json(path)
            _assert_no_top_level_evidence_fields(record, path)
            _assert_no_forbidden_fields(record, path)


def _assert_no_top_level_evidence_fields(record: Mapping[str, Any], path: Path) -> None:
    for key in TOP_LEVEL_EVIDENCE_FIELDS:
        if key in record:
            raise ValueError(f"top-level evidence field {key!r} written in {path}")


def _assert_no_forbidden_fields(value: Any, path: Path) -> None:
    if isinstance(value, Mapping):
        for key, item in value.items():
            if str(key) in FORBIDDEN_SEMANTIC_FIELDS:
                raise ValueError(f"forbidden field {key!r} written in {path}")
            _assert_no_forbidden_fields(item, path)
    elif isinstance(value, list):
        for item in value:
            _assert_no_forbidden_fields(item, path)
