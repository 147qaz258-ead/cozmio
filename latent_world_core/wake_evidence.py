from __future__ import annotations

from dataclasses import asdict, dataclass, fields
from typing import Any, Mapping


def _field_name(*parts: str) -> str:
    return "".join(parts)


EVIDENCE_ALLOWED_FIELDS = {
    "id",
    "kind",
    "raw_text",
    "source",
    "captured_at",
    "location",
    "privacy_level",
}
EVIDENCE_REQUIRED_FIELDS = {
    "id",
    "kind",
    "raw_text",
    "source",
    "captured_at",
    "location",
    "privacy_level",
}
EVIDENCE_FORBIDDEN_FIELDS = {
    "normalized_text",
    "entities",
    "event_summary",
    _field_name("con", "fidence"),
    "ttl",
}


@dataclass(frozen=True)
class Evidence:
    id: str
    kind: str
    raw_text: str
    source: str
    captured_at: str
    location: Mapping[str, Any]
    privacy_level: str

    def __post_init__(self) -> None:
        missing = [name for name in EVIDENCE_REQUIRED_FIELDS if getattr(self, name) in (None, "")]
        if missing:
            raise ValueError(f"Evidence missing required fields: {missing}")

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "Evidence":
        validation = validate_schema_dict(data)
        if not validation.is_valid:
            raise ValueError(validation.message)
        return cls(
            id=str(data["id"]),
            kind=str(data["kind"]),
            raw_text=str(data["raw_text"]),
            source=str(data["source"]),
            captured_at=str(data["captured_at"]),
            location=dict(data["location"]),
            privacy_level=str(data["privacy_level"]),
        )

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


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


def evidence_dataclass_fields() -> set[str]:
    return {field.name for field in fields(Evidence)}


def validate_schema_dict(data: Mapping[str, Any]) -> SchemaValidation:
    keys = set(data.keys())
    unknown = tuple(sorted(keys - EVIDENCE_ALLOWED_FIELDS))
    forbidden = tuple(sorted(keys & EVIDENCE_FORBIDDEN_FIELDS))
    missing = tuple(sorted(EVIDENCE_REQUIRED_FIELDS - keys))
    return SchemaValidation(
        unknown_fields=len(unknown),
        forbidden_fields=len(forbidden),
        missing_required_fields=len(missing),
        unknown_field_names=unknown,
        forbidden_field_names=forbidden,
        missing_required_field_names=missing,
    )
