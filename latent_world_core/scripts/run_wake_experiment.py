#!/usr/bin/env python3
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path


_REPO_ROOT = Path(__file__).resolve().parents[2]
_LATENT_ROOT = _REPO_ROOT / "latent_world_core"
sys.path.insert(0, str(_REPO_ROOT))

from latent_world_core.eval.wake_experiment import build_wake_experiment  # noqa: E402
from latent_world_core.shadow_profiles import RAW_OCR_MAINLINE, WAKE_ARENA_REPLAY  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser(description="Build a Wake Anchor experiment review packet")
    parser.add_argument("--source-dir", default="artifacts/wake_mainline")
    parser.add_argument("--output-root", default="artifacts/wake_experiments")
    parser.add_argument("--run-id", default=None)
    parser.add_argument("--profile", default="mainline", choices=["mainline"])
    parser.add_argument("--data-mode", default=RAW_OCR_MAINLINE, choices=[RAW_OCR_MAINLINE, WAKE_ARENA_REPLAY])
    parser.add_argument("--evidence-path", default="data/raw_ocr_export.jsonl")
    parser.add_argument("--samples", default=None)
    parser.add_argument("--anchor-registry-path", default=None)
    parser.add_argument("--rerun-mainline", action="store_true")
    parser.add_argument("--sample-per-class", type=int, default=None)
    parser.add_argument("--surface-samples", type=int, default=20)
    parser.add_argument("--null-samples", type=int, default=20)
    parser.add_argument("--prepare-samples", type=int, default=10)
    args = parser.parse_args()

    if args.sample_per_class is not None and args.sample_per_class < 1:
        print("Error: --sample-per-class must be >= 1", file=sys.stderr)
        return 2
    if min(args.surface_samples, args.null_samples, args.prepare_samples) < 1:
        print("Error: per-class sample limits must be >= 1", file=sys.stderr)
        return 2
    if args.data_mode == RAW_OCR_MAINLINE and args.samples is not None:
        print("Error: raw-ocr-mainline must not receive --samples", file=sys.stderr)
        return 2
    if args.data_mode == WAKE_ARENA_REPLAY and args.samples is None:
        print("Error: wake-arena-replay requires --samples", file=sys.stderr)
        return 2

    run_id = args.run_id or _default_run_id()
    output_dir = _resolve_latent_path(args.output_root) / run_id
    source_dir = _resolve_latent_path(args.source_dir)
    data_source_type = "existing_wake_mainline"
    rerun_command: list[str] | None = None

    if args.rerun_mainline:
        source_dir = output_dir / "mainline_artifacts"
        source_dir.mkdir(parents=True, exist_ok=True)
        rerun_command = [
            sys.executable,
            str(_LATENT_ROOT / "scripts" / "run_shadow.py"),
            "--once",
            "--profile",
            "mainline",
            "--data-mode",
            args.data_mode,
            "--evidence-path",
            str(_resolve_latent_path(args.evidence_path)),
            "--output-dir",
            str(source_dir),
        ]
        if args.samples is not None:
            rerun_command.extend(["--samples", str(_resolve_latent_path(args.samples))])
        if args.anchor_registry_path is not None:
            rerun_command.extend([
                "--anchor-registry-path",
                str(_resolve_latent_path(args.anchor_registry_path)),
            ])
        subprocess.run(rerun_command, cwd=str(_LATENT_ROOT), check=True)
        data_source_type = "rerun_mainline"

    sample_per_class = args.sample_per_class or max(
        args.surface_samples,
        args.null_samples,
        args.prepare_samples,
    )
    sample_limits = None
    if args.sample_per_class is None:
        sample_limits = {
            "surface": args.surface_samples,
            "null": args.null_samples,
            "prepare": args.prepare_samples,
        }

    result = build_wake_experiment(
        source_dir=source_dir,
        output_dir=output_dir,
        run_id=run_id,
        profile=args.profile,
        data_source_type=data_source_type,
        evidence_path=_resolve_latent_path(args.evidence_path),
        command_args=vars(args),
        sample_per_class=sample_per_class,
        sample_limits=sample_limits,
        include_git=True,
        repo_root=_REPO_ROOT,
        rerun_command=rerun_command,
        source_kind_override=(
            "raw_ocr_export" if args.data_mode == RAW_OCR_MAINLINE else "wake_arena_replay"
        ),
    )
    print(json.dumps(result, ensure_ascii=False))
    return 0


def _resolve_latent_path(raw_path: str) -> Path:
    path = Path(raw_path)
    if path.is_absolute():
        return path
    return _LATENT_ROOT / path


def _default_run_id() -> str:
    return "wake_exp_" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")


if __name__ == "__main__":
    raise SystemExit(main())
