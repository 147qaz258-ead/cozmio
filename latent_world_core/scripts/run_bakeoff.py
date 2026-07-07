"""RP-30: Retrieval Bakeoff — model capability comparison experiment.

Runs 6 retrieval/ranking configurations against the same Wake Arena samples
and produces a quantitative comparison report.

Configurations:
  bm25_only      — BM25Retriever + WakeRanker
  dense_only     — DenseRetriever + WakeRanker
  fusion         — HybridRetriever (BM25+Dense, RRF) + WakeRanker
  cross_encoder  — HybridRetriever + CrossEncoderRanker
  ltr            — HybridRetriever + LTRRanker
  full_pipeline  — HybridRetriever + LTRRanker (same as ltr for now)

Usage:
  python scripts/run_bakeoff.py --samples data/wake_arena_samples.jsonl --output artifacts/
"""
from __future__ import annotations

import argparse
import json
import statistics
import sys
import time
from dataclasses import replace
from pathlib import Path
from types import SimpleNamespace
from typing import Any

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from latent_world_core.anchor import Anchor, AnchorLifecycle, AnchorSourceKind, NULL_ANCHOR
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.arena import (
    ArenaResult,
    ArenaSample,
    EmptyEvidenceStore,
    EmptyMemoryStore,
    _event_from_sample,
    _registry_from_sample,
    load_arena,
)
from latent_world_core.eval.error_analysis import (
    LAYER_NAMES,
    classify_error,
    error_layer_distribution,
)
from latent_world_core.eval.metrics import full_metrics
from latent_world_core.evidence_ext import WakeEvidence
from latent_world_core.ranker import WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.ranker_ltr import LTRRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.retrieval_bm25 import BM25Retriever
from latent_world_core.retrieval_dense import DenseRetriever
from latent_world_core.wake_core import WakeCore


# ---------------------------------------------------------------------------
# Single-retriever adapter
# ---------------------------------------------------------------------------
# BM25Retriever and DenseRetriever have index(anchors) + retrieve(event, top_k)
# returning list[RetrievalResult].  WakeCore.run_with_evidence() expects
# HybridRetriever with index(anchors) + retrieve(event) returning list[Anchor].
# This adapter wraps a single retriever to match the HybridRetriever interface.


class SingleRetrieverAdapter:
    """Adapts a BM25Retriever or DenseRetriever to the HybridRetriever interface.

    Implements index(anchors) and retrieve(event) so that WakeCore.run_with_evidence()
    can use it as a drop-in replacement for HybridRetriever.

    Also supports the AnchorRetriever-style retrieve(event, context) call signature
    (context is ignored) for compatibility with WakeCore.run() default path.
    """

    def __init__(self, retriever: BM25Retriever | DenseRetriever, top_k: int = 20) -> None:
        self._retriever = retriever
        self._top_k = top_k
        self._anchor_registry: dict[str, Anchor] = {}

    def bind_registry(self, anchor_registry: AnchorRegistry) -> None:
        """Index anchors from the registry so retrieval works in the default path."""
        all_anchors = anchor_registry.all()
        for a in all_anchors:
            if a.id != "NULL":
                self._anchor_registry[a.id] = a
        self._retriever.index(all_anchors)

    def index(self, anchors: list[Anchor]) -> None:
        for a in anchors:
            if a.id != "NULL":
                self._anchor_registry[a.id] = a
        self._retriever.index(anchors)

    def retrieve(self, event: WakeEvidence, context: Any = None, top_k: int = 10) -> list[Anchor]:
        """Retrieve anchors relevant to event.

        Accepts both HybridRetriever-style retrieve(event) and
        AnchorRetriever-style retrieve(event, context) calls.
        The context argument is ignored.
        """
        results = self._retriever.retrieve(event, top_k=self._top_k)
        anchors: list[Anchor] = []
        for result in results[:top_k]:
            anchor = self._anchor_registry.get(result.anchor_id)
            if anchor is not None:
                anchors.append(anchor)
        return anchors


# ---------------------------------------------------------------------------
# Configuration definitions
# ---------------------------------------------------------------------------

