#!/usr/bin/env python3
"""CLI entry point for running Shadow Mode on an evidence_events.jsonl file.

Usage:
    python -m latent_world_core.scripts.run_shadow \\
        --evidence-path ./data/evidence_events.jsonl \\
        --output-dir ./shadow_output \\
        --interval 1.0 \\
        --mode hybrid

Modes:
    baseline  — AnchorRetriever (keyword overlap) + WakeRanker
    fusion    — HybridRetriever (BM25+Dense) + WakeRanker
    hybrid    — HybridRetriever (BM25+Dense+SPLADE+ColBERT) + CrossEncoderRanker

Outputs:
    shadow_log.jsonl       — one JSON line per evidence event processed
    shadow_metrics.json    — aggregate metrics computed from the shadow log
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

# Ensure latent_world_core is importable
_REPO_ROOT = str(Path(__file__).resolve().parents[2])
sys.path.insert(0, _REPO_ROOT)

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.anchor_registry_io import load_anchor_registry
from latent_world_core.evidence_intake import EvidenceIntake
from latent_world_core.ranker import WakeRanker
from latent_world_core.ranker_cross_encoder import CrossEncoderRanker
from latent_world_core.retrieval import AnchorRetriever, HybridRetriever
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind
from latent_world_core.wake_core import WakeCore
from latent_world_core.wake_evidence import Evidence

from latent_world_core.eval.metrics import shadow_metrics
from latent_world_core.shadow_hash_dense import HashDenseRetriever
from latent_world_core.shadow_mode import ShadowModeRunner
from latent_world_core.shadow_profiles import RAW_OCR_MAINLINE, WAKE_ARENA_REPLAY, resolve_shadow_source
from latent_world_core.shadow_replay import build_replay_registry, write_replay_evidence
from latent_world_core.wake_observer import wake_observer_metrics


def _make_test_anchor(anchor_id: str, text: str) -> Anchor:
    """Create a minimal Anchor used as seed data.

    This is a helper for the demo CLI — in production, anchors come from
    the persistent AnchorRegistry.
    """
    return Anchor(
        id=anchor_id,
        kind="principle",
        text=text,
        evidence_refs=(),
        lifecycle_state=LifecycleState.ACTIVE.value,
        source_kind=SourceKind.CONVERSATION_DERIVED.value,
        created_at="2026-07-05T00:00:00+08:00",
    )


def _build_wake_core(
    mode: str,
    registry: AnchorRegistry,
    force_hash_embedding: bool = False,
    ranker_mode: str = "baseline-eval",
) -> WakeCore:
    """Build a WakeCore for the given mode.

    baseline: AnchorRetriever + WakeRanker (keyword overlap)
    fusion:   HybridRetriever + WakeRanker (Plan 2 selected fusion path)
    hybrid:   HybridRetriever + CrossEncoderRanker (experimental rerank path)
    """
    if mode in ("fusion", "hybrid"):
        if force_hash_embedding:
            from latent_world_core.models.embedding import EmbeddingModel

            hybrid_retriever = HybridRetriever(
                dense_retriever=HashDenseRetriever(EmbeddingModel(force_fallback=True))
            )
        else:
            hybrid_retriever = HybridRetriever()
        hybrid_retriever.index(registry.all())
        ranker = WakeRanker(mode=ranker_mode) if mode == "fusion" else CrossEncoderRanker()
        return WakeCore(retriever=hybrid_retriever, ranker=ranker)

    # baseline (default fallback)
    retriever = AnchorRetriever()
    ranker = WakeRanker(mode=ranker_mode)
    return WakeCore(retriever, ranker)


def main() -> None:
    parser = argparse.ArgumentParser(description="Run Shadow Mode on an evidence JSONL file")
    parser.add_argument(
        "--evidence-path",
        type=str,
        default="./data/evidence_events.jsonl",
        help="Path to the evidence_events.jsonl file to watch",
    )
    parser.add_argument(
        "--output-dir",
        type=str,
        default="./shadow_output",
        help="Directory for shadow log output",
    )
    parser.add_argument(
        "--interval",
        type=float,
        default=1.0,
        help="Polling interval in seconds (default: 1.0)",
    )
    parser.add_argument(
        "--mode",
        type=str,
        choices=["baseline", "fusion", "hybrid"],
        default="hybrid",
        help="Retrieval mode: baseline, fusion, or hybrid (default: hybrid)",
    )
    parser.add_argument(
        "--profile",
        type=str,
        choices=["mainline"],
        default=None,
        help="Run a named product profile. mainline uses fusion + WakeRanker and wake_mainline artifacts.",
    )
    parser.add_argument(
        "--data-mode",
        type=str,
        choices=[RAW_OCR_MAINLINE, WAKE_ARENA_REPLAY],
        default=RAW_OCR_MAINLINE,
        help="Source policy for mainline profile: raw OCR or explicit Wake Arena replay.",
    )
    parser.add_argument(
        "--samples",
        type=str,
        default=None,
        help="Optional Wake Arena samples JSONL. Only valid in wake-arena-replay mode.",
    )
    parser.add_argument(
        "--anchor-registry-path",
        type=str,
        default=None,
        help="Optional real Anchor Registry JSON/JSONL for raw OCR mainline.",
    )
    parser.add_argument(
        "--once",
        action="store_true",
        help="Process existing evidence once and exit instead of polling continuously",
    )
    parser.add_argument(
        "--force-hash-embedding",
        action="store_true",
        help="Use deterministic hash embeddings for fixed replay speed instead of loading local models",
    )
    args = parser.parse_args()

    try:
        if args.profile == "mainline":
            if args.output_dir == "./shadow_output":
                args.output_dir = "artifacts/wake_mainline"
            if args.mode == "hybrid":
                args.mode = "fusion"
            if not args.force_hash_embedding:
                args.force_hash_embedding = True

        source_config = resolve_shadow_source(
            profile=args.profile,
            data_mode=args.data_mode,
            evidence_path=Path(args.evidence_path),
            output_dir=Path(args.output_dir),
            samples_path=Path(args.samples) if args.samples else None,
            anchor_registry_path=Path(args.anchor_registry_path) if args.anchor_registry_path else None,
        )
    except (FileNotFoundError, ValueError) as exc:
        parser.error(str(exc))

    if source_config.source_kind == "wake_arena_replay" and source_config.samples_path is not None:
        if not source_config.evidence_path.exists() or source_config.evidence_path.stat().st_size == 0:
            args.evidence_path = str(write_replay_evidence(source_config.samples_path, Path(args.output_dir)))
            source_config = resolve_shadow_source(
                profile=args.profile,
                data_mode=args.data_mode,
                evidence_path=Path(args.evidence_path),
                output_dir=Path(args.output_dir),
                samples_path=source_config.samples_path,
                anchor_registry_path=None,
            )

    # Raw OCR mainline uses a real registry or an empty one. Wake Arena samples
    # are only loaded in explicit replay mode.
    if source_config.replay_samples_allowed and source_config.samples_path is not None:
        registry = build_replay_registry(source_config.samples_path, Path(args.evidence_path))
    elif args.profile == "mainline":
        registry = load_anchor_registry(
            source_config.anchor_registry_path,
            source_kind=source_config.source_kind,
        )
    else:
        registry = AnchorRegistry([
            _make_test_anchor("test_code", "coding and programming activity"),
            _make_test_anchor("test_email", "email and messaging communication"),
        ])

    # Build WakeCore for the selected mode
    ranker_mode = (
        "production-mainline"
        if source_config.source_kind == "raw_ocr_export"
        else "baseline-eval"
    )
    wake_core = _build_wake_core(
        args.mode,
        registry,
        force_hash_embedding=args.force_hash_embedding,
        ranker_mode=ranker_mode,
    )

    evidence_intake = EvidenceIntake()
    runner = ShadowModeRunner(
        wake_core=wake_core,
        evidence_intake=evidence_intake,
        anchor_registry=registry,
        output_dir=args.output_dir,
    )
    if args.once:
        _reset_once_outputs(Path(args.output_dir))

    print(f"Shadow Mode starting — watching {args.evidence_path}")
    print(f"Output directory: {args.output_dir}")
    print(f"Mode: {args.mode}")
    if args.once:
        print("One-shot mode: processing existing evidence and exiting.")
    else:
        print("Press Ctrl+C to stop.")

    try:
        if args.once:
            runner.run_once(evidence_path=args.evidence_path)
        else:
            runner.run_continuous(
                evidence_path=args.evidence_path,
                interval=args.interval,
            )
    except KeyboardInterrupt:
        pass
    finally:
        runner._close_log()
        _write_shadow_metrics(Path(args.output_dir))


def _reset_once_outputs(output_dir: Path) -> None:
    """Make one-shot replay output repeatable by removing stale aggregates."""
    for filename in (
        "shadow_log.jsonl",
        "shadow_metrics.json",
        "wake_decisions.jsonl",
        "wake_observer_metrics.json",
        "rejected_evidence.jsonl",
    ):
        path = output_dir / filename
        if path.exists():
            path.unlink()


def _write_shadow_metrics(output_dir: Path) -> None:
    """Read shadow_log.jsonl and write shadow_metrics.json."""
    log_path = output_dir / "shadow_log.jsonl"
    if not log_path.exists():
        return

    entries: list[dict[str, object]] = []
    with open(log_path, "r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if not stripped:
                continue
            entries.append(json.loads(stripped))

    metrics = shadow_metrics(entries)
    metrics_path = output_dir / "shadow_metrics.json"
    metrics_path.write_text(
        json.dumps(metrics, indent=2, ensure_ascii=False),
        encoding="utf-8",
    )
    print(f"\nShadow metrics written to {metrics_path}")
    print(json.dumps(metrics, ensure_ascii=False))

    decisions_path = output_dir / "wake_decisions.jsonl"
    if decisions_path.exists():
        observations = _load_jsonl(decisions_path)
        observer = wake_observer_metrics(observations)
        observer_path = output_dir / "wake_observer_metrics.json"
        observer_path.write_text(
            json.dumps(observer, indent=2, ensure_ascii=False),
            encoding="utf-8",
        )
        print(f"Wake observer metrics written to {observer_path}")


def _load_jsonl(path: Path) -> list[dict[str, object]]:
    entries: list[dict[str, object]] = []
    with path.open("r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if stripped:
                entries.append(json.loads(stripped))
    return entries


if __name__ == "__main__":
    main()
