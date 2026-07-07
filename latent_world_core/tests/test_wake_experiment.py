from __future__ import annotations

import json
import sys
from pathlib import Path
from typing import Any, Mapping


_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.eval.wake_experiment import (  # noqa: E402
    FORBIDDEN_SEMANTIC_FIELDS,
    TOP_LEVEL_EVIDENCE_FIELDS,
    build_wake_experiment,
)


def test_build_wake_experiment_writes_required_outputs(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-001"

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-001",
        command_args={"source_dir": str(source_dir), "sample_per_class": 1},
        sample_per_class=1,
    )

    assert (output_dir / "run_manifest.json").exists()
    assert (output_dir / "shadow_metrics.json").exists()
    assert (output_dir / "wake_observer_metrics.json").exists()
    assert (output_dir / "review_pack.jsonl").exists()
    assert (output_dir / "experiment_summary.json").exists()

    summary = _read_json(output_dir / "experiment_summary.json")
    manifest = _read_json(output_dir / "run_manifest.json")
    assert manifest["source_kind"] == "existing_artifact"
    assert manifest["source_record_count"] == 5
    assert manifest["quality_status"] == "diagnostic"
    assert summary["source_kind"] == "existing_artifact"
    assert summary["source_record_count"] == 5
    assert summary["sample_count"] == 3
    assert summary["decision_distribution"] == {
        "surface": 2,
        "null": 2,
        "prepare": 1,
        "other": 0,
    }
    assert summary["surface_count"] == 2
    assert summary["null_count"] == 2
    assert summary["prepare_count"] == 1
    assert summary["surface_rate"] == 0.4
    assert summary["null_rate"] == 0.4
    assert summary["dangling_refs"] == 0
    assert summary["dangling_ref_rate"] == 0.0
    assert summary["errors"] == 0
    assert summary["null_visible_interruptions"] == 1
    assert summary["null_calibration_issue_count"] == 1
    assert summary["quality_status"] == "diagnostic"
    assert manifest["metrics"]["source_kind"] == "existing_artifact"
    assert manifest["metrics"]["source_record_count"] == 5
    assert manifest["metrics"]["decision_distribution"] == summary["decision_distribution"]
    assert manifest["metrics"]["surface_rate"] == 0.4
    assert manifest["metrics"]["null_rate"] == 0.4
    assert manifest["metrics"]["dangling_refs"] == 0
    assert manifest["metrics"]["dangling_ref_rate"] == 0.0
    assert manifest["metrics"]["prepare_count"] == 1
    assert manifest["metrics"]["errors"] == 0
    assert manifest["metrics"]["quality_status"] == "diagnostic"


def test_review_pack_is_stratified_and_contains_review_fields(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-002"

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-002",
        sample_per_class=1,
    )

    rows = _read_jsonl(output_dir / "review_pack.jsonl")
    assert [row["stratum"] for row in rows] == ["surface", "null", "prepare"]
    assert [row["decision_type"] for row in rows] == ["surface", "null", "prepare"]

    for row in rows:
        assert row["event_id"]
        assert row["decision_type"]
        assert row["winner_anchor_id"]
        assert isinstance(row["ranked_anchor_ids"], list)
        assert "reason_text" in row
        assert "raw_text_snippet" in row
        assert row["artifact_refs"]["source_wake_decisions"].endswith("wake_decisions.jsonl")
        assert row["artifact_refs"]["run_shadow_metrics"].endswith("shadow_metrics.json")
        assert row["source_kind"] == "existing_artifact"
        assert row["source_record_count"] == 5
        assert row["decision_distribution"] == {
            "surface": 2,
            "null": 2,
            "prepare": 1,
            "other": 0,
        }
        assert row["surface_rate"] == 0.4
        assert row["null_rate"] == 0.4
        assert row["dangling_refs"] == 0
        assert row["dangling_ref_rate"] == 0.0
        assert row["prepare_count"] == 1
        assert row["errors"] == 0
        assert row["quality_status"] == "diagnostic"

    prepare_row = rows[2]
    assert prepare_row["raw_text_snippet"] == "prepare fallback snippet from shadow log"


def test_experiment_summary_counts_missing_fields(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-003"

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-003",
        sample_per_class=2,
    )

    missing = _read_json(output_dir / "experiment_summary.json")["missing_field_counts"]
    assert missing["event_id"] == 0
    assert missing["decision_type"] == 0
    assert missing["winner_anchor_id"] == 0
    assert missing["ranked_anchor_ids"] == 1
    assert missing["reason_text"] == 1
    assert missing["raw_text_snippet"] == 1
    assert missing["artifact_refs"] == 4