CONFIGS: list[dict[str, str]] = [
    {"name": "bm25_only", "retriever": "bm25", "ranker": "wake", "description": "BM25 baseline"},
    {"name": "dense_only", "retriever": "dense", "ranker": "wake", "description": "Dense semantic baseline"},
    {"name": "fusion", "retriever": "hybrid", "ranker": "wake", "description": "BM25+Dense RRF fusion, no rerank"},
    {"name": "cross_encoder", "retriever": "hybrid", "ranker": "cross_encoder", "description": "Fusion + cross-encoder rerank"},
    {"name": "ltr", "retriever": "hybrid", "ranker": "ltr", "description": "Fusion + LTR ranker"},
    {"name": "full_pipeline", "retriever": "hybrid", "ranker": "ltr", "description": "Fusion + LTR (same as ltr for now)"},
]


def build_wake_core(config: dict[str, str]) -> WakeCore:
    """Construct a WakeCore for the given configuration."""
    retriever = _build_retriever(config["retriever"])
    ranker = _build_ranker(config["ranker"])
    return WakeCore(retriever=retriever, ranker=ranker)


def _build_retriever(kind: str) -> AnchorRetriever | HybridRetriever | SingleRetrieverAdapter:
    if kind == "bm25":
        return SingleRetrieverAdapter(BM25Retriever())
    if kind == "dense":
        from latent_world_core.models.embedding import EmbeddingModel
        return SingleRetrieverAdapter(DenseRetriever(EmbeddingModel()))
    if kind == "hybrid":
        return HybridRetriever()
    raise ValueError(f"Unknown retriever kind: {kind}")


def _build_ranker(kind: str) -> WakeRanker | CrossEncoderRanker | LTRRanker:
    if kind == "wake":
        return WakeRanker()
    if kind == "cross_encoder":
        return CrossEncoderRanker()
    if kind == "ltr":
        # Construct LTRRanker with a CrossEncoderRanker so it can at least
        # fall back to cross-encoder scoring instead of keyword overlap.
        # Note: without a trained model, LTRRanker still falls back, but
        # now it falls back to cross-encoder instead of keyword overlap.
        ce_ranker = CrossEncoderRanker()
        return LTRRanker(cross_encoder_ranker=ce_ranker)
    raise ValueError(f"Unknown ranker kind: {kind}")


# ---------------------------------------------------------------------------
# Timed arena runner
# ---------------------------------------------------------------------------


def run_arena_timed(
    wake_core: WakeCore,
    samples: list[ArenaSample],
) -> tuple[list[ArenaResult], list[float]]:
    """Run arena with per-sample wall-clock timing.

    Returns (results, latencies_ms) where latencies_ms[i] is the wall-clock
    time in milliseconds for sample i.
    """
    results: list[ArenaResult] = []
    latencies: list[float] = []

    for sample in samples:
        registry = _registry_from_sample(sample)
        event = _event_from_sample(sample)

        t0 = time.perf_counter()
        decision = wake_core.run(
            event,
            EmptyEvidenceStore(),
            registry,
            SimpleNamespace(current_activity=None, current_goal=None),
            EmptyMemoryStore(),
        )
        elapsed_ms = (time.perf_counter() - t0) * 1000.0

        result = ArenaResult(
            sample_id=sample.sample_id,
            gold_winner=sample.gold_winner,
            winner_anchor_id=decision.winner_anchor_id,
            decision_type=decision.decision_type,
            ranked_anchor_ids=list(decision.ranked_anchor_ids),
            reason_text=decision.reason_text,
        )
        # Attach latency as a dynamic attribute for full_metrics compatibility.
        # ArenaResult is a frozen dataclass, so we use object.__setattr__.
        object.__setattr__(result, "latency_ms", elapsed_ms)

        results.append(result)
        latencies.append(elapsed_ms)

    return results, latencies


# ---------------------------------------------------------------------------
# Bakeoff execution
# ---------------------------------------------------------------------------


