from __future__ import annotations

from ..signals import ActivitySignal


def window_metadata(signal: ActivitySignal) -> dict[str, str]:
    return {
        "app_name": signal.app_name,
        "window_title": signal.window_title,
        "source_ref": signal.source_ref,
    }

