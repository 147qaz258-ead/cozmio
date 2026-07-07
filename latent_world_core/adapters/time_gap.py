from __future__ import annotations

from ..signals import ActivitySignal


def time_gap_ms(signal: ActivitySignal) -> int | float | None:
    return signal.time_gap_ms