def run_bakeoff(
    samples: list[ArenaSample],
    output_dir: Path,
) -> dict[str, dict[str, Any]]:
    """Run all configurations and collect metrics."""
    all_metrics: dict[str, dict[str, Any]] = {}

    for config in CONFIGS:
        name = config["name"]
        print(f"\n{'='*60}")
        print(f"Running config: {name} ({config['description']})")
        print(f"{'='*60}")

        wake_core = build_wake_core(config)
        ranker_runtime = _ranker_runtime_metadata(wake_core.ranker)
        results, latencies = run_arena_timed(wake_core, samples)

        # Compute standard metrics
        metrics = full_metrics(results, samples)
        # Add error layer distribution
        error_dist = error_layer_distribution(results)
        metrics["error_layers"] = error_dist
        # Add latency statistics
        metrics["avg_latency_ms"] = statistics.mean(latencies) if latencies else 0.0
        metrics["p95_latency_ms"] = _percentile(latencies, 95) if latencies else 0.0
        metrics["min_latency_ms"] = min(latencies) if latencies else 0.0
        metrics["max_latency_ms"] = max(latencies) if latencies else 0.0
        # Add config metadata
        metrics["config"] = config
        metrics["ranker_runtime"] = ranker_runtime
        # Add total sample count
        metrics["total_samples"] = len(samples)
        metrics["correct_count"] = sum(1 for r in results if r.correct)

        all_metrics[name] = metrics

        correct = metrics["correct_count"]
        total = metrics["total_samples"]
        print(f"  Correct: {correct}/{total} ({correct/total*100:.1f}%)")
        print(f"  Recall@5: {metrics['anchor_recall_at_5']:.3f}")
        print(f"  Top-1: {metrics['top1_anchor_accuracy']:.3f}")
        print(f"  Null Acc: {metrics['null_anchor_accuracy']:.3f}")
        print(f"  False Wake: {metrics['false_wake_rate']:.3f}")
        print(f"  Avg latency: {metrics['avg_latency_ms']:.1f}ms")
        print(f"  Error layers: {error_dist}")

    return all_metrics


# ---------------------------------------------------------------------------
# Report generation
# ---------------------------------------------------------------------------


