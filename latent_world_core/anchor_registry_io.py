from __future__ import annotations

import json
from pathlib import Path
from typing import Any, Mapping

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.wake_anchor import Anchor


RAW_OCR_SOURCE_KIND = "raw_ocr_export"


def load_anchor_registry(path: Path | None, *, source_kind: str) -> AnchorRegistry:
    """Load real anchors for a source path, or return an empty registry."""
    if path is None:
        return AnchorRegistry()
    if not path.exists():
        raise FileNotFoundError(f"anchor registry not found: {path}")
    records = _load_anchor_records(path)
    registry = AnchorRegistry()
    for record in records:
        anchor = Anchor.from_dict(record)
        if source_kind == RAW_OCR_SOURCE_KIND:
            _reject_sample_anchor(anchor)
        registry.register(anchor)
    return registry


def _load_anchor_records(path: Path) -> list[Mapping[str, Any]]:
    if path.suffix.lower() == ".jsonl":
        records: list[Mapping[str, Any]] = []
        with path.open("r", encoding="utf-8") as fh:
            for line in fh:
                stripped = line.strip()
                if stripped:
                    records.append(json.loads(stripped))
        return records

    data = json.loads(path.read_text(encoding="utf-8"))
    if isinstance(data, list):
        return data
    if isinstance(data, Mapping) and isinstance(data.get("anchors"), list):
        return data["anchors"]
    raise ValueError(f"unsupported anchor registry format: {path}")


def _reject_sample_anchor(anchor: Anchor) -> None:
    if _is_wake_arena_ref(anchor.id):
        raise ValueError(f"raw OCR registry cannot contain Wake Arena anchor id: {anchor.id}")
    for ref in anchor.evidence_refs:
        if _is_wake_arena_ref(ref):
            raise ValueError(f"raw OCR registry cannot contain Wake Arena evidence ref: {ref}")


def _is_wake_arena_ref(value: str) -> bool:
    return value.startswith("wa_")