def test_wake_experiment_outputs_do_not_write_forbidden_fields(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-004"

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-004",
        sample_per_class=2,
    )

    for path in (
        output_dir / "run_manifest.json",
        output_dir / "shadow_metrics.json",
        output_dir / "wake_observer_metrics.json",
        output_dir / "review_pack.jsonl",
        output_dir / "experiment_summary.json",
    ):
        if path.suffix == ".jsonl":
            for row in _read_jsonl(path):
                _assert_no_forbidden_keys(row)
                _assert_no_top_level_evidence_keys(row)
        else:
            data = _read_json(path)
            _assert_no_forbidden_keys(data)
            _assert_no_top_level_evidence_keys(data)


def test_source_kind_marks_replay_fallback_when_raw_ocr_is_empty(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-005"
    raw_ocr = tmp_path / "raw_ocr_export.jsonl"
    raw_ocr.write_text("", encoding="utf-8")
    _write_jsonl(
        source_dir / "evidence_events.jsonl",
        [
            {
                "id": "evt-surface-1",
                "kind": "ocr_span",
                "raw_text": "surface text",
                "source": "fixed_replay_wake_arena_mixed",
                "captured_at": "2026-07-07T00:00:00+00:00",
                "privacy_level": "local_only",
                "location": {"sample_id": "wa_surface_001"},
            }
        ],
    )

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-005",
        evidence_path=raw_ocr,
        sample_per_class=1,
    )

    manifest = _read_json(output_dir / "run_manifest.json")
    summary = _read_json(output_dir / "experiment_summary.json")
    assert manifest["source_kind"] == "wake_arena_replay"
    assert manifest["source_record_count"] == 5
    assert manifest["quality_status"] == "diagnostic"
    assert manifest["input_facts"]["evidence_path"]["exists"] is True
    assert manifest["input_facts"]["evidence_path"]["size_bytes"] == 0
    assert manifest["output_paths"]["input_evidence"].endswith("input_evidence.jsonl")
    assert (output_dir / "input_evidence.jsonl").exists()
    assert summary["source_kind"] == "wake_arena_replay"
    assert summary["source_record_count"] == 5
    assert summary["quality_status"] == "diagnostic"


def test_source_kind_marks_raw_ocr_export_when_evidence_path_has_bytes(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-006"
    raw_ocr = tmp_path / "raw_ocr_export.jsonl"
    raw_ocr.write_text("{\"id\":\"evt-real\"}\n", encoding="utf-8")

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-006",
        evidence_path=raw_ocr,
        sample_per_class=1,
    )

    manifest = _read_json(output_dir / "run_manifest.json")
    summary = _read_json(output_dir / "experiment_summary.json")
    assert manifest["source_kind"] == "raw_ocr_export"
    assert manifest["source_record_count"] == 5
    assert manifest["quality_status"] == "diagnostic"
    assert manifest["input_facts"]["evidence_path"]["size_bytes"] > 0
    assert summary["source_kind"] == "raw_ocr_export"
    assert manifest["metrics"]["source_kind"] == "raw_ocr_export"
    assert manifest["metrics"]["source_record_count"] == 5
    assert manifest["metrics"]["surface_rate"] == 0.4
    assert manifest["metrics"]["null_rate"] == 0.4
    assert manifest["metrics"]["quality_status"] == "diagnostic"
    assert summary["quality_status"] == "diagnostic"


def test_source_kind_prefers_replay_marker_over_nonempty_raw_ocr(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-007"
    raw_ocr = tmp_path / "raw_ocr_export.jsonl"
    raw_ocr.write_text("{\"id\":\"evt-real\"}\n", encoding="utf-8")
    _write_jsonl(
        source_dir / "evidence_events.jsonl",
        [
            {
                "id": "evt-surface-1",
                "kind": "ocr_span",
                "raw_text": "surface text",
                "source": "fixed_replay_wake_arena_mixed",
                "captured_at": "2026-07-07T00:00:00+00:00",
                "privacy_level": "local_only",
                "location": {"sample_id": "wa_surface_001"},
            }
        ],
    )

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-007",
        evidence_path=raw_ocr,
        sample_per_class=1,
    )

    manifest = _read_json(output_dir / "run_manifest.json")
    summary = _read_json(output_dir / "experiment_summary.json")
    assert manifest["source_kind"] == "wake_arena_replay"
    assert manifest["input_facts"]["evidence_path"]["size_bytes"] > 0
    assert summary["source_kind"] == "wake_arena_replay"