def generate_report(all_metrics: dict[str, dict[str, Any]]) -> str:
    """Generate a human-readable markdown comparison report."""
    lines: list[str] = []
    lines.append("# RP-30: Retrieval Bakeoff Report")
    lines.append("")
    lines.append("Model capability comparison across 6 retrieval/ranking configurations.")
    lines.append("")

    # Summary table
    lines.append("## Summary Table")
    lines.append("")
    lines.append(
        "| Configuration | Recall@5 | Top-1 | Null Acc | False Wake | "
        "Missed Wake | P95(ms) | Main Failure Layer |"
    )
    lines.append(
        "|------|-------:|------:|--------:|---------:|---------:|------:|---------|"
    )

    for config in CONFIGS:
        name = config["name"]
        m = all_metrics[name]
        main_layer = _main_failure_layer(m.get("error_layers", {}))
        lines.append(
            f"| {name} "
            f"| {m['anchor_recall_at_5']:.3f} "
            f"| {m['top1_anchor_accuracy']:.3f} "
            f"| {m['null_anchor_accuracy']:.3f} "
            f"| {m['false_wake_rate']:.3f} "
            f"| {m['missed_wake_rate']:.3f} "
            f"| {m['p95_latency_ms']:.0f} "
            f"| {main_layer} |"
        )

    lines.append("")

    # Question 1: What is the main failure type?
    lines.append("## 1. What is the main failure type?")
    lines.append("")
    for config in CONFIGS:
        name = config["name"]
        m = all_metrics[name]
        error_layers = m.get("error_layers", {})
        total_errors = sum(error_layers.values())
        main_layer = _main_failure_layer(error_layers)
        main_count = error_layers.get(main_layer, 0)
        lines.append(f"**{name}**: {main_layer} ({main_count}/{total_errors} errors)")
    lines.append("")

    # Error layer distribution table
    lines.append("### Error Layer Distribution")
    lines.append("")
    header = "| Layer | " + " | ".join(c["name"] for c in CONFIGS) + " |"
    sep = "|-------|" + "|".join("---:" for _ in CONFIGS) + " |"
    lines.append(header)
    lines.append(sep)
    for layer in LAYER_NAMES:
        row = f"| {layer} |"
        for config in CONFIGS:
            count = all_metrics[config["name"]].get("error_layers", {}).get(layer, 0)
            row += f" {count} |"
        lines.append(row)
    lines.append("")

    # Question 2: Is it retrieval failure or ranking failure?
    lines.append("## 2. Is it retrieval failure or ranking failure?")
    lines.append("")
    lines.append("| Configuration | Retrieval Errors | Ranker Errors | Ratio (Ret:Rank) |")
    lines.append("|------|-------:|------:|---------:|")
    for config in CONFIGS:
        name = config["name"]
        error_layers = all_metrics[name].get("error_layers", {})
        ret_errors = error_layers.get("retrieval", 0)
        rank_errors = error_layers.get("ranker", 0)
        ratio = f"{ret_errors}:{rank_errors}"
        lines.append(f"| {name} | {ret_errors} | {rank_errors} | {ratio} |")
    lines.append("")

    # Question 3: Is it Null Anchor failure or non-null Anchor failure?
    lines.append("## 3. Is it Null Anchor failure or non-null Anchor failure?")
    lines.append("")
    lines.append("| Configuration | Null Accuracy | Top-1 Accuracy | False Wake Rate | Missed Wake Rate |")
    lines.append("|------|--------:|------:|---------:|---------:|")
    for config in CONFIGS:
        name = config["name"]
        m = all_metrics[name]
        lines.append(
            f"| {name} "
            f"| {m['null_anchor_accuracy']:.3f} "
            f"| {m['top1_anchor_accuracy']:.3f} "
            f"| {m['false_wake_rate']:.3f} "
            f"| {m['missed_wake_rate']:.3f} |"
        )
    lines.append("")

    # Question 4: Does Cross-Encoder / LTR actually improve metrics?
    lines.append("## 4. Does Cross-Encoder / LTR actually improve metrics?")
    lines.append("")
    fusion_m = all_metrics.get("fusion", {})
    ce_m = all_metrics.get("cross_encoder", {})
    ltr_m = all_metrics.get("ltr", {})

    lines.append("### Fusion vs Cross-Encoder vs LTR")
    lines.append("")

    runtime_notes = _runtime_notes(all_metrics)
    if runtime_notes:
        lines.append("### Runtime Ranker Annotations")
        lines.append("")
        for note in runtime_notes:
            lines.append(f"- {note}")
        lines.append("")

    lines.append("### Fusion vs Cross-Encoder vs LTR")
    lines.append("")
    lines.append("| Metric | Fusion | Cross-Encoder | LTR | CE Delta | LTR Delta |")
    lines.append("|--------|-------:|-------------:|----:|--------:|--------:|")
    for metric_key, label in [
        ("anchor_recall_at_5", "Recall@5"),
        ("top1_anchor_accuracy", "Top-1 Acc"),
        ("null_anchor_accuracy", "Null Acc"),
        ("false_wake_rate", "False Wake"),
        ("missed_wake_rate", "Missed Wake"),
    ]:
        f_val = fusion_m.get(metric_key, 0.0)
        ce_val = ce_m.get(metric_key, 0.0)
        ltr_val = ltr_m.get(metric_key, 0.0)
        ce_delta = ce_val - f_val
        ltr_delta = ltr_val - f_val
        lines.append(
            f"| {label} | {f_val:.3f} | {ce_val:.3f} | {ltr_val:.3f} "
            f"| {ce_delta:+.3f} | {ltr_delta:+.3f} |"
        )
    lines.append("")

    # Question 5: Is the improvement worth the distribution cost?
    lines.append("## 5. Is the improvement worth the distribution cost?")
    lines.append("")
    lines.append("| Configuration | Avg Latency (ms) | P95 Latency (ms) | Model Dependencies |")
    lines.append("|------|--------:|--------:|---------|")
    for config in CONFIGS:
        name = config["name"]
        m = all_metrics[name]
        deps = _config_dependencies(config)
        lines.append(
            f"| {name} | {m['avg_latency_ms']:.1f} | {m['p95_latency_ms']:.0f} | {deps} |"
        )
    lines.append("")
    lines.append(
        "Note: Cross-Encoder and LTR add model loading and inference cost. "
        "If they fall back to heuristic/keyword overlap (no model loaded), "
        "latency is similar to the keyword baseline but no quality gain is achieved."
    )
    lines.append("")

    # Per-config detail
    lines.append("## Per-Configuration Detail")
    lines.append("")
    for config in CONFIGS:
        name = config["name"]
        m = all_metrics[name]
        lines.append(f"### {name}")
        lines.append(f"Description: {config['description']}")
        lines.append(f"Retriever: {config['retriever']} | Ranker: {config['ranker']}")
        lines.append(f"Correct: {m['correct_count']}/{m['total_samples']}")
        lines.append(f"Recall@1: {m['anchor_recall_at_1']:.3f}")
        lines.append(f"Recall@5: {m['anchor_recall_at_5']:.3f}")
        lines.append(f"Recall@10: {m['anchor_recall_at_10']:.3f}")
        lines.append(f"Top-1 Accuracy: {m['top1_anchor_accuracy']:.3f}")
        lines.append(f"Null Anchor Accuracy: {m['null_anchor_accuracy']:.3f}")
        lines.append(f"False Wake Rate: {m['false_wake_rate']:.3f}")
        lines.append(f"Missed Wake Rate: {m['missed_wake_rate']:.3f}")
        lines.append(f"Avg Latency: {m['avg_latency_ms']:.1f}ms")
        lines.append(f"P95 Latency: {m['p95_latency_ms']:.0f}ms")
        lines.append(f"Min Latency: {m['min_latency_ms']:.1f}ms")
        lines.append(f"Max Latency: {m['max_latency_ms']:.1f}ms")
        lines.append(f"Null Always Included: {m['null_anchor_always_included']}")
        lines.append(f"Error Layers: {m.get('error_layers', {})}")
        lines.append("")

    return "\n".join(lines)


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


