from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime, timedelta
from typing import Any, Protocol

from wake_core.anchor import Anchor, LifecycleState
from wake_core.evidence import Evidence


class EvidenceStore(Protocol):
    def query(self, since: datetime) -> list[Evidence]:
        ...


class MemoryStore(Protocol):
    def query(self, kind: str) -> list[Any]:
        ...


@dataclass(frozen=True)
class ContextProjection:
    event: Evidence
    recent_evidence: tuple[Evidence, ...]
    active_anchors: tuple[Anchor, ...]
    user_principles: tuple[str, ...]


def assemble_context(
    event: Evidence,
    evidence_store: EvidenceStore,
    anchor_registry: Any,
    memory_store: MemoryStore,
    lookback_minutes: int = 30,
) -> ContextProjection:
    captured_at = parse_datetime(event.captured_at)
    since = captured_at - timedelta(minutes=lookback_minutes)
    recent_evidence = tuple(evidence_store.query(since=since))
    active_anchors = tuple(anchor_registry.query(lifecycle_state=LifecycleState.ACTIVE.value))
    user_principles = tuple(normalize_memory_entry(item) for item in memory_store.query(kind="principle"))
    return ContextProjection(
        event=event,
        recent_evidence=recent_evidence,
        active_anchors=active_anchors,
        user_principles=user_principles,
    )


def parse_datetime(value: str) -> datetime:
    normalized = value.replace("Z", "+00:00")
    return datetime.fromisoformat(normalized)


def normalize_memory_entry(value: Any) -> str:
    if isinstance(value, str):
        return value
    if hasattr(value, "text"):
        return str(value.text)
    if isinstance(value, dict) and "text" in value:
        return str(value["text"])
    return str(value)
