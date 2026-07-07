from __future__ import annotations

import json
from pathlib import Path
from unittest.mock import patch

from latent_world_core.eval.wake_experiment import build_wake_experiment
from latent_world_core.scripts.redline_wake_checks import latest_raw_ocr_experiment_is_clean
from latent_world_core.scripts import run_wake_experiment


def test_raw_ocr_summary_blocks_sample_anchor_contamination(tmp_path: Path) -> None:
    source_dir = tmp_path / "mainline_artifacts"
    source_dir.mkdir()
    _write_jsonl(
        source_dir / "wake_decisions.jsonl",
        [_contaminated_record()],
    )
    _write_jsonl(source_dir / "shadow_log.jsonl", [_contaminated_record()])
    raw_ocr = tmp_path / "raw_ocr_export.jsonl"
    raw_ocr.write_text('{"id":"screen:1"}\n', encoding="utf-8")

    result = build_wake_experiment(
        source_dir=source_dir,
        output_dir=tmp_path / "run",
        run_id="run",
        evidence_path=raw_ocr,
        sample_per_class=1,
        source_kind_override="raw_ocr_export",
    )

    summary = json.loads(Path(result["experiment_summary"]).read_text(encoding="utf-8"))
    assert summary["source_kind"] == "raw_ocr_export"
    assert summary["sample_anchor_winner_count"] == 1
    assert summary["sample_evidence_ref_count"] == 2
    assert summary["keyword_reason_count"] == 1
    assert summary["non_null_surface_upgrade_count"] == 1
    assert summary["quality_status"] == "blocked_by_sample_contamination"


def test_raw_ocr_rerun_command_does_not_pass_samples(tmp_path: Path, monkeypatch) -> None:
    raw_ocr = tmp_path / "raw_ocr_export.jsonl"
    raw_ocr.write_text('{"id":"screen:1"}\n', encoding="utf-8")
    captured: dict[str, list[str]] = {}

    def fake_run(command: list[str], **kwargs: object) -> None:
        captured["command"] = command
        source_dir = Path(command[command.index("--output-dir") + 1])
        source_dir.mkdir(parents=True, exist_ok=True)
        _write_jsonl(
            source_dir / "wake_decisions.jsonl",
            [
                {
                    "event_id": "screen:1",
                    "decision_type": "null",
                    "winner_anchor_id": "NULL",
                    "ranked_anchor_ids": ["NULL"],
                    "reason_text": "Null Anchor 胜出。",
                    "raw_text_snippet": "ocr text",
                    "evidence_refs": ["screen:1"],
                }
            ],
        )

    monkeypatch.setattr(
        "sys.argv",
        [
            "run_wake_experiment.py",
            "--rerun-mainline",
            "--run-id",
            "run",
            "--output-root",
            str(tmp_path / "experiments"),
            "--evidence-path",
            str(raw_ocr),
        ],
    )
    with patch.object(run_wake_experiment.subprocess, "run", side_effect=fake_run):
        assert run_wake_experiment.main() == 0

    assert "--samples" not in captured["command"]
    assert all("wake_arena_samples.jsonl" not in item for item in captured["command"])


def test_run_wake_experiment_rejects_raw_ocr_samples(monkeypatch) -> None:
    monkeypatch.setattr(
        "sys.argv",
        [
            "run_wake_experiment.py",
            "--samples",
            "data/wake_arena_samples.jsonl",
        ],
    )

    assert run_wake_experiment.main() == 2


def test_latest_raw_ocr_redline_blocks_surface_upgrade_count(tmp_path: Path) -> None:
    summary_dir = tmp_path / "wake_experiments" / "run"
    summary_dir.mkdir(parents=True)
    (summary_dir / "experiment_summary.json").write_text(
        json.dumps(
            {
                "source_kind": "raw_ocr_export",
                "sample_anchor_winner_count": 0,
                "sample_evidence_ref_count": 0,
                "keyword_reason_count": 0,
                "non_null_surface_upgrade_count": 1,
                "quality_status": "blocked_by_non_null_surface_upgrade",
            },
            ensure_ascii=False,
        ),
        encoding="utf-8",
    )

    passed, evidence = latest_raw_ocr_experiment_is_clean(tmp_path)

    assert passed is False
    assert "non_null_surface_upgrade_count=1" in evidence
    assert "quality_status=blocked_by_non_null_surface_upgrade" in evidence


def _write_jsonl(path: Path, rows: list[dict[str, object]]) -> None:
    path.write_text(
        "".join(json.dumps(row, ensure_ascii=False) + "\n" for row in rows),
        encoding="utf-8",
    )


def _contaminated_record() -> dict[str, object]:
    return {
        "event_id": "screen:1",
        "decision_type": "surface",
        "winner_anchor_id": "wa_capability_001:A",
        "ranked_anchor_ids": ["wa_capability_001:A", "NULL"],
        "reason_text": "事件文本与该锚点文本存在关键词重合。",
        "raw_text_snippet": "ocr text",
        "evidence_refs": ["screen:1", "wa_capability_001:A", "wa_capability_001:event"],
    }