def test_dangling_refs_mark_experiment_blocked(tmp_path: Path) -> None:
    source_dir = _write_source_fixture(tmp_path)
    output_dir = tmp_path / "wake_experiments" / "run-008"
    decisions_path = source_dir / "wake_decisions.jsonl"
    decisions = _read_jsonl(decisions_path)
    decisions[0]["evidence_refs"] = ["evt-surface-1", "missing-evidence-ref"]
    _write_jsonl(decisions_path, decisions)

    build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id="run-008",
        sample_per_class=1,
    )

    manifest = _read_json(output_dir / "run_manifest.json")
    summary = _read_json(output_dir / "experiment_summary.json")
    review_rows = _read_jsonl(output_dir / "review_pack.jsonl")
    assert summary["dangling_refs"] == 1
    assert summary["dangling_ref_rate"] == 0.2
    assert summary["quality_status"] == "blocked"
    assert manifest["quality_status"] == "blocked"
    assert manifest["metrics"]["dangling_refs"] == 1
    assert manifest["metrics"]["dangling_ref_rate"] == 0.2
    assert manifest["metrics"]["quality_status"] == "blocked"
    assert review_rows[0]["dangling_refs"] == 1
    assert review_rows[0]["dangling_ref_rate"] == 0.2
    assert review_rows[0]["quality_status"] == "blocked"


def _write_source_fixture(tmp_path: Path) -> Path:
    source_dir = tmp_path / "wake_mainline"
    source_dir.mkdir()
    decisions = [
        {
            "event_id": "evt-surface-1",
            "decision_id": "decision-surface-1",
            "decision_type": "surface",
            "winner_anchor_id": "A1",
            "ranked_anchor_ids": ["A1", "NULL"],
            "reason_text": "supported by visible evidence",
            "raw_text_snippet": "surface source snippet",
            "surface_message": "surface message",
            "artifact_refs": {"shadow_log": "shadow_log.jsonl"},
        },
        {
            "event_id": "evt-surface-2",
            "decision_id": "decision-surface-2",
            "decision_type": "surface",
            "winner_anchor_id": "A2",
            "ranked_anchor_ids": ["A2", "NULL"],
            "reason_text": "",
            "raw_text_snippet": "surface missing reason",
            "surface_message": "surface message",
        },
        {
            "event_id": "evt-null-1",
            "decision_id": "decision-null-1",
            "decision_type": "null",
            "winner_anchor_id": "NULL",
            "ranked_anchor_ids": ["NULL"],
            "reason_text": "no supporting anchor",
            "raw_text_snippet": "null source snippet",
            "surface_message": None,
        },
        {
            "event_id": "evt-null-2",
            "decision_id": "decision-null-2",
            "decision_type": "null",
            "winner_anchor_id": "NULL",
            "ranked_anchor_ids": [],
            "reason_text": "no supporting anchor",
            "raw_text_snippet": "bad null visible surface",
            "surface_message": "should not be visible",
        },
        {
            "event_id": "evt-prepare-1",
            "decision_id": "decision-prepare-1",
            "decision_type": "prepare",
            "winner_anchor_id": "P1",
            "ranked_anchor_ids": ["P1", "NULL"],
            "reason_text": "watch this anchor",
        },
    ]
    shadow_log = [
        {
            "event_id": decision["event_id"],
            "decision_type": decision["decision_type"],
            "winner_anchor_id": decision["winner_anchor_id"],
            "ranked_anchor_ids": decision["ranked_anchor_ids"],
            "reason_text": decision["reason_text"],
            "event_text_snippet": (
                "prepare fallback snippet from shadow log"
                if decision["event_id"] == "evt-prepare-1"
                else decision.get("raw_text_snippet", "")
            ),
            "evidence_refs": [decision["event_id"], decision["winner_anchor_id"]],
            "latency_ms": 1.0,
        }
        for decision in decisions
    ]
    _write_jsonl(source_dir / "wake_decisions.jsonl", decisions)
    _write_jsonl(source_dir / "shadow_log.jsonl", shadow_log)
    return source_dir


def _write_jsonl(path: Path, rows: list[Mapping[str, Any]]) -> None:
    path.write_text(
        "".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows),
        encoding="utf-8",
    )


def _read_json(path: Path) -> dict[str, Any]:
    return json.loads(path.read_text(encoding="utf-8"))


def _read_jsonl(path: Path) -> list[dict[str, Any]]:
    return [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]


def _assert_no_forbidden_keys(value: Any) -> None:
    if isinstance(value, Mapping):
        for key, item in value.items():
            assert key not in FORBIDDEN_SEMANTIC_FIELDS
            _assert_no_forbidden_keys(item)
    elif isinstance(value, list):
        for item in value:
            _assert_no_forbidden_keys(item)


def _assert_no_top_level_evidence_keys(value: Mapping[str, Any]) -> None:
    for key in TOP_LEVEL_EVIDENCE_FIELDS:
        assert key not in value
