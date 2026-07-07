from __future__ import annotations

import argparse
from pathlib import Path
from typing import Any

from latent_world_core.worldbench.predictive_round1.inventory import build_inventory as build_round1_inventory

from .schema import write_json


INVENTORY_VERSION = "cozmio_worldbench_round2_source_inventory_v1"


def build_inventory(data_root: Path) -> dict[str, Any]:
    base = build_round1_inventory(data_root)
    coverage = dict(base.get("coverage_report", {}))
    coverage.update(
        {
            "schema_version": "cozmio_worldbench_round2_source_coverage_v1",
            "retention_policy": "no_filtering_blank_ocr_visual_only_repeated_or_high_volume_rows",
        }
    )
    return {
        "schema_version": INVENTORY_VERSION,
        "generated_at": base.get("generated_at", ""),
        "data_root": str(data_root),
        "resources": base.get("resources", {}),
        "coverage_report": coverage,
        "projection_freshness": base.get("projection_freshness", {}),
        "lab_only": True,
    }


def write_inventory_outputs(data_root: Path, out_dir: Path) -> dict[str, Any]:
    inventory = build_inventory(data_root)
    out_dir.mkdir(parents=True, exist_ok=True)
    write_json(out_dir / "source_inventory.json", inventory)
    write_json(out_dir / "coverage_report.json", inventory["coverage_report"])
    write_json(out_dir / "projection_freshness.json", inventory["projection_freshness"])
    return inventory


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Round 2 source inventory")
    parser.add_argument("--data-root", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    inventory = write_inventory_outputs(args.data_root, args.out)
    coverage = inventory["coverage_report"]
    print(f"source_inventory={args.out / 'source_inventory.json'}")
    print(f"screen_frames={coverage.get('screen_frames', 0)}")
    print(f"visual_files={coverage.get('visual_files', 0)}")


if __name__ == "__main__":
    main()
