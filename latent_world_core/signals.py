from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class ActivitySignal:
    signal_id: str
    timestamp: str
    source_type: str
    source_ref: str
    text: str = ""
    image_ref: str | None = None
    event_type: str = "unknown"
    app_name: str = ""
    window_title: str = ""
    time_gap_ms: int | float | None = None
    metadata: dict[str, Any] = field(default_factory=dict)

    def source(self) -> dict[str, Any]:
        return {
            "signal_id": self.signal_id,
            "timestamp": self.timestamp,
            "source_type": self.source_type,
            "source_ref": self.source_ref,
        }

    def provenance(self) -> dict[str, Any]:
        return {
            "source": self.source(),
            "event_type": self.event_type,
            "app_name": self.app_name,
            "window_title": self.window_title,
            "image_ref": self.image_ref,
            "metadata_keys": sorted(str(key) for key in self.metadata.keys()),
        }

    def text_surface(self) -> str:
        parts = [self.text, self.event_type, self.app_name, self.window_title, self.source_type]
        return " ".join(part.strip() for part in parts if part and part.strip())
