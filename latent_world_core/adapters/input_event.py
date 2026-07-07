from __future__ import annotations

from ..signals import ActivitySignal


def event_surface(signal: ActivitySignal) -> str:
    return signal.event_type

