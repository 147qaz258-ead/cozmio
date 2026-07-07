from __future__ import annotations

from dataclasses import dataclass
from datetime import datetime, timedelta
from typing import Any, Protocol

from latent_world_core.anchor import Anchor, LifecycleState
from latent_world_core.evidence_ext import WakeEvidence


class EvidenceStore(Protocol):
    def query(self, since: datetime) -> list[WakeEvidence]:
        ...


class MemoryStore(Protocol):
    def query(self, kind: str) -> list[Any]:
        ...


@dataclass(frozen=True)
class ContextProjection:
    event: WakeEvidence
    recent_evidence: tuple[WakeEvidence, ...]
    active_anchors: tuple[Anchor, ...]
    current_activity: Any | None = None
    current_goal: Any | None = None
    user_principles: tuple[str, ...] = ()


def assemble_context(
    event: WakeEvidence,
    evidence_store: EvidenceStore,
    anchor_registry: Any,
    world_model_or_memory_store: Any,
    memory_store: MemoryStore | None = None,
    lookback_minutes: int = 30,
) -> ContextProjection:
    world_model = None
    if memory_store is None:
        memory_store = world_model_or_memory_store
    else:
        world_model = world_model_or_memory_store
    captured_at = parse_datetime(event.captured_at)
    since = captured_at - timedelta(minutes=lookback_minutes)
    recent_evidence = tuple(evidence_store.query(since=since))
    active_anchors = tuple(anchor_registry.query(lifecycle_state=LifecycleState.ACTIVE.value))
    user_principles = tuple(normalize_memory_entry(item) for item in memory_store.query(kind="principle"))
    return ContextProjection(
        event=event,
        recent_evidence=recent_evidence,
        active_anchors=active_anchors,
        current_activity=getattr(world_model, "current_activity", None),
        current_goal=getattr(world_model, "current_goal", None),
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
