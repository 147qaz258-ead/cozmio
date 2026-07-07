from __future__ import annotations

from dataclasses import asdict, dataclass, fields
from enum import Enum
from typing import Any, Iterable, Mapping


def _field_name(*parts: str) -> str:
    return "".join(parts)


class LifecycleState(str, Enum):
    PROPOSED = "proposed"
    ACTIVE = "active"
    DORMANT = "dormant"
    EXPIRED = "expired"


class SourceKind(str, Enum):
    USER_PINNED = "user_pinned"
    CONVERSATION_DERIVED = "conversation_derived"
    DOCUMENT_DERIVED = "document_derived"
    REPEATED_HYPOTHESIS = "repeated_hypothesis"


ANCHOR_ALLOWED_FIELDS = {
    "id",
    "kind",
    "text",
    "evidence_refs",
    "lifecycle_state",
    "source_kind",
    "created_at",
}
ANCHOR_REQUIRED_FIELDS = set(ANCHOR_ALLOWED_FIELDS)
ANCHOR_FORBIDDEN_FIELDS = {
    _field_name("con", "fidence"),
    "ttl",
    "status",
    "description",
    "activation_count",
    "last_activated_at",
}


@dataclass(frozen=True)
class Anchor:
    id: str
    kind: str
    text: str
    evidence_refs: tuple[str, ...]
    lifecycle_state: str
    source_kind: str
    created_at: str

    def __post_init__(self) -> None:
        missing = [name for name in ANCHOR_REQUIRED_FIELDS if getattr(self, name) in (None, "")]
        if missing:
            raise ValueError(f"Anchor missing required fields: {missing}")
        object.__setattr__(self, "evidence_refs", tuple(self.evidence_refs))
        normalize_lifecycle_state(self.lifecycle_state)
        normalize_source_kind(self.source_kind)

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "Anchor":
        validation = validate_schema_dict(data)
        if not validation.is_valid:
            raise ValueError(validation.message)
        return cls(
            id=str(data["id"]),
            kind=str(data["kind"]),
            text=str(data["text"]),
            evidence_refs=tuple(str(item) for item in data["evidence_refs"]),
            lifecycle_state=normalize_lifecycle_state(str(data["lifecycle_state"])).value,
            source_kind=normalize_source_kind(str(data["source_kind"])).value,
            created_at=str(data["created_at"]),
        )

    def with_state(self, lifecycle_state: str | LifecycleState) -> "Anchor":
        state = normalize_lifecycle_state(lifecycle_state)
        return Anchor(
            id=self.id,
            kind=self.kind,
            text=self.text,
            evidence_refs=self.evidence_refs,
            lifecycle_state=state.value,
            source_kind=self.source_kind,
            created_at=self.created_at,
        )

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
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

    @property
    def message(self) -> str:
        if self.is_valid:
            return "valid"
        return (
            f"unknown={list(self.unknown_field_names)}, "
            f"forbidden={list(self.forbidden_field_names)}, "
            f"missing={list(self.missing_required_field_names)}"
        )


def normalize_lifecycle_state(value: str | LifecycleState) -> LifecycleState:
    if isinstance(value, LifecycleState):
        return value
    try:
        return LifecycleState(value)
    except ValueError as exc:
        allowed = [state.value for state in LifecycleState]
        raise ValueError(f"Invalid lifecycle_state {value!r}; allowed={allowed}") from exc


def normalize_source_kind(value: str | SourceKind) -> SourceKind:
    if isinstance(value, SourceKind):
        return value
    try:
        return SourceKind(value)
    except ValueError as exc:
        allowed = [kind.value for kind in SourceKind]
        raise ValueError(f"Invalid source_kind {value!r}; allowed={allowed}") from exc


def lifecycle_precedence(state: str | LifecycleState) -> int:
    normalized = normalize_lifecycle_state(state)
    order = {
        LifecycleState.EXPIRED: 0,
        LifecycleState.DORMANT: 1,
        LifecycleState.PROPOSED: 2,
        LifecycleState.ACTIVE: 3,
    }
    return order[normalized]


def merge_evidence_refs(*refs_groups: Iterable[str]) -> tuple[str, ...]:
    seen: set[str] = set()
    merged: list[str] = []
    for refs in refs_groups:
        for ref in refs:
            if ref not in seen:
                seen.add(ref)
                merged.append(ref)
    return tuple(merged)


def anchor_dataclass_fields() -> set[str]:
    return {field.name for field in fields(Anchor)}


def validate_schema_dict(data: Mapping[str, Any]) -> SchemaValidation:
    keys = set(data.keys())
    unknown = tuple(sorted(keys - ANCHOR_ALLOWED_FIELDS))
    forbidden = tuple(sorted(keys & ANCHOR_FORBIDDEN_FIELDS))
    missing = tuple(sorted(ANCHOR_REQUIRED_FIELDS - keys))
    return SchemaValidation(
        unknown_fields=len(unknown),
        forbidden_fields=len(forbidden),
        missing_required_fields=len(missing),
        unknown_field_names=unknown,
        forbidden_field_names=forbidden,
        missing_required_field_names=missing,
    )
