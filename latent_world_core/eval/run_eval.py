from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core.arena import load_arena, run_arena  # noqa: E402
from latent_world_core.eval.error_analysis import attribution_report, error_rows  # noqa: E402
from latent_world_core.eval.metrics import (  # noqa: E402
    anchor_metrics,
    anchors_without_evidence_refs,
    controlled_metrics,
    full_metrics,
    semantic_candidate_metrics,
    shadow_metrics,
    surface_metrics,
)
from latent_world_core.wake_observer import wake_observer_metrics  # noqa: E402
from latent_world_core.wake_core import WakeCore  # noqa: E402
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever  # noqa: E402
from latent_world_core.ranker import WakeRanker  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", default="data/wake_arena_samples.jsonl")
    parser.add_argument("--output", default="artifacts/")
    parser.add_argument(
        "--mode",
        choices=[
            "full",
            "candidate",
            "anchor",
            "shadow",
            "surface",
            "controlled",
            "hybrid_ltr",
            "wake_observer",
        ],
        default="full",
    )
    parser.add_argument("--input", default=None, help="Input JSONL file for shadow/surface/controlled modes")
    args = parser.parse_args()

    output_dir = Path(args.output)
    output_dir.mkdir(parents=True, exist_ok=True)

    # --- Arena modes (existing) ---

    if args.mode == "candidate":
        samples = load_arena(args.samples)
        metrics = semantic_candidate_metrics(samples)
        (output_dir / "candidate_metrics.json").write_text(
            json.dumps(metrics, indent=2, ensure_ascii=False),
            encoding="utf-8",
        )
        print(json.dumps(metrics, ensure_ascii=False))
        return 0

    if args.mode == "anchor":
        samples = load_arena(args.samples)
        metrics = anchor_metrics(samples)
        (output_dir / "anchor_metrics.json").write_text(
            json.dumps(metrics, indent=2, ensure_ascii=False),
            encoding="utf-8",
        )
        print(json.dumps(metrics, ensure_ascii=False))
        return 0

    if args.mode == "full":
        samples = load_arena(args.samples)
        results = run_arena(WakeCore(), samples)
        metrics = full_metrics(results, samples=samples)
        (output_dir / "metrics.json").write_text(
            json.dumps(metrics, indent=2, ensure_ascii=False),
            encoding="utf-8",
        )
        _write_review_pack(output_dir / "review_pack.md", results)
        print(json.dumps(metrics, ensure_ascii=False))
        return 0

    if args.mode == "hybrid_ltr":
        return _run_hybrid_ltr(args.samples, output_dir)

    # --- New eval modes (RP-36, RP-37, RP-38) ---

    input_path = args.input
    if input_path is None:
        print(f"Error: --mode {args.mode} requires --input <path>", file=sys.stderr)
        return 1

    input_file = Path(input_path)
    if not input_file.exists():
        print(f"Error: input file not found: {input_file}", file=sys.stderr)
        return 1

    entries = _load_jsonl(input_file)

    if args.mode == "shadow":
        metrics = shadow_metrics(entries)
        out_name = "shadow_metrics.json"
    elif args.mode == "surface":
        metrics = surface_metrics(entries)
        out_name = "surface_metrics.json"
    elif args.mode == "controlled":
        metrics = controlled_metrics(entries)
        out_name = "controlled_metrics.json"
    elif args.mode == "wake_observer":
        metrics = wake_observer_metrics(entries)
        out_name = "wake_observer_metrics.json"
    else:
        print(f"Error: unknown mode {args.mode}", file=sys.stderr)
        return 1

    (output_dir / out_name).write_text(
        json.dumps(metrics, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )
    print(json.dumps(metrics, ensure_ascii=False))
    return 0


def _run_hybrid_ltr(samples_path: str, output_dir: Path) -> int:
    """Run evaluation with HybridRetriever + LTRRanker configuration."""
    try:
        from latent_world_core.retrieval import HybridRetriever as HRetriever  # noqa: F811
        from latent_world_core.ranker_ltr import LTRRanker
    except ImportError as exc:
        print(f"Error: hybrid/LTR modules not available: {exc}", file=sys.stderr)
        return 1

    samples = load_arena(samples_path)
    retriever = HRetriever()
    ranker = LTRRanker()
    wake_core = WakeCore(retriever=retriever, ranker=ranker)
    results = run_arena(wake_core, samples)
    metrics = full_metrics(results, samples=samples)
    metrics["mode"] = "hybrid_ltr"

    (output_dir / "metrics.json").write_text(
        json.dumps(metrics, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )
    _write_review_pack(output_dir / "review_pack.md", results)
    print(json.dumps(metrics, ensure_ascii=False))
    return 0


def _load_jsonl(path: Path) -> list[dict[str, object]]:
    """Load a JSONL file into a list of dicts."""
    entries: list[dict[str, object]] = []
    with open(path, "r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if not stripped:
                continue
            entries.append(json.loads(stripped))
    return entries


def _write_review_pack(path: Path, results: list[object]) -> None:
    lines = ["# Wake Arena Review Pack", ""]
    for result in results:
        lines.extend(
            [
                f"## {result.sample_id}",
                "",
                f"- gold_winner: `{result.gold_winner}`",
                f"- winner_anchor_id: `{result.winner_anchor_id}`",
                f"- decision_type: `{result.decision_type}`",
                f"- ranked_anchor_ids: `{', '.join(result.ranked_anchor_ids)}`",
                f"- reason_text: {result.reason_text}",
                "",
            ]
        )
    errors = error_rows(results)
    lines.extend(["## Errors", "", *(errors or ["No errors."])])

    # Append 6-layer attribution report
    lines.append("")
    lines.append(attribution_report(results))

    path.write_text("\n".join(lines), encoding="utf-8")


if __name__ == "__main__":
    raise SystemExit(main())
