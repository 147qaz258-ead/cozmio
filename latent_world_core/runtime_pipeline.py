from __future__ import annotations

import json
from dataclasses import asdict
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .config import WorldConfig
from .encoding import encode_activity_signal, inject_disturbance
from .event_detector import EventDetector
from .evidence import EvidenceStore
from .field import LatentWorld
from .signals import ActivitySignal
from .terrain_builder import TerrainBuilder


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def activity_from_raw(raw: dict[str, Any], ordinal: int = 0) -> ActivitySignal:
    signal_id = str(raw.get("signal_id") or f"runtime-signal-{ordinal:06d}")
    text = raw.get("text") or raw.get("ocr_text") or raw.get("raw_text_or_event_payload") or ""
    if not text and isinstance(raw.get("raw_payload"), dict):
        payload = raw["raw_payload"]
        text = payload.get("raw_text") or payload.get("text") or payload.get("window_title") or ""
    return ActivitySignal(
        signal_id=signal_id,
        timestamp=str(raw.get("timestamp") or now_iso()),
        source_type=str(raw.get("source_type") or "raw_activity"),
        source_ref=str(raw.get("source_ref") or signal_id),
        text=str(text),
        image_ref=raw.get("image_ref"),
        event_type=str(raw.get("event_type") or "activity"),
        app_name=str(raw.get("app_name") or ""),
        window_title=str(raw.get("window_title") or ""),
        time_gap_ms=raw.get("time_gap_ms"),
        metadata=dict(raw.get("metadata") or {}),
    )


class RuntimePipeline:
    def __init__(self, *, world_dir: Path, config: WorldConfig | None = None) -> None:
        self.world_dir = world_dir
        self.world_dir.mkdir(parents=True, exist_ok=True)
        self._clear_previous_artifacts()
        self.config = config or WorldConfig(cells=256, edges_per_cell=8, injection_width=8)
        self.world = LatentWorld(self.config)
        self.detector = EventDetector()
        self.builder = TerrainBuilder()
        self.evidence_store = EvidenceStore(world_dir / "evidence_store.jsonl")
        self.world.field.evidence_store = self.evidence_store

    def _clear_previous_artifacts(self) -> None:
        for name in ("terrain_packet.json", "terrain_packet.txt", "runtime_report.json", "evidence_store.jsonl"):
            path = self.world_dir / name
            if path.exists():
                path.unlink()

    def process_raw(self, raw: dict[str, Any], ordinal: int = 0) -> bool:
        signal = self.detector.detect(asdict(activity_from_raw(raw, ordinal)))
        if signal is None:
            return False
        ref = self.evidence_store.write(signal, raw_content=signal.text, screenshot_path=signal.image_ref)
        disturbance = encode_activity_signal(signal)
        result = inject_disturbance(self.world, disturbance)
        if not result.accepted:
            return False
        for cell in self.world.last_injected_indices.tolist():
            self.world.field.cell_evidence_map.attach(int(cell), ref.source_ref, 1.0)
        return True

    def tick(self, count: int = 1) -> None:
        for _ in range(max(1, count)):
            self.world.tick()

    def write_artifacts(self) -> dict[str, Any]:
        self.world_dir.mkdir(parents=True, exist_ok=True)
        packet = self.builder.build(self.world.field, self.world.field.cell_evidence_map, self.evidence_store)
        packet_json = self.world_dir / "terrain_packet.json"
        packet_text = self.world_dir / "terrain_packet.txt"
        report_path = self.world_dir / "runtime_report.json"
        llm_text = packet.to_llm_text()
        active = (self.world.field.A > self.config.noise_floor).nonzero(as_tuple=False).flatten().tolist()
        report = {
            "schema_version": "cozmio_latent_world_runtime_report_v1",
            "generated_at": now_iso(),
            "tick": self.world.t,
            "terrain_packet_path": str(packet_json),
            "terrain_text_path": str(packet_text),
            "terrain_bytes": len(llm_text.encode("utf-8")),
            "active_cells": len(active),
            "field_energy": float(self.world.field.E.sum().item()),
            "evidence_coverage": self.world.field.cell_evidence_map.coverage([int(cell) for cell in active]),
            "terrain_layer_counts": packet.layer_counts(),
            "terrain_layers_complete": packet.layers_complete(),
        }
        packet_json.write_text(json.dumps(packet.to_dict(), ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        packet_text.write_text(llm_text + "\n", encoding="utf-8")
        report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return report


def run_jsonl_once(*, queue_path: Path, world_dir: Path, ticks: int = 50, max_signals: int | None = None) -> dict[str, Any]:
    pipeline = RuntimePipeline(world_dir=world_dir)
    accepted = 0
    seen = 0
    if queue_path.exists():
        with queue_path.open("r", encoding="utf-8") as fh:
            for line in fh:
                if max_signals is not None and seen >= max_signals:
                    break
                stripped = line.strip()
                if not stripped:
                    continue
                seen += 1
                if pipeline.process_raw(json.loads(stripped), ordinal=seen):
                    accepted += 1
                pipeline.tick(1)
    pipeline.tick(ticks)
    report = pipeline.write_artifacts()
    report["signals_seen"] = seen
    report["signals_accepted"] = accepted
    (world_dir / "runtime_report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return report
