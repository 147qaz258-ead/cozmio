from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from wake_core.anchor import Anchor, LifecycleState, SourceKind
from wake_core.anchor_registry import AnchorRegistry
from wake_core.evidence import Evidence
from wake_core.wake_core import WakeCore
from wake_core.wake_decision import WakeDecision


DEFAULT_CAPTURED_AT = "2026-07-05T00:00:00+08:00"


@dataclass(frozen=True)
class ArenaSample:
    sample_id: str
    event: Evidence
    anchors: tuple[Anchor, ...]
    gold_winner: str
    decision: str
    context_note: str
    expected_surface_reason: str


@dataclass(frozen=True)
class ArenaResult:
    sample_id: str
    gold_winner: str
    gold_decision: str
    decision: WakeDecision

    @property
    def top1_correct(self) -> bool:
        return self.decision.winner_anchor_id == self.gold_winner

    @property
    def gold_in_ranked(self) -> bool:
        return self.gold_winner in self.decision.ranked_anchor_ids


class ListEvidenceStore:
    def __init__(self, evidence: list[Evidence]) -> None:
        self._evidence = evidence

    def query(self, since: object) -> list[Evidence]:
        return list(self._evidence)


class EmptyMemoryStore:
    def query(self, kind: str) -> list[str]:
        return []


def load_arena(path: str | Path) -> list[ArenaSample]:
    samples: list[ArenaSample] = []
    with Path(path).open("r", encoding="utf-8") as handle:
        for line in handle:
            if not line.strip():
                continue
            data = json.loads(line)
            samples.append(arena_sample_from_dict(data))
    return samples


def arena_sample_from_dict(data: dict[str, Any]) -> ArenaSample:
    sample_id = str(data["sample_id"])
    event_data = data["event"]
    event = Evidence(
        id=f"{sample_id}_event",
        kind=str(event_data["kind"]),
        raw_text=str(event_data.get("raw_text", event_data.get("text", ""))),
        source=str(event_data["source"]),
        captured_at=str(event_data.get("captured_at", DEFAULT_CAPTURED_AT)),
        location=dict(event_data.get("location", {})),
        privacy_level=str(event_data.get("privacy_level", "local_only")),
    )
    anchors = tuple(anchor_from_sample(item) for item in data["anchors"] if item.get("id") != "NULL")
    return ArenaSample(
        sample_id=sample_id,
        event=event,
        anchors=anchors,
        gold_winner=str(data["gold_winner"]),
        decision=str(data["decision"]),
        context_note=str(data.get("context_note", "")),
        expected_surface_reason=str(data.get("expected_surface_reason", "")),
    )


def anchor_from_sample(data: dict[str, Any]) -> Anchor:
    return Anchor(
        id=str(data["id"]),
        kind=str(data["kind"]),
        text=str(data["text"]),
        evidence_refs=tuple(str(item) for item in data.get("evidence_refs", [])),
        lifecycle_state=str(data.get("lifecycle_state", LifecycleState.ACTIVE.value)),
        source_kind=str(data.get("source_kind", SourceKind.CONVERSATION_DERIVED.value)),
        created_at=str(data.get("created_at", DEFAULT_CAPTURED_AT)),
    )


def run_arena(wake_core: WakeCore, samples: list[ArenaSample]) -> list[ArenaResult]:
    results: list[ArenaResult] = []
    for sample in samples:
        registry = AnchorRegistry(list(sample.anchors))
        evidence_store = ListEvidenceStore([sample.event])
        memory_store = EmptyMemoryStore()
        decision = wake_core.run(sample.event, evidence_store, registry, memory_store)
        results.append(
            ArenaResult(
                sample_id=sample.sample_id,
                gold_winner=sample.gold_winner,
                gold_decision=sample.decision,
                decision=decision,
            )
        )
    return results
