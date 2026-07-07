from __future__ import annotations

from ..signals import ActivitySignal


def ocr_text_surface(signal: ActivitySignal) -> str:
    return signal.text

