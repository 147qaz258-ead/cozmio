from __future__ import annotations

from pathlib import Path
from typing import Iterable

from latent_world.sources import collect_events, default_data_root

from ..signals import ActivitySignal


def load_fact_stream_signals(
    *,
    data_root: Path | None = None,
    limit: int = 50,
) -> list[ActivitySignal]:
    root = data_root or default_data_root()
    events = collect_events(root, limit)
    return [signal_from_event(event, ordinal=idx) for idx, event in enumerate(events)]


def iter_fact_stream_signals(
    *,
    data_root: Path | None = None,
    limit: int = 50,
) -> Iterable[ActivitySignal]:
    yield from load_fact_stream_signals(data_root=data_root, limit=limit)


def signal_from_event(event: object, *, ordinal: int = 0) -> ActivitySignal:
    evidence = getattr(event, "evidence")
    payload = getattr(event, "payload", {}) or {}
    time_gap_ms = payload.get("timestamp_ms")
    if isinstance(time_gap_ms, (int, float)) and ordinal > 0:
        time_gap_ms = 0

    return ActivitySignal(
        signal_id=str(getattr(event, "event_id")),
        timestamp=str(getattr(event, "timestamp")),
        source_type=str(getattr(event, "source")),
        source_ref=f"{getattr(evidence, 'file_path', '')}:{getattr(evidence, 'line', '')}",
        text=str(getattr(event, "text")),
        image_ref=getattr(evidence, "screenshot_ref", None),
        event_type=str(getattr(event, "kind", "window")),
        app_name=str(getattr(evidence, "app", "") or ""),
        window_title=str(getattr(evidence, "window_title", "") or ""),
        time_gap_ms=time_gap_ms if isinstance(time_gap_ms, (int, float)) else None,
        metadata={
            "event_id": str(getattr(event, "event_id")),
            "source": str(getattr(event, "source")),
            "kind": str(getattr(event, "kind")),
            "evidence_file": str(getattr(evidence, "file_path", "")),
            "evidence_line": getattr(evidence, "line", None),
            "trace_id": getattr(evidence, "trace_id", None),
        },
    )

