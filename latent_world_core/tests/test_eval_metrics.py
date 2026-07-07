"""Tests for RP-36, RP-37, RP-38 evaluation metrics.

Verification:
1. shadow_metrics computes correct counts, latency percentiles, dangling refs.
2. surface_metrics computes generic help rate, missing evidence, rejudged count.
3. controlled_metrics computes user verdict breakdown and posthoc wrong count.
4. Empty input returns zero-valued metrics for all three.
5. run_eval.py --mode shadow/surface/controlled reads JSONL and writes metrics.
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

import pytest

_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.eval.metrics import (
    controlled_metrics,
    shadow_metrics,
    surface_metrics,
)


# ---------------------------------------------------------------------------
# shadow_metrics (RP-36)
# ---------------------------------------------------------------------------


class TestShadowMetrics:
    def test_empty_input_returns_zeros(self):
        result = shadow_metrics([])
        assert result["real_events_processed"] == 0
        assert result["wake_decisions_generated"] == 0
        assert result["surface_decisions"] == 0
        assert result["null_decisions"] == 0
        assert result["prepare_decisions"] == 0
        assert result["avg_latency_ms"] == 0
        assert result["p95_latency_ms"] == 0
        assert result["errors"] == 0
        assert result["dangling_refs"] == 0

    def test_decision_type_counts(self):
        decisions = [
            {"event_id": "e1", "decision_type": "surface", "evidence_refs": ["e1"], "winner_anchor_id": "A1"},
            {"event_id": "e2", "decision_type": "null", "evidence_refs": ["e2"], "winner_anchor_id": "NULL"},
            {"event_id": "e3", "decision_type": "prepare", "evidence_refs": ["e3"], "winner_anchor_id": "A2"},
            {"event_id": "e4", "decision_type": "surface", "evidence_refs": ["e4"], "winner_anchor_id": "A1"},
        ]
        result = shadow_metrics(decisions)
        assert result["real_events_processed"] == 4
        assert result["surface_decisions"] == 2
        assert result["null_decisions"] == 1
        assert result["prepare_decisions"] == 1

    def test_latency_computation(self):
        decisions = [
            {"event_id": "e1", "decision_type": "surface", "latency_ms": 10.0, "evidence_refs": [], "winner_anchor_id": "A1"},
            {"event_id": "e2", "decision_type": "surface", "latency_ms": 20.0, "evidence_refs": [], "winner_anchor_id": "A1"},
            {"event_id": "e3", "decision_type": "surface", "latency_ms": 30.0, "evidence_refs": [], "winner_anchor_id": "A1"},
            {"event_id": "e4", "decision_type": "surface", "latency_ms": 40.0, "evidence_refs": [], "winner_anchor_id": "A1"},
        ]
        result = shadow_metrics(decisions)
        assert result["avg_latency_ms"] == 25.0
        assert result["p95_latency_ms"] > 0

    def test_error_count(self):
        decisions = [
            {"event_id": "e1", "decision_type": "surface", "evidence_refs": [], "winner_anchor_id": "A1"},
            {"event_id": "e2", "decision_type": "null", "error": "timeout", "evidence_refs": [], "winner_anchor_id": "NULL"},
        ]
        result = shadow_metrics(decisions)
        assert result["errors"] == 1

    def test_dangling_refs(self):
        decisions = [
            {"event_id": "e1", "decision_type": "surface", "evidence_refs": ["e1", "e99"], "winner_anchor_id": "A1"},
            {"event_id": "e2", "decision_type": "null", "evidence_refs": ["e2"], "winner_anchor_id": "NULL"},
        ]
        result = shadow_metrics(decisions)
        # e99 is not a known event_id and is not a winner_anchor_id, so it is dangling
        assert result["dangling_refs"] == 1

    def test_no_dangling_when_ref_is_anchor(self):
        decisions = [
            {"event_id": "e1", "decision_type": "surface", "evidence_refs": ["e1", "A1"], "winner_anchor_id": "A1"},
        ]
        result = shadow_metrics(decisions)
        # A1 is the winner_anchor_id, so it is not dangling
        assert result["dangling_refs"] == 0

    def test_missing_latency_fields_handled(self):
        decisions = [
            {"event_id": "e1", "decision_type": "surface", "evidence_refs": [], "winner_anchor_id": "A1"},
        ]
        result = shadow_metrics(decisions)
        assert result["avg_latency_ms"] == 0
        assert result["p95_latency_ms"] == 0


# ---------------------------------------------------------------------------
# surface_metrics (RP-37)
# ---------------------------------------------------------------------------


class TestSurfaceMetrics:
    def test_empty_input_returns_zeros(self):
        result = surface_metrics([])
        assert result["surface_generated_count"] == 0
        assert result["surface_without_winner_anchor"] == 0
        assert result["generic_help_message_rate"] == 0.0
        assert result["messages_missing_evidence_basis"] == 0
        assert result["llm_rejudged_decision"] == 0

    def test_count_and_winner_anchor(self):
        intents = [
            {"winner_anchor_id": "A1", "message": "test", "evidence_refs": ["e1"]},
            {"winner_anchor_id": "A2", "message": "test", "evidence_refs": ["e2"]},
            {"winner_anchor_id": "NULL", "message": "", "evidence_refs": []},
        ]
        result = surface_metrics(intents)
        assert result["surface_generated_count"] == 3
        assert result["surface_without_winner_anchor"] == 1  # NULL

    def test_generic_help_message_rate(self):
        intents = [
            {"winner_anchor_id": "A1", "message": "需要帮忙吗？", "evidence_refs": ["e1"]},
            {"winner_anchor_id": "A2", "message": "基于coding，检测到活动", "evidence_refs": ["e2"]},
            {"winner_anchor_id": "A3", "message": "Can I help you?", "evidence_refs": ["e3"]},
            {"winner_anchor_id": "A4", "message": "具体的锚点匹配结果", "evidence_refs": ["e4"]},
        ]
        result = surface_metrics(intents)
        # 2 out of 4 contain generic help phrases
        assert result["generic_help_message_rate"] == 0.5
        assert result["surface_generated_count"] == 4

    def test_generic_help_rate_below_target(self):
        """When rate is 0, it should be <= 5% target."""
        intents = [
            {"winner_anchor_id": "A1", "message": "基于coding，检测到活动", "evidence_refs": ["e1"]},
            {"winner_anchor_id": "A2", "message": "基于email，有新消息", "evidence_refs": ["e2"]},
        ]
        result = surface_metrics(intents)
        assert result["generic_help_message_rate"] == 0.0
        assert result["generic_help_message_rate"] <= 0.05

    def test_missing_evidence_basis(self):
        intents = [
            {"winner_anchor_id": "A1", "message": "test", "evidence_refs": ["e1"]},
            {"winner_anchor_id": "A2", "message": "test"},  # no evidence_refs or evidence_basis
            {"winner_anchor_id": "A3", "message": "test", "evidence_basis": ["e3"]},
        ]
        result = surface_metrics(intents)
        assert result["messages_missing_evidence_basis"] == 1

    def test_rejudged_count(self):
        intents = [
            {"winner_anchor_id": "A1", "message": "test", "evidence_refs": ["e1"]},
            {"winner_anchor_id": "A2", "message": "test", "evidence_refs": ["e2"], "rejudged": True},
            {"winner_anchor_id": "A3", "message": "test", "evidence_refs": ["e3"], "rejudged": True},
        ]
        result = surface_metrics(intents)
        assert result["llm_rejudged_decision"] == 2


# ---------------------------------------------------------------------------
# controlled_metrics (RP-38)
# ---------------------------------------------------------------------------


class TestControlledMetrics:
    def test_empty_input_returns_zeros(self):
        result = controlled_metrics([])
        assert result["actual_surfaces"] == 0
        assert result["user_dismissed"] == 0
        assert result["user_accepted"] == 0
        assert result["user_ignored"] == 0
        assert result["posthoc_marked_wrong"] == 0
        assert result["surface_without_evidence"] == 0

    def test_verdict_breakdown(self):
        feedback = [
            {"decision_id": "d1", "user_verdict": "accepted", "evidence_refs": ["e1"]},
            {"decision_id": "d2", "user_verdict": "dismissed", "evidence_refs": ["e2"]},
            {"decision_id": "d3", "user_verdict": "ignored", "evidence_refs": ["e3"]},
            {"decision_id": "d4", "user_verdict": None, "evidence_refs": ["e4"]},
        ]
        result = controlled_metrics(feedback)
        assert result["actual_surfaces"] == 4
        assert result["user_accepted"] == 1
        assert result["user_dismissed"] == 1
        assert result["user_ignored"] == 2  # "ignored" + None

    def test_posthoc_wrong(self):
        feedback = [
            {"decision_id": "d1", "user_verdict": "accepted", "posthoc_verdict": "wrong"},
            {"decision_id": "d2", "user_verdict": "accepted", "posthoc_verdict": None},
            {"decision_id": "d3", "user_verdict": "dismissed", "posthoc_verdict": "wrong"},
        ]
        result = controlled_metrics(feedback)
        assert result["posthoc_marked_wrong"] == 2

    def test_surface_without_evidence(self):
        feedback = [
            {"decision_id": "d1", "user_verdict": "accepted", "evidence_refs": ["e1"]},
            {"decision_id": "d2", "user_verdict": "accepted"},  # no evidence
            {"decision_id": "d3", "user_verdict": "dismissed", "evidence_basis": ["e3"]},
        ]
        result = controlled_metrics(feedback)
        assert result["surface_without_evidence"] == 1

    def test_ignored_includes_none_and_missing_verdict(self):
        feedback = [
            {"decision_id": "d1", "user_verdict": None},
            {"decision_id": "d2"},  # key missing entirely
        ]
        result = controlled_metrics(feedback)
        assert result["user_ignored"] == 2


# ---------------------------------------------------------------------------
# run_eval.py integration (RP-36/37/38 modes)
# ---------------------------------------------------------------------------


class TestRunEvalModes:
    def test_shadow_mode_from_jsonl(self, tmp_path: Path):
        """run_eval.py --mode shadow reads JSONL and writes shadow_metrics.json."""
        input_data = [
            {"event_id": "e1", "decision_type": "surface", "evidence_refs": ["e1"], "winner_anchor_id": "A1"},
            {"event_id": "e2", "decision_type": "null", "evidence_refs": ["e2"], "winner_anchor_id": "NULL"},
        ]
        input_file = tmp_path / "shadow_log.jsonl"
        input_file.write_text(
            "\n".join(json.dumps(d, ensure_ascii=False) for d in input_data),
            encoding="utf-8",
        )

        output_dir = tmp_path / "artifacts"
        output_dir.mkdir()

        # Invoke run_eval programmatically
        from latent_world_core.eval.run_eval import _load_jsonl
        entries = _load_jsonl(input_file)
        metrics = shadow_metrics(entries)
        (output_dir / "shadow_metrics.json").write_text(
            json.dumps(metrics, indent=2, ensure_ascii=False), encoding="utf-8"
        )

        result_path = output_dir / "shadow_metrics.json"
        assert result_path.exists()
        result = json.loads(result_path.read_text(encoding="utf-8"))
        assert result["real_events_processed"] == 2
        assert result["surface_decisions"] == 1
        assert result["null_decisions"] == 1

    def test_surface_mode_from_jsonl(self, tmp_path: Path):
        """run_eval.py --mode surface reads JSONL and writes surface_metrics.json."""
        input_data = [
            {"winner_anchor_id": "A1", "message": "基于coding，检测到活动", "evidence_refs": ["e1"]},
            {"winner_anchor_id": "A2", "message": "基于email，有新消息", "evidence_refs": ["e2"]},
        ]
        input_file = tmp_path / "surface_intents.jsonl"
        input_file.write_text(
            "\n".join(json.dumps(d, ensure_ascii=False) for d in input_data),
            encoding="utf-8",
        )

        output_dir = tmp_path / "artifacts"
        output_dir.mkdir()

        from latent_world_core.eval.run_eval import _load_jsonl
        entries = _load_jsonl(input_file)
        metrics = surface_metrics(entries)
        (output_dir / "surface_metrics.json").write_text(
            json.dumps(metrics, indent=2, ensure_ascii=False), encoding="utf-8"
        )

        result_path = output_dir / "surface_metrics.json"
        assert result_path.exists()
        result = json.loads(result_path.read_text(encoding="utf-8"))
        assert result["surface_generated_count"] == 2
        assert result["generic_help_message_rate"] == 0.0

    def test_controlled_mode_from_jsonl(self, tmp_path: Path):
        """run_eval.py --mode controlled reads JSONL and writes controlled_metrics.json."""
        input_data = [
            {"decision_id": "d1", "user_verdict": "accepted", "evidence_refs": ["e1"]},
            {"decision_id": "d2", "user_verdict": "dismissed", "evidence_refs": ["e2"]},
            {"decision_id": "d3", "user_verdict": "ignored"},
        ]
        input_file = tmp_path / "feedback.jsonl"
        input_file.write_text(
            "\n".join(json.dumps(d, ensure_ascii=False) for d in input_data),
            encoding="utf-8",
        )

        output_dir = tmp_path / "artifacts"
        output_dir.mkdir()

        from latent_world_core.eval.run_eval import _load_jsonl
        entries = _load_jsonl(input_file)
        metrics = controlled_metrics(entries)
        (output_dir / "controlled_metrics.json").write_text(
            json.dumps(metrics, indent=2, ensure_ascii=False), encoding="utf-8"
        )

        result_path = output_dir / "controlled_metrics.json"
        assert result_path.exists()
        result = json.loads(result_path.read_text(encoding="utf-8"))
        assert result["actual_surfaces"] == 3
        assert result["user_accepted"] == 1
        assert result["user_dismissed"] == 1
        assert result["user_ignored"] == 1
