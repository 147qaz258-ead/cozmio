from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from eval.error_analysis import error_summary, explain_error
from eval.metrics import all_metrics
from wake_core.arena import load_arena, run_arena
from wake_core.ranker import WakeRanker
from wake_core.retrieval import AnchorRetriever
from wake_core.wake_core import WakeCore


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", required=True)
    parser.add_argument("--output", required=True)
    args = parser.parse_args()

    output_dir = Path(args.output)
    output_dir.mkdir(parents=True, exist_ok=True)
    samples = load_arena(args.samples)
    wake_core = WakeCore(AnchorRetriever(), WakeRanker())
    results = run_arena(wake_core, samples)
    metrics = all_metrics(results)
    metrics["error_layers"] = error_summary(results)

    metrics_path = output_dir / "metrics.json"
    metrics_path.write_text(json.dumps(metrics, ensure_ascii=False, indent=2), encoding="utf-8")
    review_path = output_dir / "review_pack.md"
    review_path.write_text(build_review_pack(results), encoding="utf-8")
    print(json.dumps(metrics, ensure_ascii=False, indent=2))
    return 0


def build_review_pack(results: list[object]) -> str:
    lines = ["# Wake Arena Review Pack", ""]
    for result in results:
        decision = result.decision
        lines.extend(
            [
                f"## {result.sample_id}",
                f"- gold_winner: `{result.gold_winner}`",
                f"- predicted_winner: `{decision.winner_anchor_id}`",
                f"- decision_type: `{decision.decision_type}`",
                f"- ranked_anchor_ids: `{', '.join(decision.ranked_anchor_ids)}`",
                f"- reason_text: {decision.reason_text}",
                f"- error_layer: `{explain_error(result)}`",
                "",
            ]
        )
    return "\n".join(lines)


if __name__ == "__main__":
    raise SystemExit(main())
