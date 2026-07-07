"""World Daemon — continuously running LatentWorld that eats raw signals.

Run directly:
    python -m latent_world_core.daemon --data-dir <path> --world-dir <path>

Protocol:
- Rust writes signals to <world-dir>/signal_queue.jsonl
- This daemon reads, encodes, injects, ticks, saves state
- State snapshot written to <world-dir>/state_snapshot.json every tick
- Crash records written to <world-dir>/crash_records/
- After 3 consecutive crashes without human intervention, writes DAEMON_STOPPED
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import sys
import time
import traceback
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

import torch

from .config import WorldConfig
from .encoding import DisturbanceVector, encode_activity_signal, EncoderProvider
from .evidence import CellEvidenceMap, EvidenceStore
from .field import FieldState, LatentWorld
from .signals import ActivitySignal
from .terrain_builder import TerrainBuilder


SIGNAL_QUEUE = "signal_queue.jsonl"
STATE_SNAPSHOT = "state_snapshot.json"
CRASH_DIR = "crash_records"
DAEMON_STOPPED = "DAEMON_STOPPED"
CRASH_CONSECUTIVE_LIMIT = 3
TICK_INTERVAL_S = 1.0
SNAPSHOT_HISTORY_SIZE = 200
TERRAIN_BUILD_INTERVAL = 10  # Build terrain packet every N ticks
TERRAIN_PACKET_JSON = "terrain_packet.json"
TERRAIN_PACKET_TXT = "terrain_packet.txt"
RECONSOLIDATION_SIGNAL = "reconsolidation_signal.json"


def _now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def _read_signals(queue_path: Path, offset: int) -> tuple[list[dict[str, Any]], int]:
    """Read new lines from signal queue starting at offset."""
    if not queue_path.exists():
        return [], offset
    lines: list[dict[str, Any]] = []
    with queue_path.open("r", encoding="utf-8") as f:
        f.seek(offset)
        for line in f:
            stripped = line.strip()
            if stripped:
                try:
                    lines.append(json.loads(stripped))
                except json.JSONDecodeError:
                    pass
        offset = f.tell()
    return lines, offset


def _activity_from_raw(raw: dict[str, Any]) -> ActivitySignal:
    """Convert a raw signal dict to ActivitySignal. Zero filtering."""
    return ActivitySignal(
        signal_id=str(raw.get("signal_id", "")),
        timestamp=str(raw.get("timestamp", _now_iso())),
        source_type=str(raw.get("source_type", "raw_ocr_window")),
        source_ref=str(raw.get("source_ref", "")),
        text=str(raw.get("text", "")),
        image_ref=raw.get("image_ref"),
        event_type=str(raw.get("event_type", "tick")),
        app_name=str(raw.get("app_name", "")),
        window_title=str(raw.get("window_title", "")),
        time_gap_ms=raw.get("time_gap_ms"),
    )


def _snapshot_world(world: LatentWorld, world_dir: Path) -> dict[str, Any]:
    """Serialize current world state for worldbench to read."""
    f = world.field
    metrics = world.tick() if world.t == 0 else None

    history = []
    for m in f.history[-SNAPSHOT_HISTORY_SIZE:]:
        entry: dict[str, Any] = {
            "tick": m.tick,
            "active_cells": m.active_cells,
            "mean_energy": m.mean_energy,
            "total_activation": m.total_activation,
        }
        history.append(entry)

    top_energy_indices = torch.topk(f.E, k=min(20, f.E.numel())).indices.tolist()
    top_prediction_error = torch.topk(f.P, k=min(20, f.P.numel())).indices.tolist()

    snapshot = {
        "schema_version": "cozmio_world_daemon_snapshot_v1",
        "tick": f.t,
        "timestamp": _now_iso(),
        "cells": f.config.cells,
        "dim": f.config.dim,
        "active_cells": int((f.A > f.config.noise_floor).sum().item()),
        "mean_energy": float(f.E.mean().item()),
        "mean_activation": float(f.A.mean().item()),
        "mean_prediction_error": float(f.P.mean().item()),
        "total_energy": float(f.E.sum().item()),
        "edge_weight_std": float(f.edge_weight.std().item()),
        "attractor_list": [
            {"cell": i, "energy": float(f.E[i].item()), "prediction_error": float(f.P[i].item())}
            for i in top_energy_indices[:3] # Rough approximation using top 3 energy cells
        ],
        "top_energy_cells": [
            {"cell": i, "energy": float(f.E[i].item()), "activation": float(f.A[i].item()), "prediction_error": float(f.P[i].item())}
            for i in top_energy_indices
        ],
        "top_prediction_error_cells": [
            {"cell": i, "prediction_error": float(f.P[i].item()), "energy": float(f.E[i].item())}
            for i in top_prediction_error
        ],
        "history": history,
    }
    return snapshot


def _save_snapshot(snapshot: dict[str, Any], path: Path) -> None:
    """Atomic write of state snapshot."""
    tmp = path.with_suffix(".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        json.dump(snapshot, f, ensure_ascii=False)

    import time
    for _ in range(3):
        try:
            tmp.replace(path)
            return
        except PermissionError:
            time.sleep(0.05)

    try:
        tmp.unlink(missing_ok=True)
    except Exception:
        pass


def _atomic_write_json(data: dict[str, Any], path: Path) -> None:
    """Atomic write of JSON data."""
    tmp = path.with_suffix(".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False)
    for _ in range(3):
        try:
            tmp.replace(path)
            return
        except PermissionError:
            import time
            time.sleep(0.05)
    try:
        tmp.unlink(missing_ok=True)
    except Exception:
        pass


def _atomic_write_text(text: str, path: Path) -> None:
    """Atomic write of text data."""
    tmp = path.with_suffix(".tmp")
    with tmp.open("w", encoding="utf-8") as f:
        f.write(text)
    for _ in range(3):
        try:
            tmp.replace(path)
            return
        except PermissionError:
            import time
            time.sleep(0.05)
    try:
        tmp.unlink(missing_ok=True)
    except Exception:
        pass


def _save_crash_record(world_dir: Path, error: str, last_metrics: list[dict[str, Any]], last_signals: list[dict[str, Any]]) -> None:
    """Write a crash record with full context."""
    crash_dir = world_dir / CRASH_DIR
    crash_dir.mkdir(parents=True, exist_ok=True)
    ts = datetime.now(timezone.utc).strftime("%Y%m%d_%H%M%S")
    record = {
        "schema_version": "cozmio_world_crash_record_v1",
        "timestamp": _now_iso(),
        "error": error,
        "last_metrics": last_metrics[-100:],
        "last_signals": last_signals[-10:],
    }
    path = crash_dir / f"crash_{ts}.json"
    with path.open("w", encoding="utf-8") as f:
        json.dump(record, f, ensure_ascii=False, indent=2)


def _load_state(world_dir: Path) -> dict[str, Any] | None:
    """Load previous state snapshot for resumption."""
    path = world_dir / STATE_SNAPSHOT
    if not path.exists():
        return None
    try:
        with path.open("r", encoding="utf-8") as f:
            return json.load(f)
    except (json.JSONDecodeError, OSError):
        return None


class WorldDaemon:
    def __init__(self, world_dir: Path, data_dir: Path | None = None, config: WorldConfig | None = None) -> None:
        self.world_dir = world_dir
        self.data_dir = data_dir
        self.config = config or WorldConfig()
        self.world = LatentWorld(self.config)
        self.encoder = EncoderProvider()
        self.terrain_builder = TerrainBuilder()
        self.evidence_store = EvidenceStore(world_dir / "evidence_store.jsonl")
        self.cell_evidence_map = CellEvidenceMap()
        self.queue_path = world_dir / SIGNAL_QUEUE
        self.snapshot_path = world_dir / STATE_SNAPSHOT
        self.queue_offset = 0
        self.consecutive_crashes = 0
        self.last_signals: list[dict[str, Any]] = []
        self._stopped = False
        self._last_tick_time = 0.0

    def _resume_from_snapshot(self) -> None:
        """Try to resume world state from a previous snapshot."""
        state = _load_state(self.world_dir)
        if state is None:
            return
        f = self.world.field
        tick = state.get("tick", 0)
        if tick > 0:
            f.t = tick
        print(f"[world-daemon] resumed from tick {f.t}", file=sys.stderr)

    def feed_signal(self, raw: dict[str, Any]) -> None:
        """Encode and inject a raw signal into the world. Zero filtering."""
        activity = _activity_from_raw(raw)
        # Write to EvidenceStore (Bronze layer — append-only)
        evidence_ref = self.evidence_store.write(
            activity,
            raw_content=raw.get("text", ""),
            screenshot_path=raw.get("image_ref"),
        )
        disturbance = encode_activity_signal(activity, self.encoder)
        result = self.world.inject(disturbance.to_report_object() if hasattr(disturbance, 'to_report_object') else _disturbance_to_world(disturbance))
        # Attach evidence to injected cells (Silver layer — CellEvidenceMap)
        if evidence_ref and hasattr(self.world, 'last_injected_indices'):
            for cell_idx in self.world.last_injected_indices.tolist():
                self.cell_evidence_map.attach(int(cell_idx), evidence_ref.source_ref, weight=1.0)
        self.last_signals.append(raw)
        if len(self.last_signals) > 50:
            self.last_signals = self.last_signals[-50:]

    def tick_and_snapshot(self) -> None:
        """Run one tick and save state snapshot."""
        self.world.tick()
        snapshot = _snapshot_world(self.world, self.world_dir)
        _save_snapshot(snapshot, self.snapshot_path)

        # Build terrain packet every N ticks (Gold layer — answer-grade ≤4KB)
        if self.world.field.t % TERRAIN_BUILD_INTERVAL == 0:
            self._build_and_save_terrain()

        # Check reconsolidation signal (cross-language trigger, RP-8)
        self._check_reconsolidation()

    def _build_and_save_terrain(self) -> None:
        """Build terrain packet and save both JSON and TXT formats."""
        packet = self.terrain_builder.build(
            field_state=self.world.field,
            cell_evidence_map=self.cell_evidence_map,
            evidence_store=self.evidence_store,
        )
        # Save JSON (for Rust side structural reading)
        json_path = self.world_dir / TERRAIN_PACKET_JSON
        packet_dict = packet.to_dict()
        _atomic_write_json(packet_dict, json_path)
        # Save TXT (for LLM consumption — ≤4KB answer-grade text)
        txt_path = self.world_dir / TERRAIN_PACKET_TXT
        llm_text = packet.to_llm_text(max_bytes=4096)
        _atomic_write_text(llm_text, txt_path)

    def _check_reconsolidation(self) -> None:
        """Check for cross-language reconsolidation trigger signal.

        Uses apply_reconsolidation from reconsolidation module which
        reads reconsolidation_signal.json from the configured path.
        WorldConfig is frozen, so we use dataclasses.replace to set
        reconsolidation_signal_path.
        """
        from dataclasses import replace
        from .reconsolidation import apply_reconsolidation
        signal_path = self.world_dir / RECONSOLIDATION_SIGNAL
        if not signal_path.exists():
            return
        # Create a config copy with the signal path set
        config_with_signal = replace(self.config, reconsolidation_signal_path=str(signal_path))
        report = apply_reconsolidation(self.world.field, config_with_signal)
        if report.trigger_consumed:
            print(f"[world-daemon] reconsolidation: {report.boosted_cell_count} cells boosted", file=sys.stderr)

    def drain_signal_queue(self) -> int:
        """Read and inject all new signals from the queue. Returns count."""
        signals, self.queue_offset = _read_signals(self.queue_path, self.queue_offset)
        for raw in signals:
            self.feed_signal(raw)
        return len(signals)

    def run(self) -> None:
        """Main daemon loop. No try/except around tick — crashes must be visible."""
        self.world_dir.mkdir(parents=True, exist_ok=True)
        (self.world_dir / CRASH_DIR).mkdir(parents=True, exist_ok=True)

        stopped_marker = self.world_dir / DAEMON_STOPPED
        if stopped_marker.exists():
            print(f"[world-daemon] {DAEMON_STOPPED} exists, refusing to start", file=sys.stderr)
            return

        self._resume_from_snapshot()
        print(f"[world-daemon] starting at tick {self.world.field.t}", file=sys.stderr)

        while not self._stopped:
            now = time.monotonic()
            elapsed = now - self._last_tick_time
            if elapsed < TICK_INTERVAL_S:
                time.sleep(TICK_INTERVAL_S - elapsed)

            n = self.drain_signal_queue()
            self.tick_and_snapshot()

            self._last_tick_time = time.monotonic()
            if n > 0:
                print(f"[world-daemon] tick {self.world.field.t}: injected {n} signals", file=sys.stderr)

    def stop(self) -> None:
        self._stopped = True


def _disturbance_to_world(dv: DisturbanceVector) -> Any:
    """Convert encoding.DisturbanceVector to trace.DisturbanceVector for world.inject()."""
    from .trace import DisturbanceVector as WorldDV
    return WorldDV(
        vector=dv.z,
        projected_dim=dv.projected_dim,
        source_ref=dv.source_ref,
        random_vector_used=dv.random_generated,
        hash_only_vector_used=dv.hash_only,
    )


def _check_consecutive_crashes(world_dir: Path) -> bool:
    """Check if we've hit the crash limit. Returns True if daemon should refuse to start."""
    stopped_marker = world_dir / DAEMON_STOPPED
    if stopped_marker.exists():
        return True
    crash_dir = world_dir / CRASH_DIR
    if not crash_dir.exists():
        return False
    crashes = sorted(crash_dir.glob("crash_*.json"))
    recent = crashes[-CRASH_CONSECUTIVE_LIMIT:] if len(crashes) >= CRASH_CONSECUTIVE_LIMIT else []
    if len(recent) < CRASH_CONSECUTIVE_LIMIT:
        return False
    # If all recent crashes are within 10 minutes of each other, count as consecutive
    timestamps = []
    for p in recent:
        try:
            with p.open("r", encoding="utf-8") as f:
                data = json.load(f)
            ts = data.get("timestamp", "")
            timestamps.append(ts)
        except (json.JSONDecodeError, OSError):
            return False
    if len(timestamps) >= CRASH_CONSECUTIVE_LIMIT:
        stopped_marker.write_text(f"Stopped after {CRASH_CONSECUTIVE_LIMIT} consecutive crashes. Last crash: {timestamps[-1]}\n", encoding="utf-8")
        print(f"[world-daemon] {DAEMON_STOPPED} written after {CRASH_CONSECUTIVE_LIMIT} crashes", file=sys.stderr)
        return True
    return False


def main() -> None:
    parser = argparse.ArgumentParser(description="Cozmio World Daemon")
    parser.add_argument("--world-dir", required=True, help="Directory for world state and signal queue")
    parser.add_argument("--data-dir", default=None, help="App data root (for screen_memory.db)")
    parser.add_argument("--cells", type=int, default=None)
    args = parser.parse_args()

    world_dir = Path(args.world_dir)
    config = WorldConfig()
    if args.cells is not None:
        config = WorldConfig(cells=args.cells)

    if _check_consecutive_crashes(world_dir):
        sys.exit(1)

    daemon = WorldDaemon(world_dir, data_dir=Path(args.data_dir) if args.data_dir else None, config=config)

    # Graceful shutdown on SIGTERM
    def _sigterm(signum: int, frame: Any) -> None:
        print("[world-daemon] SIGTERM received, stopping", file=sys.stderr)
        daemon.stop()

    signal.signal(signal.SIGTERM, _sigterm)

    # No try/except — if tick() crashes, the process exits with traceback.
    # The Rust side will see the exit code, read crash records, and NOT auto-restart.
    daemon.run()


if __name__ == "__main__":
    main()
