"""Signal chain smoke test: ActivitySignal → encode → inject → field.E check."""
from __future__ import annotations

import argparse
import json
import logging
from typing import Any

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.encoding import (
    EncoderProvider,
    encode_activity_signal,
    inject_disturbance,
)
from latent_world_core.model_assets import load_model_assets
from latent_world_core.signals import ActivitySignal

logger = logging.getLogger(__name__)

_FIXTURES: list[dict[str, Any]] = [
    {
        "signal_id": "chain-smoke-1",
        "timestamp": "2026-06-26T00:00:00+08:00",
        "source_type": "probe",
        "source_ref": "signal_chain:smoke_1",
        "text": "User opened a new file in the editor.",
        "event_type": "window_event",
        "app_name": "VSCode",
        "window_title": "main.py - project",
        "time_gap_ms": 500,
        "metadata": {"fixture": "signal_chain"},
    },
    {
        "signal_id": "chain-smoke-2",
        "timestamp": "2026-06-26T00:00:01+08:00",
        "source_type": "probe",
        "source_ref": "signal_chain:smoke_2",
        "text": "Terminal command completed with exit code 0.",
        "event_type": "terminal_event",
        "app_name": "WindowsTerminal",
        "window_title": "pwsh - cozmio",
        "time_gap_ms": 1200,
        "metadata": {"fixture": "signal_chain"},
    },
    {
        "signal_id": "chain-smoke-3",
        "timestamp": "2026-06-26T00:00:02+08:00",
        "source_type": "probe",
        "source_ref": "signal_chain:smoke_3",
        "text": "Switched to browser to review documentation.",
        "event_type": "app_switch",
        "app_name": "Chrome",
        "window_title": "PyTorch docs - Google Chrome",
        "time_gap_ms": 3000,
        "metadata": {"fixture": "signal_chain"},
    },
]


def _build_signals() -> list[ActivitySignal]:
    return [ActivitySignal(**fixture) for fixture in _FIXTURES]


def run_smoke() -> dict[str, Any]:
    """Run the full signal chain and return a JSON-serialisable report."""
    signals = _build_signals()
    report: dict[str, Any] = {
        "signal_count": len(signals),
        "injected_count": 0,
        "field_energy_after": 0.0,
        "chain_broken_at": None,
    }

    # --- encode ---
    registry = load_model_assets()
    provider = EncoderProvider(registry)
    disturbances = []
    for signal in signals:
        try:
            disturbance = encode_activity_signal(signal, provider)
            disturbances.append(disturbance)
        except Exception:
            logger.exception("encode_activity_signal failed for %s", signal.signal_id)
            report["chain_broken_at"] = "encode_failed"
            return report

    # --- inject ---
    world = LatentWorld(WorldConfig())
    for disturbance in disturbances:
        try:
            result = inject_disturbance(world, disturbance)
            if result.accepted:
                report["injected_count"] += 1
        except Exception:
            logger.exception("inject_disturbance failed for %s", disturbance.source_ref)
            report["chain_broken_at"] = "inject_failed"
            return report

    report["field_energy_after"] = float(world.field.E.sum().item())
    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Signal chain smoke test")
    parser.add_argument("--smoke", action="store_true", help="Run the smoke test")
    args = parser.parse_args()
    if not args.smoke:
        parser.print_help()
        raise SystemExit(0)

    report = run_smoke()
    print(json.dumps(report, indent=2))

    passed = report["injected_count"] == 3 and report["field_energy_after"] > 0
    if not passed:
        raise SystemExit(
            f"signal_chain_smoke_failed: injected_count={report['injected_count']}, "
            f"field_energy_after={report['field_energy_after']}, "
            f"chain_broken_at={report['chain_broken_at']}"
        )


if __name__ == "__main__":
    main()
