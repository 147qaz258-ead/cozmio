from __future__ import annotations

import json
import hashlib
from dataclasses import asdict, dataclass, fields
from typing import Any, Mapping

from latent_world_core.evidence import EvidenceRef, evidence_from_signal


EVIDENCE_KIND_VALUES = {
    "ocr_span",
    "email_message",
    "file_change",
    "window_event",
    "user_input",
    "web_page",
}
PRIVACY_LEVEL_VALUES = {"local_only", "can_embed", "can_send_remote"}
EVIDENCE_ALLOWED_FIELDS = {
    "id",
    "kind",
    "raw_text",
    "source",
    "captured_at",
    "location",
    "privacy_level",
    "evidence_ref",
}
EVIDENCE_REQUIRED_FIELDS = EVIDENCE_ALLOWED_FIELDS - {"evidence_ref"}
EVIDENCE_FORBIDDEN_FIELDS = {
    "normalized_text",
    "entities",
    "event_summary",
    "confidence",
    "ttl",
}


@dataclass(frozen=True)
class WakeEvidence:
    id: str
    kind: str
    raw_text: str
    source: str
    captured_at: str
    location: Mapping[str, Any]
    privacy_level: str
    evidence_ref: EvidenceRef | None = None

    def __post_init__(self) -> None:
        missing = [
            name
            for name in EVIDENCE_REQUIRED_FIELDS
            if getattr(self, name) is None
        ]
        missing.extend(
            name
            for name in ("id", "kind", "source", "captured_at", "privacy_level")
            if getattr(self, name) == ""
        )
        if missing:
            raise ValueError(f"WakeEvidence missing required fields: {sorted(set(missing))}")
        if self.kind not in EVIDENCE_KIND_VALUES:
            raise ValueError(f"Invalid evidence kind {self.kind!r}")
        if self.privacy_level not in PRIVACY_LEVEL_VALUES:
            raise ValueError(f"Invalid privacy_level {self.privacy_level!r}")

    @classmethod
    def from_dict(cls, data: Mapping[str, Any]) -> "WakeEvidence":
        validation = validate_schema_dict(data)
        if not validation.is_valid:
            raise ValueError(validation.message)
        ref_data = data.get("evidence_ref")
        evidence_ref = EvidenceRef(**ref_data) if isinstance(ref_data, dict) else None
        return cls(
            id=str(data["id"]),
            kind=str(data["kind"]),
            raw_text=str(data["raw_text"]),
            source=str(data["source"]),
            captured_at=str(data["captured_at"]),
            location=dict(data["location"]),
            privacy_level=str(data["privacy_level"]),
            evidence_ref=evidence_ref,
        )

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        if self.evidence_ref is not None:
            data["evidence_ref"] = self.evidence_ref.to_dict()
        return data


Evidence = WakeEvidence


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
    return {field.name for field in fields(WakeEvidence)}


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


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------

def _stable_id(prefix: str, parts: list[Any]) -> str:
    digest = hashlib.sha1("|".join(str(part) for part in parts).encode("utf-8")).hexdigest()
    return f"{prefix}_{digest[:12]}"


def _captured_at(data: Mapping[str, Any]) -> str:
    return str(data.get("captured_at", "") or data.get("timestamp", "") or "1970-01-01T00:00:00+00:00")


def _kind_from_source(value: str) -> str:
    lowered = value.lower()
    if "ocr" in lowered or "screen" in lowered:
        return "ocr_span"
    if "email" in lowered or "message" in lowered:
        return "email_message"
    if "file" in lowered or "git" in lowered:
        return "file_change"
    if "window" in lowered:
        return "window_event"
    if "web" in lowered or "browser" in lowered or "page" in lowered:
        return "web_page"
    return "user_input"


# ---------------------------------------------------------------------------
# Conversion functions
# ---------------------------------------------------------------------------

def from_activity_signal(signal: Any) -> WakeEvidence:
    ref = evidence_from_signal(signal)
    metadata = dict(getattr(signal, "metadata", {}) or {})
    source_type = str(getattr(signal, "source_type", "") or getattr(signal, "event_type", ""))
    return WakeEvidence(
        id=str(getattr(signal, "signal_id", "") or _stable_id("sig", [ref.source_ref, ref.timestamp])),
        kind=_kind_from_source(source_type),
        raw_text=str(getattr(signal, "text", "") or ""),
        source=str(getattr(signal, "source_ref", "") or source_type or "activity_signal"),
        captured_at=str(getattr(signal, "timestamp", "") or "1970-01-01T00:00:00+00:00"),
        location={
            "app_name": getattr(signal, "app_name", ""),
            "window_title": getattr(signal, "window_title", ""),
            "image_ref": getattr(signal, "image_ref", None),
            **metadata,
        },
        privacy_level=str(metadata.get("privacy_level", "local_only")),
        evidence_ref=ref,
    )


