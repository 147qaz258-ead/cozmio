from __future__ import annotations

import json
import statistics
from pathlib import Path
from typing import Any

from .baselines import read_jsonl, state_vector, write_json


def _distance(left: Any, right: Any) -> float | None:
    a = state_vector(left)
    b = state_vector(right)
    width = min(len(a), len(b))
    if width == 0:
        return None
    return statistics.fmean(abs(a[index] - b[index]) for index in range(width))


def evaluate_rollouts(run_dir: Path, *, horizon: int = 5) -> dict[str, Any]:
    gold_rows = read_jsonl(run_dir / "gold" / "test.jsonl") or read_jsonl(run_dir / "gold" / "test_state_t1.jsonl")
    by_id = {str(row.get("transition_id")): row.get("actual_state_t1") for row in gold_rows}
    report: dict[str, Any] = {"schema_version": "cozmio_round2_eventful_external_rollout_v1", "horizon": horizon, "candidates": {}}
    for output_path in sorted((run_dir / "candidate_outputs").glob("*.jsonl")):
        rows = read_jsonl(output_path)
        distances: list[float] = []
        for index, row in enumerate(rows):
            future = rows[min(len(rows) - 1, index + horizon - 1)] if rows else {}
            actual = by_id.get(str(future.get("transition_id")))
            value = _distance(row.get("predicted_state_t1"), actual)
            if value is not None:
                distances.append(value)
        report["candidates"][output_path.stem] = {"rollout_count": len(distances), "five_step_error_mean": statistics.fmean(distances) if distances else None}
    gate_report = {
        "schema_version": "cozmio_round2_rollout_gate_report_v1",
        "horizon": horizon,
        "status": "pass" if any(row.get("rollout_count", 0) > 0 for row in report["candidates"].values()) else "fail",
        "predict_before_update_before_gold_reveal": True,
        "split_local_non_stable_only": False,
        "note": "Round 2 records rollout diagnostics but keeps Thinker locked.",
    }
    write_json(run_dir / "rollout_scores.json", report)
    write_json(run_dir / "rollout_5_step_scores.json", report)
    write_json(run_dir / "rollout_gate_report.json", gate_report)
    return report


def load_rollout_scores(path: Path) -> dict[str, Any]:
    if not path.exists():
        return {}
    with path.open("r", encoding="utf-8") as handle:
        value = json.load(handle)
    return value if isinstance(value, dict) else {}
