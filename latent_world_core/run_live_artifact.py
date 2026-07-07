from __future__ import annotations

import argparse
import json
from pathlib import Path

from .runtime_pipeline import run_jsonl_once


def main() -> None:
    parser = argparse.ArgumentParser(description="Build a LatentWorld terrain artifact from raw JSONL signals.")
    parser.add_argument("--queue", required=True, type=Path, help="Input JSONL raw signal queue")
    parser.add_argument("--world-dir", required=True, type=Path, help="Output directory for terrain artifacts")
    parser.add_argument("--ticks", type=int, default=50)
    parser.add_argument("--max-signals", type=int, default=None)
    args = parser.parse_args()

    report = run_jsonl_once(queue_path=args.queue, world_dir=args.world_dir, ticks=args.ticks, max_signals=args.max_signals)
    print(json.dumps(report, ensure_ascii=False, indent=2))
    if not (
        report.get("signals_accepted", 0) > 0
        and report.get("terrain_layers_complete")
        and all(count > 0 for count in (report.get("terrain_layer_counts") or {}).values())
        and report.get("terrain_bytes", 999999) <= 4096
        and report.get("evidence_coverage", 0.0) >= 0.95
    ):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
