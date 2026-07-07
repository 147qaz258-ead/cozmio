from __future__ import annotations

import argparse
import json
import sys
import tempfile
from datetime import datetime, timedelta, timezone
from pathlib import Path

from latent_world_core.runtime_pipeline import run_jsonl_once


def _write_queue(path: Path) -> None:
    base = datetime(2026, 6, 26, 12, 0, tzinfo=timezone.utc)
    rows = []
    for idx in range(12):
        rows.append(
            {
                "signal_id": f"artifact-{idx:02d}",
                "timestamp": (base + timedelta(minutes=idx)).isoformat(),
                "source_type": "screen_ocr",
                "source_ref": f"artifact-source-{idx:02d}",
                "app_name": "Codex" if idx % 2 == 0 else "Terminal",
                "window_title": "LatentWorld runtime artifact",
                "text": f"runtime artifact signal {idx} terrain evidence packet verification",
                "event_type": "window_activity",
            }
        )
    path.write_text("\n".join(json.dumps(row) for row in rows) + "\n", encoding="utf-8")


def run_smoke() -> dict[str, object]:
    with tempfile.TemporaryDirectory() as tmpdir:
        root = Path(tmpdir)
        queue = root / "signal_queue.jsonl"
        world_dir = root / "world"
        _write_queue(queue)
        report = run_jsonl_once(queue_path=queue, world_dir=world_dir, ticks=50)
        packet = json.loads((world_dir / "terrain_packet.json").read_text(encoding="utf-8"))
        packet_exists = (world_dir / "terrain_packet.json").exists()
        text_exists = (world_dir / "terrain_packet.txt").exists()
        evidence_exists = (world_dir / "evidence_store.jsonl").exists()
        packet_layer_counts = {
            "current_focus": len(packet.get("current_focus") or []),
            "detected_patterns": len(packet.get("detected_patterns") or []),
            "predictions_errors": len(packet.get("predictions_errors") or []),
        }
        report.update(
            {
                "packet_exists": packet_exists,
                "text_exists": text_exists,
                "evidence_exists": evidence_exists,
                "packet_layer_counts": packet_layer_counts,
                "passed": (
                    report["signals_seen"] == 12
                    and report["signals_accepted"] >= 6
                    and report["terrain_layers_complete"]
                    and all(count > 0 for count in packet_layer_counts.values())
                    and report["terrain_bytes"] <= 4096
                    and report["evidence_coverage"] >= 0.95
                    and packet_exists
                    and text_exists
                    and evidence_exists
                ),
            }
        )
        return report


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--smoke", action="store_true")
    args = parser.parse_args()
    if not args.smoke:
        parser.error("--smoke is required")
    report = run_smoke()
    print(json.dumps(report, indent=2))
    if not report["passed"]:
        sys.exit(1)


if __name__ == "__main__":
    main()