def from_observation(obs: Any) -> WakeEvidence:
    metadata = dict(getattr(obs, "metadata", {}) or {})
    ref = EvidenceRef(
        source_ref=str(getattr(obs, "source_ref", "")),
        signal_id=str(getattr(obs, "observation_id", "")),
        timestamp=str(getattr(obs, "timestamp", "")),
        file_path=metadata.get("evidence_file"),
        line=metadata.get("evidence_line"),
        screenshot_ref=getattr(obs, "image_ref", None),
    )
    source_type = str(getattr(obs, "source_type", "") or getattr(obs, "event_type", ""))
    return WakeEvidence(
        id=str(getattr(obs, "observation_id", "") or _stable_id("obs", [ref.source_ref, ref.timestamp])),
        kind=_kind_from_source(source_type),
        raw_text=str(getattr(obs, "text", "") or ""),
        source=str(getattr(obs, "source_ref", "") or source_type or "observation"),
        captured_at=str(getattr(obs, "timestamp", "") or "1970-01-01T00:00:00+00:00"),
        location={
            "app_name": getattr(obs, "app_name", ""),
            "window_title": getattr(obs, "window_title", ""),
            "image_ref": getattr(obs, "image_ref", None),
            **metadata,
        },
        privacy_level=str(metadata.get("privacy_level", "local_only")),
        evidence_ref=ref,
    )


def from_jsonl_line(line: str) -> WakeEvidence:
    return WakeEvidence.from_dict(json.loads(line))


def from_ocr_span(frame: dict[str, Any]) -> WakeEvidence:
    text = frame.get("text") or frame.get("ocr_text") or ""
    return WakeEvidence(
        id=_stable_id("ocr", [text, str(frame.get("window_id", "")), str(frame.get("bbox", ""))]),
        kind="ocr_span",
        raw_text=str(text),
        source="screen_memory",
        captured_at=_captured_at(frame),
        location={"window_id": frame.get("window_id"), "bbox": frame.get("bbox")},
        privacy_level="local_only",
        evidence_ref=None,
    )


def from_window_event(event: dict[str, Any]) -> WakeEvidence:
    return WakeEvidence(
        id=_stable_id("wev", [str(event.get("window_id", "")), str(event.get("window_title", "")), str(event.get("timestamp", ""))]),
        kind="window_event",
        raw_text=str(event.get("window_title", "")),
        source="fact_stream",
        captured_at=_captured_at(event),
        location={"window_id": event.get("window_id"), "file_path": event.get("process_name")},
        privacy_level="local_only",
        evidence_ref=None,
    )


def from_file_change(event: dict[str, Any]) -> WakeEvidence:
    raw_text = str(event.get("path", "")) + " " + str(event.get("change_type", ""))
    return WakeEvidence(
        id=_stable_id("fc", [str(event.get("path", "")), str(event.get("change_type", "")), str(event.get("timestamp", ""))]),
        kind="file_change",
        raw_text=raw_text.strip(),
        source="file_watcher",
        captured_at=_captured_at(event),
        location={"file_path": event.get("path")},
        privacy_level="can_embed",
        evidence_ref=None,
    )


def from_email(email: dict[str, Any]) -> WakeEvidence:
    return WakeEvidence(
        id=_stable_id("em", [str(email.get("from", "")), str(email.get("subject", "")), str(email.get("timestamp", ""))]),
        kind="email_message",
        raw_text=str(email.get("body", "")),
        source=str(email.get("source", "email")),
        captured_at=_captured_at(email),
        location={"window_id": email.get("from"), "file_path": email.get("subject")},
        privacy_level="can_embed",
        evidence_ref=None,
    )


def from_web_page(page: dict[str, Any]) -> WakeEvidence:
    return WakeEvidence(
        id=_stable_id("wp", [str(page.get("url", "")), str(page.get("title", "")), str(page.get("timestamp", ""))]),
        kind="web_page",
        raw_text=str(page.get("content", "")),
        source=str(page.get("url", "web")),
        captured_at=_captured_at(page),
        location={"window_id": page.get("url"), "file_path": page.get("title")},
        privacy_level="can_embed",
        evidence_ref=None,
    )
