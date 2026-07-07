"""Unified entry point for converting raw data sources into Evidence objects.

Routes by ``kind`` to the appropriate conversion function defined in
``evidence_ext``.  Downstream consumer of ``latent_world_core/adapters/``
-- does not replace them.
"""
from __future__ import annotations

import json
from typing import Any, Callable

from latent_world_core.wake_evidence import Evidence

from latent_world_core.evidence_ext import (
    from_ocr_span,
    from_window_event,
    from_file_change,
    from_email,
    from_web_page,
)

# Route mapping: kind -> conversion function
KIND_TO_CONVERTER: dict[str, Callable[[dict[str, Any]], Evidence]] = {
    "ocr_span": from_ocr_span,
    "window_event": from_window_event,
    "file_change": from_file_change,
    "email_message": from_email,
    "web_page": from_web_page,
}


class EvidenceIntake:
    """Unified entry point for converting raw data sources into Evidence objects."""

    def convert(self, kind: str, data: dict[str, Any]) -> Evidence:
        """Convert a raw data dict into an Evidence using the kind-specific converter.

        Raises:
            ValueError: if ``kind`` is not a recognised evidence kind.
        """
        converter = KIND_TO_CONVERTER.get(kind)
        if converter is None:
            raise ValueError(f"unsupported evidence kind: {kind}")
        return converter(data)

    @staticmethod
    def from_jsonl_line(line: str) -> Evidence:
        """Read one JSONL line (as written by Rust/Tauri) and return an Evidence.

        The line must conform to the ``evidence_event.json`` contract.
        """
        record = json.loads(line)
        if _is_canonical_evidence_record(record):
            return Evidence(
                id=str(record["id"]),
                kind=str(record["kind"]),
                raw_text=str(record["raw_text"]),
                source=str(record["source"]),
                captured_at=str(record["captured_at"]),
                location=dict(record["location"]) if isinstance(record.get("location"), dict) else {},
                privacy_level=str(record["privacy_level"]),
            )

        kind = str(record.get("kind", ""))
        converter = KIND_TO_CONVERTER.get(kind)
        if converter is None:
            # Fallback: build Evidence directly from the record fields
            return Evidence(
                id=str(record["id"]),
                kind=kind,
                raw_text=str(record["raw_text"]),
                source=str(record["source"]),
                captured_at=str(record["captured_at"]),
                location=dict(record["location"]) if isinstance(record.get("location"), dict) else {},
                privacy_level=str(record.get("privacy_level", "local_only")),
            )
        return converter(record)


def _is_canonical_evidence_record(record: dict[str, Any]) -> bool:
    """Return True when a JSONL row already has normalized Evidence fields."""
    return all(
        key in record
        for key in ("id", "kind", "raw_text", "source", "captured_at", "location", "privacy_level")
    )