def _main_failure_layer(error_layers: dict[str, int]) -> str:
    """Return the error layer with the most errors, or 'none' if no errors."""
    if not error_layers or max(error_layers.values()) == 0:
        return "none"
    return max(error_layers, key=error_layers.get)


def _config_dependencies(config: dict[str, str]) -> str:
    """Return a human-readable description of model dependencies."""
    retriever = config["retriever"]
    ranker = config["ranker"]
    deps: list[str] = []
    if retriever == "bm25":
        deps.append("bm25s")
    elif retriever == "dense":
        deps.append("faiss + EmbeddingModel (bge-small-zh-v1.5 or hash fallback)")
    elif retriever == "hybrid":
        deps.append("bm25s + faiss + EmbeddingModel")
    if ranker == "cross_encoder":
        deps.append("CrossEncoder (bge-reranker-base or heuristic fallback)")
    elif ranker == "ltr":
        deps.append("XGBoost (or keyword fallback) + CrossEncoder (optional)")
    return "; ".join(deps)


def _ranker_runtime_metadata(ranker: object) -> dict[str, object]:
    """Describe the actual ranker runtime used by a bakeoff config."""
    from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
    from latent_world_core.ranker_ltr import LTRRanker

    metadata: dict[str, object] = {"ranker_class": type(ranker).__name__}
    if isinstance(ranker, CrossEncoderRanker):
        metadata.update(_cross_encoder_metadata(ranker))
        return metadata
    if isinstance(ranker, LTRRanker):
        ltr_model = getattr(ranker, "_ltr_model", None)
        cross_encoder = getattr(ranker, "_cross_encoder", None)
        is_trained = bool(getattr(ltr_model, "is_trained", False))
        metadata["ltr_is_trained"] = is_trained
        metadata["fallback_strategy"] = (
            "ltr_model" if is_trained else "cross_encoder" if cross_encoder is not None else "keyword"
        )
        if cross_encoder is not None:
            metadata.update({
                f"cross_encoder_{key}": value
                for key, value in _cross_encoder_metadata(cross_encoder).items()
            })
        return metadata
    return metadata


