from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any


@dataclass(frozen=True)
class Observation:
    """
    统一观察记录。所有 Environment Provider 的输出格式。

    与 legacy ActivitySignal 语义等价，但名字对齐到环境/感知层。
    """
    observation_id: str
    timestamp: str
    source_type: str      # Provider 标识：screen, git, clipboard, email, calendar, ...
    source_ref: str       # 可回溯到 EvidenceStore 的引用
    text: str = ""
    image_ref: str | None = None
    event_type: str = "unknown"
    app_name: str = ""
    window_title: str = ""
    time_gap_ms: int | float | None = None
    metadata: dict[str, Any] = field(default_factory=dict)

    def provenance(self) -> dict[str, Any]:
        return {
            "observation_id": self.observation_id,
            "timestamp": self.timestamp,
            "source_type": self.source_type,
            "source_ref": self.source_ref,
            "event_type": self.event_type,
            "app_name": self.app_name,
            "window_title": self.window_title,
            "metadata_keys": sorted(str(key) for key in self.metadata.keys()),
        }

    def text_surface(self) -> str:
        parts = [self.text, self.event_type, self.app_name, self.window_title, self.source_type]
        return " ".join(part.strip() for part in parts if part and part.strip())


def from_activity_signal(signal: Any) -> Observation:
    """将 legacy ActivitySignal 转换为 Observation（无损兼容）。"""
    return Observation(
        observation_id=getattr(signal, "signal_id", "") or "",
        timestamp=getattr(signal, "timestamp", "") or "",
        source_type=getattr(signal, "source_type", "") or "",
        source_ref=getattr(signal, "source_ref", "") or "",
        text=getattr(signal, "text", "") or "",
        image_ref=getattr(signal, "image_ref", None),
        event_type=getattr(signal, "event_type", "unknown") or "unknown",
        app_name=getattr(signal, "app_name", "") or "",
        window_title=getattr(signal, "window_title", "") or "",
        time_gap_ms=getattr(signal, "time_gap_ms", None),
        metadata=dict(getattr(signal, "metadata", {})) if getattr(signal, "metadata", None) else {},
    )
