from __future__ import annotations

from ..signals import ActivitySignal


def screenshot_ref(signal: ActivitySignal) -> str | None:
    return signal.image_ref