def _cross_encoder_metadata(ranker: object) -> dict[str, object]:
    model = getattr(ranker, "_model", None)
    return {
        "cross_encoder_model_name": str(getattr(model, "model_name", "")),
        "cross_encoder_is_fallback": bool(getattr(model, "is_fallback", True)),
        "null_threshold": float(getattr(ranker, "_null_threshold", 0.0)),
    }


def _runtime_notes(all_metrics: dict[str, dict[str, Any]]) -> list[str]:
    notes: list[str] = []
    ce_runtime = all_metrics.get("cross_encoder", {}).get("ranker_runtime", {})
    if ce_runtime:
        mode = "heuristic fallback" if ce_runtime.get("cross_encoder_is_fallback") else "real model"
        notes.append(
            "**cross_encoder config**: CrossEncoderModel ran in "
            f"{mode} mode "
            f"(model={ce_runtime.get('cross_encoder_model_name', '')}, "
            f"null_threshold={ce_runtime.get('null_threshold', '')})."
        )

    for name in ("ltr", "full_pipeline"):
        runtime = all_metrics.get(name, {}).get("ranker_runtime", {})
        if not runtime:
            continue
        strategy = runtime.get("fallback_strategy", "")
        trained = runtime.get("ltr_is_trained", False)
        ce_fallback = runtime.get("cross_encoder_cross_encoder_is_fallback", None)
        ce_mode = ""
        if ce_fallback is not None:
            ce_mode = "heuristic fallback" if ce_fallback else "real model"
        notes.append(
            f"**{name} config**: LTR trained model loaded={trained}; "
            f"strategy={strategy}"
            + (f"; cross_encoder_mode={ce_mode}." if ce_mode else ".")
        )
    return notes


def _percentile(values: list[float], pct: int) -> float:
    """Compute the pct-th percentile using linear interpolation."""
    if not values:
        return 0.0
    sorted_vals = sorted(values)
    k = (pct / 100) * (len(sorted_vals) - 1)
    lower = int(k)
    upper = lower + 1
    if upper >= len(sorted_vals):
        return sorted_vals[-1]
    frac = k - lower
    return sorted_vals[lower] + frac * (sorted_vals[upper] - sorted_vals[lower])


# ---------------------------------------------------------------------------
# Main
# ---------------------------------------------------------------------------


def main() -> int:
    parser = argparse.ArgumentParser(description="RP-30: Retrieval Bakeoff")
    parser.add_argument(
        "--samples",
        default="data/wake_arena_samples.jsonl",
        help="Path to wake arena samples JSONL file",
    )
    parser.add_argument(
        "--output",
        default="artifacts",
        help="Output directory for bakeoff artifacts",
    )
    args = parser.parse_args()

    samples_path = Path(args.samples)
    output_dir = Path(args.output)

    if not samples_path.exists():
        print(f"ERROR: samples file not found: {samples_path}", file=sys.stderr)
        return 1

    output_dir.mkdir(parents=True, exist_ok=True)

    print(f"Loading samples from {samples_path}")
    samples = load_arena(samples_path)
    print(f"Loaded {len(samples)} samples")

    # Run bakeoff
    all_metrics = run_bakeoff(samples, output_dir)

    # Write metrics JSON
    metrics_path = output_dir / "retrieval_bakeoff_metrics.json"
    # Convert any non-serializable types for JSON
    serializable_metrics = _make_serializable(all_metrics)
    with metrics_path.open("w", encoding="utf-8") as f:
        json.dump(serializable_metrics, f, ensure_ascii=False, indent=2)
    print(f"\nMetrics written to {metrics_path}")

    # Generate and write report
    report = generate_report(all_metrics)
    report_path = output_dir / "retrieval_bakeoff_report.md"
    with report_path.open("w", encoding="utf-8") as f:
        f.write(report)
    print(f"Report written to {report_path}")

    return 0


def _make_serializable(obj: Any) -> Any:
    """Recursively convert an object to a JSON-serializable form."""
    if isinstance(obj, dict):
        return {str(k): _make_serializable(v) for k, v in obj.items()}
    if isinstance(obj, (list, tuple)):
        return [_make_serializable(item) for item in obj]
    if isinstance(obj, (int, float, str, bool)) or obj is None:
        return obj
    return str(obj)


if __name__ == "__main__":
    raise SystemExit(main())
