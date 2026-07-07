from __future__ import annotations

import argparse
import json
import sys
import tempfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

from latent_world_core.config import WorldConfig
from latent_world_core.encoding import encode_activity_signal, inject_disturbance
from latent_world_core.event_detector import EventDetector
from latent_world_core.evidence import EvidenceStore
from latent_world_core.field import LatentWorld
from latent_world_core.terrain_builder import TerrainBuilder


def _raw_signals() -> list[dict[str, object]]:
    base = datetime(2026, 6, 26, 12, 0, tzinfo=timezone.utc)
    apps = [
        ("Codex", "LatentWorld plan", "editing RP-{i} implementation details evidence bridge"),
        ("Browser", "Worldbench report", "inspecting prediction error chart and field energy"),
        ("Terminal", "Probe runner", "running validation command for terrain evidence packet"),
    ]
    rows = []
    for idx in range(20):
        app, title, template = apps[idx % len(apps)]
        rows.append(
            {
                "app_name": app,
                "window_title": title,
                "text": template.format(i=idx),
                "timestamp": (base + timedelta(minutes=idx * 3)).isoformat(),
                "source_type": "screen_ocr",
                "source_ref": f"e2e-signal-{idx:02d}",
                "event_type": "window_activity",
            }
        )
    return rows


def run_smoke() -> dict[str, object]:
    config = WorldConfig(cells=128, edges_per_cell=4, injection_width=3, target_total_energy=14.0)
    world = LatentWorld(config)
    detector = EventDetector()
    builder = TerrainBuilder()

    with tempfile.TemporaryDirectory() as tmpdir:
        evidence_store = EvidenceStore(Path(tmpdir) / "evidence_store.jsonl")
        world.field.evidence_store = evidence_store
        event_count = 0
        injected_count = 0

        for raw in _raw_signals():
            signal = detector.detect(raw)
            if signal is None:
                continue
            event_count += 1
            ref = evidence_store.write(signal, raw_content=signal.text)
            disturbance = encode_activity_signal(signal)
            result = inject_disturbance(world, disturbance)
            if result.accepted:
                injected_count += 1
                for cell in world.last_injected_indices.tolist():
                    world.field.cell_evidence_map.attach(int(cell), ref.source_ref, 1.0)
            run_tick_count = 2
            for _ in range(run_tick_count):
                world.tick()

        first_error = None
        for metric in world.field.history[:10]:
            first_error = metric.mean_energy if first_error is None else first_error
        for _ in range(50):
            world.tick()
        packet = builder.build(world.field, world.field.cell_evidence_map, evidence_store)
        llm_text = packet.to_llm_text()
        active_cells = (world.field.A > config.noise_floor).nonzero(as_tuple=False).flatten().tolist()
        evidence_coverage = world.field.cell_evidence_map.coverage([int(cell) for cell in active_cells])
        terrain_layers_complete = bool(packet.current_focus) and packet.evidence_coverage > 0.0
        terrain_bytes = len(llm_text.encode("utf-8"))
        final_error_proxy = float(world.field.P.mean().item())
        initial_error_proxy = max(float(world.field.history[0].mean_energy), 1.0e-9) if world.field.history else 1.0
        prediction_accuracy = 1.0 - min(1.0, final_error_proxy / initial_error_proxy)

        report = {
            "scenario": "e2e_smoke",
            "event_count": event_count,
            "injected_count": injected_count,
            "terrain_layers_complete": terrain_layers_complete,
            "evidence_coverage": evidence_coverage,
            "terrain_bytes": terrain_bytes,
            "field_energy": float(world.field.E.sum().item()),
            "prediction_accuracy": prediction_accuracy,
            "passed": (
                event_count >= 10
                and injected_count == event_count
                and terrain_layers_complete
                and evidence_coverage >= 0.95
                and terrain_bytes <= 4096
                and prediction_accuracy >= 0.50
            ),
        }
        return report


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--smoke", action="store_true")
    parser.add_argument("--scenario", choices=["full_pipeline"])
    args = parser.parse_args()
    if not args.smoke and args.scenario != "full_pipeline":
        parser.error("--smoke is required")
    report = run_smoke()
    print(json.dumps(report, indent=2))
    if not report["passed"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
