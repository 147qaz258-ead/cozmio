from __future__ import annotations

import json
from pathlib import Path

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.arena import ArenaSample, _map_event_kind, load_arena
from latent_world_core.wake_anchor import Anchor, LifecycleState, SourceKind


def build_replay_registry(samples_path: Path, evidence_path: Path) -> AnchorRegistry:
    """Build a sample-scoped registry for explicit Wake Arena replay."""
    samples = load_arena(samples_path)
    replay_event_ids = _replay_event_ids_by_sample(evidence_path)
    registry = AnchorRegistry()
    for sample in samples:
        for anchor in _anchors_from_sample(sample, replay_event_ids.get(sample.sample_id)):
            registry.register(anchor)
    return registry


def write_replay_evidence(samples_path: Path, output_dir: Path) -> Path:
    """Create deterministic replay evidence for Wake Arena replay mode."""
    output_dir.mkdir(parents=True, exist_ok=True)
    evidence_path = output_dir / "evidence_events.jsonl"
    samples = load_arena(samples_path)
    rows: list[str] = []
    for sample in samples:
        event = sample.event
        rows.append(
            json.dumps(
                {
                    "schema_version": "1",
                    "id": f"{sample.sample_id}:event",
                    "kind": _map_event_kind(str(event.get("kind", "user_input"))),
                    "raw_text": str(event.get("text", "")),
                    "source": str(event.get("source", "wake_arena_replay")),
                    "captured_at": str(event.get("captured_at", "2026-07-05T00:00:00+00:00")),
                    "privacy_level": str(event.get("privacy_level", "local_only")),
                    "location": {
                        "sample_id": sample.sample_id,
                        "sample_kind": event.get("kind", "user_input"),
                        "profile": "wake_arena_replay",
                    },
                },
                ensure_ascii=False,
            )
        )
    evidence_path.write_text("\n".join(rows) + "\n", encoding="utf-8")
    return evidence_path


def _replay_event_ids_by_sample(evidence_path: Path) -> dict[str, str]:
    mapping: dict[str, str] = {}
    if not evidence_path.exists():
        return mapping
    with evidence_path.open("r", encoding="utf-8") as fh:
        for line in fh:
            stripped = line.strip()
            if not stripped:
                continue
            record = json.loads(stripped)
            location = record.get("location")
            if not isinstance(location, dict):
                continue
            sample_id = location.get("sample_id")
            event_id = record.get("id")
            if sample_id and event_id:
                mapping[str(sample_id)] = str(event_id)
    return mapping


def _anchors_from_sample(sample: ArenaSample, replay_event_id: str | None) -> list[Anchor]:
    anchors: list[Anchor] = []
    for record in sample.anchors:
        if record.get("id") == "NULL":
            continue
        anchor_id = f"{sample.sample_id}:{record['id']}"
        evidence_refs = [replay_event_id] if replay_event_id else list(record.get("evidence_refs", []))
        anchors.append(
            Anchor(
                id=anchor_id,
                kind=str(record.get("kind", "project")),
                text=str(record["text"]),
                evidence_refs=evidence_refs,
                lifecycle_state=str(record.get("lifecycle_state", LifecycleState.ACTIVE.value)),
                source_kind=str(record.get("source_kind", SourceKind.CONVERSATION_DERIVED.value)),
                created_at=str(record.get("created_at", "2026-07-05T00:00:00+08:00")),
            )
        )
    return anchors
