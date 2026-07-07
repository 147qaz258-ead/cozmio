from __future__ import annotations

import json
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Mapping

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.surface_adapter import SurfaceAdapter
from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_evidence import Evidence


@dataclass(frozen=True)
class WakeObservationRecord:
    schema_version: str
    event_id: str
    decision_id: str
    evidence_kind: str
    source: str
    captured_at: str
    raw_text_snippet: str
    winner_anchor_id: str
    decision_type: str
    ranked_anchor_ids: list[str]
    null_anchor_position: int | None
    reason_text: str
    surface_message: str | None
    evidence_refs: list[str]
    artifact_refs: dict[str, str]
    created_at: str
    latency_ms: float | None = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def build_wake_observation(
    decision: WakeDecision,
    evidence: Evidence,
    anchor_registry: AnchorRegistry | None = None,
    artifact_refs: Mapping[str, str] | None = None,
    created_at: str | None = None,
    latency_ms: float | None = None,
) -> WakeObservationRecord:
    ranked_ids = list(decision.ranked_anchor_ids)
    return WakeObservationRecord(
        schema_version="1",
        event_id=decision.event_id,
        decision_id=decision.id,
        evidence_kind=evidence.kind,
        source=evidence.source,
        captured_at=evidence.captured_at,
        raw_text_snippet=_snippet(evidence.raw_text),
        winner_anchor_id=decision.winner_anchor_id,
        decision_type=decision.decision_type,
        ranked_anchor_ids=ranked_ids,
        null_anchor_position=_null_position(ranked_ids),
        reason_text=decision.reason_text,
        surface_message=_surface_message(decision, evidence, anchor_registry),
        evidence_refs=list(decision.evidence_refs),
        artifact_refs=dict(artifact_refs or {}),
        created_at=created_at or datetime.now(timezone.utc).isoformat(),
        latency_ms=round(latency_ms, 3) if latency_ms is not None else None,
    )


def wake_observer_metrics(records: list[dict[str, object]]) -> dict[str, object]:
    total = len(records)
    without_ranked = sum(1 for record in records if not record.get("ranked_anchor_ids"))
    without_reason = sum(1 for record in records if not str(record.get("reason_text", "")).strip())
    surface_without_winner = sum(
        1
        for record in records
        if record.get("decision_type") == "surface"
        and record.get("winner_anchor_id") in (None, "", NULL_ANCHOR.id)
    )
    null_visible_interruptions = sum(
        1
        for record in records
        if record.get("decision_type") == "null"
        and _has_visible_surface_message(record.get("surface_message"))
    )
    return {
        "records": total,
        "records_without_ranked_ids": without_ranked,
        "records_without_reason": without_reason,
        "surface_without_winner_anchor": surface_without_winner,
        "null_visible_interruptions": null_visible_interruptions,
    }


def _has_visible_surface_message(value: object) -> bool:
    return isinstance(value, str) and bool(value.strip())


def append_observation(path: Path, record: WakeObservationRecord) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(record.to_dict(), ensure_ascii=False) + "\n")


def _snippet(text: str, limit: int = 300) -> str:
    normalized = " ".join(str(text).split())
    if len(normalized) <= limit:
        return normalized
    return normalized[: limit - 1] + "…"


def _null_position(ranked_anchor_ids: list[str]) -> int | None:
    for index, anchor_id in enumerate(ranked_anchor_ids, start=1):
        if anchor_id == NULL_ANCHOR.id:
            return index
    return None


def _surface_message(
    decision: WakeDecision,
    evidence: Evidence,
    anchor_registry: AnchorRegistry | None,
) -> str | None:
    if decision.decision_type != "surface" or anchor_registry is None:
        return None
    try:
        anchor = anchor_registry.get(decision.winner_anchor_id)
        intent = SurfaceAdapter().render(decision, evidence, anchor)
    except Exception:
        return None
    return intent.message or None
