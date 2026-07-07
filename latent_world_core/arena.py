from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Any

from latent_world_core.anchor import Anchor, AnchorLifecycle, AnchorSourceKind, NULL_ANCHOR
from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.evidence_ext import WakeEvidence
from latent_world_core.wake_core import WakeCore
from types import SimpleNamespace


@dataclass(frozen=True)
class ArenaSample:
    sample_id: str
    event: dict[str, Any]
    context_note: str
    anchors: list[dict[str, Any]]
    gold_winner: str
    decision: str
    expected_surface_reason: str
    why_not_others: dict[str, str]


@dataclass(frozen=True)
class ArenaResult:
    sample_id: str
    gold_winner: str
    winner_anchor_id: str
    decision_type: str
    ranked_anchor_ids: list[str]
    reason_text: str

    @property
    def correct(self) -> bool:
        return self.gold_winner == self.winner_anchor_id


class EmptyEvidenceStore:
    def query(self, since: Any) -> list[WakeEvidence]:
        return []


class EmptyMemoryStore:
    def query(self, kind: str) -> list[Any]:
        return []


def load_arena(path: str | Path) -> list[ArenaSample]:
    samples: list[ArenaSample] = []
    with Path(path).open("r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if not stripped:
                continue
            record = json.loads(stripped)
            samples.append(ArenaSample(**record))
    return samples


def run_arena(
    wake_core: WakeCore,
    samples: list[ArenaSample],
    anchor_registry: AnchorRegistry | None = None,
) -> list[ArenaResult]:
    results: list[ArenaResult] = []
    for sample in samples:
        registry = anchor_registry or _registry_from_sample(sample)
        event = _event_from_sample(sample)
        decision = wake_core.run(
            event,
            EmptyEvidenceStore(),
            registry,
            SimpleNamespace(current_activity=None, current_goal=None),
            EmptyMemoryStore(),
        )
        results.append(
            ArenaResult(
                sample_id=sample.sample_id,
                gold_winner=sample.gold_winner,
                winner_anchor_id=decision.winner_anchor_id,
                decision_type=decision.decision_type,
                ranked_anchor_ids=decision.ranked_anchor_ids,
                reason_text=decision.reason_text,
            )
        )
    return results


def registry_for_sample(sample: ArenaSample) -> AnchorRegistry:
    return _registry_from_sample(sample)


def _event_from_sample(sample: ArenaSample) -> WakeEvidence:
    event = sample.event
    event_text = str(event.get("text", ""))
    source = str(event.get("source", "manual"))
    return WakeEvidence(
        id=f"{sample.sample_id}:event",
        kind=_map_event_kind(str(event.get("kind", "user_input"))),
        raw_text=event_text,
        source=source,
        captured_at=str(event.get("captured_at", "2026-07-05T00:00:00+00:00")),
        location={"sample_kind": event.get("kind", "user_input")},
        privacy_level=str(event.get("privacy_level", "local_only")),
    )


def _registry_from_sample(sample: ArenaSample) -> AnchorRegistry:
    registry = AnchorRegistry([NULL_ANCHOR])
    for record in sample.anchors:
        if record.get("id") == NULL_ANCHOR.id:
            continue
        registry.register(
            Anchor(
                id=str(record["id"]),
                kind=str(record.get("kind", "project")),
                text=str(record["text"]),
                evidence_refs=list(record.get("evidence_refs", [f"{sample.sample_id}:event"])),
                lifecycle_state=str(record.get("lifecycle_state", AnchorLifecycle.ACTIVE.value)),
                source_kind=str(record.get("source_kind", AnchorSourceKind.CONVERSATION_DERIVED.value)),
                created_at=str(record.get("created_at", "2026-07-05T00:00:00+00:00")),
            )
        )
    return registry


def _map_event_kind(kind: str) -> str:
    lowered = kind.lower()
    if "email" in lowered or "message" in lowered:
        return "email_message"
    if "file" in lowered or "doc" in lowered or "plan" in lowered:
        return "file_change"
    if "screen" in lowered or "ocr" in lowered:
        return "ocr_span"
    if "web" in lowered or "page" in lowered:
        return "web_page"
    if "window" in lowered:
        return "window_event"
    return "user_input"
