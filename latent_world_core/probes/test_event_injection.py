"""Event injection probe — validates EventDetector dedup and window-switch logic."""
from __future__ import annotations

import argparse
import json
import logging
from typing import Any

from latent_world_core.event_detector import EventDetector

logger = logging.getLogger(__name__)


# ---------------------------------------------------------------------------
# Scenario: multi_window_switch
# ---------------------------------------------------------------------------

def _multi_window_switch_signals() -> list[dict[str, Any]]:
    """3 signals each from a different app/window."""
    return [
        {
            "app_name": "VSCode",
            "window_title": "main.py - cozmio",
            "text": "def hello(): pass",
            "timestamp": "2026-06-26T10:00:00+08:00",
            "event_type": "window_event",
        },
        {
            "app_name": "Chrome",
            "window_title": "PyTorch docs - Google Chrome",
            "text": "Welcome to PyTorch documentation",
            "timestamp": "2026-06-26T10:00:05+08:00",
            "event_type": "app_switch",
        },
        {
            "app_name": "WindowsTerminal",
            "window_title": "pwsh - cozmio",
            "text": "PS> cargo test --workspace",
            "timestamp": "2026-06-26T10:00:10+08:00",
            "event_type": "terminal_event",
        },
    ]


def run_multi_window_switch() -> dict[str, Any]:
    detector = EventDetector()
    signals = _multi_window_switch_signals()
    events = [detector.detect(s) for s in signals]
    independent = [e for e in events if e is not None]

    passed = len(independent) >= 3
    return {
        "scenario": "multi_window_switch",
        "total_signals": len(signals),
        "independent_events": len(independent),
        "threshold": "independent_events >= 3",
        "passed": passed,
    }


# ---------------------------------------------------------------------------
# Scenario: ocr_dedup
# ---------------------------------------------------------------------------

def _ocr_dedup_signals() -> list[dict[str, Any]]:
    """10 signals: 6 near-identical OCR frames + 4 other signals.

    Expected: 6 identical Zoom frames → 1 emitted (5 merged),
    2 near-identical VSCode frames → 1 emitted (1 merged),
    2 truly distinct app switches → 2 emitted.
    Total independent = 4, dedup_rate = 0.60.
    """
    base_text = "Meeting notes: discuss Q3 roadmap, budget review, team sync"
    # 6 near-identical frames in the same app
    identical_frames = [
        {
            "app_name": "Zoom",
            "window_title": "Meeting - Zoom",
            "text": base_text,
            "timestamp": f"2026-06-26T11:00:{i:02d}+08:00",
            "event_type": "screen_ocr",
        }
        for i in range(6)
    ]
    # 2 near-identical VSCode frames (same app, text Jaccard > 0.9)
    vscode_similar = [
        {
            "app_name": "VSCode",
            "window_title": "app.py - project",
            "text": "import torch; model = torch.nn.Linear(10, 5)",
            "timestamp": "2026-06-26T11:01:00+08:00",
            "event_type": "window_event",
        },
        {
            "app_name": "VSCode",
            "window_title": "app.py - project",
            "text": "import torch; model = torch.nn.Linear(10, 5)",
            "timestamp": "2026-06-26T11:01:01+08:00",
            "event_type": "window_event",
        },
    ]
    # 2 truly distinct events with different apps
    distinct = [
        {
            "app_name": "Chrome",
            "window_title": "Stack Overflow",
            "text": "How to fix CUDA out of memory error in PyTorch",
            "timestamp": "2026-06-26T11:02:00+08:00",
            "event_type": "app_switch",
        },
        {
            "app_name": "Slack",
            "window_title": "Slack - cozmio",
            "text": "Hey team, the deploy is done. Please verify staging.",
            "timestamp": "2026-06-26T11:04:00+08:00",
            "event_type": "app_switch",
        },
    ]
    return identical_frames + vscode_similar + distinct


def run_ocr_dedup() -> dict[str, Any]:
    detector = EventDetector()
    signals = _ocr_dedup_signals()
    events = [detector.detect(s) for s in signals]
    independent = [e for e in events if e is not None]

    dedup_rate = 1 - len(independent) / len(signals)
    passed = 0.60 <= dedup_rate <= 0.90

    return {
        "scenario": "ocr_dedup",
        "total_signals": len(signals),
        "independent_events": len(independent),
        "dedup_rate": round(dedup_rate, 4),
        "threshold": "0.60 <= dedup_rate <= 0.90",
        "passed": passed,
    }


# ---------------------------------------------------------------------------
# CLI entry
# ---------------------------------------------------------------------------

_SCENARIOS = {
    "multi_window_switch": run_multi_window_switch,
    "ocr_dedup": run_ocr_dedup,
}


def main() -> None:
    parser = argparse.ArgumentParser(description="Event injection probe")
    parser.add_argument(
        "--scenario",
        required=True,
        choices=list(_SCENARIOS.keys()),
        help="Scenario to run",
    )
    args = parser.parse_args()

    report = _SCENARIOS[args.scenario]()
    print(json.dumps(report, indent=2))

    if not report["passed"]:
        logger.error("Scenario %s FAILED", args.scenario)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
