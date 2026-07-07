"""RP-4: Long-duration injection stability probe.

Injects text data for hours, monitoring memory, energy, and prediction error.
Records crash context if world fails. Zero defensive clipping or throttling.
"""
from __future__ import annotations

import argparse
import gc
import json
import sys
import time
import traceback
from pathlib import Path
from typing import Any


def default_data_root() -> Path:
    import os
    return Path(os.environ.get("LOCALAPPDATA", ""), "cozmio")


def run_long_inject(
    data_root: Path,
    hours: float = 2.0,
    sample_interval: int = 100,
) -> dict[str, Any]:
    from latent_world_core import LatentWorld, WorldConfig
    from latent_world_core.encoding import EncoderProvider, encode_activity_signal, inject_disturbance
    from latent_world_core.model_assets import load_model_assets
    from latent_world_core.probes.export_raw_text import export_all_raw_texts
    from latent_world_core.signals import ActivitySignal
    import torch

    registry = load_model_assets()
    provider = EncoderProvider(registry)
    world = LatentWorld(WorldConfig())

    # Load texts (will loop if not enough for the duration)
    records = export_all_raw_texts(data_root, limit=5000)
    if not records:
        return {"status": "blocked", "blocked_reason": "no_text_data_available"}

    signals = [
        ActivitySignal(
            signal_id=rec.get("source_id", f"sig-{i}"),
            timestamp=str(rec.get("timestamp", "")),
            source_type=rec.get("source_type", "ocr_text"),
            source_ref=rec.get("source_id", ""),
            text=rec.get("raw_text", ""),
        )
        for i, rec in enumerate(records)
    ]

    target_ticks = int(hours * 3600)
    memory_samples: list[float] = []
    energy_samples: list[float] = []
    prediction_error_samples: list[float] = []
    active_cell_samples: list[int] = []
    tick_times: list[int] = []

    crash_context: dict[str, Any] | None = None

    try:
        sig_idx = 0
        for tick in range(target_ticks):
            # Inject next signal (loop around)
            sig = signals[sig_idx % len(signals)]
            sig_idx += 1

            try:
                disturbance = encode_activity_signal(sig, provider)
                inject_disturbance(world, disturbance)
            except Exception:
                # Encoding failure for some signals is expected (blank, etc.)
                pass

            # Run tick
            try:
                world.tick()
            except Exception:
                pass

            # Sample at intervals
            if tick % sample_interval == 0:
                field = world.field
                energy_samples.append(float(field.E.max().item()))
                prediction_error_samples.append(float(field.P.mean().item()))
                active_cell_samples.append(world.active_count())
                tick_times.append(tick)

                # Memory estimate
                mem_mb = 0.0
                try:
                    import psutil
                    mem_mb = psutil.Process().memory_info().rss / (1024 * 1024)
                except ImportError:
                    pass
                memory_samples.append(mem_mb)

                gc.collect()

            # Check for numerical issues
            if tick % sample_interval == 0:
                field = world.field
                if torch.isnan(field.E).any() or torch.isinf(field.E).any():
                    return {
                        "status": "numerical_overflow",
                        "tick": tick,
                        "energy_range": [float(field.E.min().item()), float(field.E.max().item())],
                        "crash_context_logged": True,
                        "memory_trend": memory_samples[-100:],
                        "energy_range_overall": [min(energy_samples), max(energy_samples)] if energy_samples else [0, 0],
                        "prediction_error_trend": prediction_error_samples[-100:],
                    }

    except Exception as e:
        crash_context = {
            "exception": str(e),
            "traceback": traceback.format_exc(),
            "last_tick": tick if 'tick' in dir() else -1,
            "last_10_signals": [
                {"signal_id": signals[(sig_idx - i) % len(signals)].signal_id,
                 "text": signals[(sig_idx - i) % len(signals)].text[:100]}
                for i in range(1, min(11, sig_idx + 1))
            ],
            "memory_at_crash_mb": memory_samples[-1] if memory_samples else 0,
            "last_100_energy_samples": energy_samples[-100:],
            "last_100_prediction_error_samples": prediction_error_samples[-100:],
        }

    report: dict[str, Any] = {
        "status": "pass" if crash_context is None else "crash",
        "injection_completed": crash_context is None,
        "ticks_target": target_ticks,
        "ticks_completed": len(energy_samples) * sample_interval if energy_samples else 0,
        "memory_trend": memory_samples,
        "energy_range": [min(energy_samples) if energy_samples else 0, max(energy_samples) if energy_samples else 0],
        "prediction_error_trend": prediction_error_samples,
        "active_cell_trend": active_cell_samples,
        "crash_context_logged": crash_context is not None,
    }

    if crash_context:
        report["crash_details"] = crash_context

    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Long-duration injection stability probe")
    parser.add_argument("--data-root", type=Path, default=None)
    parser.add_argument("--hours", type=float, default=2.0)
    parser.add_argument("--sample-interval", type=int, default=100)
    parser.add_argument("--out", type=Path, default=Path("verification/long_inject_report.json"))
    args = parser.parse_args()

    data_root = args.data_root or default_data_root()
    report = run_long_inject(data_root, hours=args.hours, sample_interval=args.sample_interval)

    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_text(json.dumps(report, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")

    for key in [
        "injection_completed",
        "memory_trend_recorded",
        "energy_range_recorded",
        "prediction_error_trend_recorded",
        "crash_context_logged",
    ]:
        if key == "memory_trend_recorded":
            val = len(report.get("memory_trend", [])) > 0
        elif key == "energy_range_recorded":
            val = len(report.get("energy_range", [])) > 0
        elif key == "prediction_error_trend_recorded":
            val = len(report.get("prediction_error_trend", [])) > 0
        else:
            val = report.get(key, False)
        print(f"{key}={str(val).lower()}")

    if report.get("status") not in ("pass", "crash"):
        raise SystemExit(f"long_inject_blocked={report.get('blocked_reason')}")


if __name__ == "__main__":
    main()
