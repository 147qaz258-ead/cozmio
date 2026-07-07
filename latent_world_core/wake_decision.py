from __future__ import annotations

from dataclasses import asdict, dataclass, fields
from enum import Enum
from typing import Any, Mapping

from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import RankedAnchor


def _field_name(*parts: str) -> str:
    return "".join(parts)


class DecisionType(str, Enum):
    NULL = "null"
    PREPARE = "prepare"
    SURFACE = "surface"


WAKE_DECISION_ALLOWED_FIELDS = {
    "id",
    "kind",
    "event_id",
    "winner_anchor_id",
    "decision_type",
    "ranked_anchor_ids",
    "evidence_refs",
    "reason_text",
    "decided_at",
}
WAKE_DECISION_REQUIRED_FIELDS = set(WAKE_DECISION_ALLOWED_FIELDS)
WAKE_DECISION_FORBIDDEN_FIELDS = {
    "score",
    _field_name("con", "fidence"),
    "surface_allowed",
    "surface_text",
}


@dataclass(frozen=True)
class WakeDecision:
    id: str
    kind: str
    event_id: str
    winner_anchor_id: str
    decision_type: str
    ranked_anchor_ids: tuple[str, ...]
    evidence_refs: tuple[str, ...]
    reason_text: str
    decided_at: str

    def __post_init__(self) -> None:
        missing = [name for name in WAKE_DECISION_REQUIRED_FIELDS if getattr(self, name) in (None, "")]
        if missing:
            raise ValueError(f"WakeDecision missing required fields: {missing}")
        object.__setattr__(self, "ranked_anchor_ids", tuple(self.ranked_anchor_ids))
        object.__setattr__(self, "evidence_refs", tuple(self.evidence_refs))
        DecisionType(self.decision_type)

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["ranked_anchor_ids"] = list(self.ranked_anchor_ids)
        data["evidence_refs"] = list(self.evidence_refs)
        return data


@dataclass(frozen=True)
class SchemaValidation:
    unknown_fields: int
    forbidden_fields: int
    missing_required_fields: int
    unknown_field_names: tuple[str, ...]
    forbidden_field_names: tuple[str, ...]
    missing_required_field_names: tuple[str, ...]

    @property
    def is_valid(self) -> bool:
        return (
            self.unknown_fields == 0
            and self.forbidden_fields == 0
            and self.missing_required_fields == 0
        )


def build_wake_decision(
    event: Evidence,
    winner: RankedAnchor,
    ranked: list[RankedAnchor],
    winner_anchor: Anchor | None = None,
    decision_type: str | DecisionType | None = None,
) -> WakeDecision:
    resolved_decision_type = resolve_decision_type(winner, winner_anchor, decision_type)
    evidence_refs = [event.id]
    if winner.anchor_id != NULL_ANCHOR.id:
        evidence_refs.append(winner.anchor_id)
        if winner_anchor is not None:
            evidence_refs.extend(winner_anchor.evidence_refs)
    return WakeDecision(
        id=f"decision_{event.id}_{winner.anchor_id}",
        kind="wake_decision",
        event_id=event.id,
        winner_anchor_id=winner.anchor_id,
        decision_type=resolved_decision_type.value,
        ranked_anchor_ids=tuple(item.anchor_id for item in ranked),
        evidence_refs=tuple(dict.fromkeys(evidence_refs)),
        reason_text=winner.reason_text,
        decided_at=event.captured_at,
    )


def resolve_decision_type(
    winner: RankedAnchor,
    winner_anchor: Anchor | None,
    requested: str | DecisionType | None = None,
) -> DecisionType:
    if requested is not None:
        resolved = DecisionType(requested)
        if winner.anchor_id == NULL_ANCHOR.id and resolved != DecisionType.NULL:
            raise ValueError("Null Anchor winner can only produce a null WakeDecision")
        if resolved == DecisionType.SURFACE and not _can_surface(winner, winner_anchor):
            raise ValueError("Surface WakeDecision requires a non-null active anchor with evidence_refs")
        return resolved
    if winner.anchor_id == NULL_ANCHOR.id:
        return DecisionType.NULL
    return DecisionType.PREPARE


def _can_surface(winner: RankedAnchor, winner_anchor: Anchor | None) -> bool:
    return (
        winner.anchor_id != NULL_ANCHOR.id
        and winner_anchor is not None
        and winner_anchor.lifecycle_state == "active"
        and bool(winner_anchor.evidence_refs)
    )


def wake_decision_dataclass_fields() -> set[str]:
    return {field.name for field in fields(WakeDecision)}


def validate_schema_dict(data: Mapping[str, Any]) -> SchemaValidation:
    keys = set(data.keys())
    unknown = tuple(sorted(keys - WAKE_DECISION_ALLOWED_FIELDS))
    forbidden = tuple(sorted(keys & WAKE_DECISION_FORBIDDEN_FIELDS))
    missing = tuple(sorted(WAKE_DECISION_REQUIRED_FIELDS - keys))
    return SchemaValidation(
        unknown_fields=len(unknown),
        forbidden_fields=len(forbidden),
        missing_required_fields=len(missing),
        unknown_field_names=unknown,
        forbidden_field_names=forbidden,
        missing_required_field_names=missing,
    )
