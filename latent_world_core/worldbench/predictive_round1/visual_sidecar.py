from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
from typing import Any

from .canonical import file_sha256, normalize_path_ref, safe_int, sha256_json
from .schema import VISUAL_SIDECAR_SCHEMA_VERSION, iter_jsonl, write_json


try:
    from PIL import Image, ImageFilter, ImageStat
except Exception:  # pragma: no cover - exercised only when Pillow is absent.
    Image = None
    ImageFilter = None
    ImageStat = None


def brightness_bucket(mean_rgb: list[float]) -> str:
    if not mean_rgb:
        return "unknown"
    brightness = sum(mean_rgb[:3]) / 3.0
    if brightness < 64:
        return "dark"
    if brightness < 160:
        return "mid"
    return "bright"


def edge_density(image: Any) -> float:
    if ImageFilter is None or ImageStat is None:
        return 0.0
    gray = image.convert("L").resize((64, 64))
    edges = gray.filter(ImageFilter.FIND_EDGES)
    stat = ImageStat.Stat(edges)
    mean = stat.mean[0] if stat.mean else 0.0
    return round(min(max(mean / 255.0, 0.0), 1.0), 8)


def image_descriptor(path: Path) -> dict[str, Any]:
    stat = path.stat()
    descriptor: dict[str, Any] = {
        "image_hash": file_sha256(path),
        "file_size_bytes": stat.st_size,
        "width": 0,
        "height": 0,
        "mean_rgb": [],
        "std_rgb": [],
        "edge_density": 0.0,
        "brightness_bucket": "unknown",
        "descriptor_status": "not_computed",
    }
    if Image is None:
        descriptor["descriptor_status"] = "pillow_unavailable"
        return descriptor
    try:
        with Image.open(path) as image:
            rgb = image.convert("RGB")
            descriptor["width"], descriptor["height"] = rgb.size
            sample = rgb.resize((64, 64))
            stat_rgb = ImageStat.Stat(sample)
            mean = [round(float(value), 6) for value in stat_rgb.mean[:3]]
            std = [round(float(value), 6) for value in stat_rgb.stddev[:3]]
            descriptor["mean_rgb"] = mean
            descriptor["std_rgb"] = std
            descriptor["edge_density"] = edge_density(sample)
            descriptor["brightness_bucket"] = brightness_bucket(mean)
            descriptor["descriptor_status"] = "computed"
    except Exception as exc:
        descriptor["descriptor_status"] = f"image_open_failed:{type(exc).__name__}"
    return descriptor


def resolve_visual(data_root: Path, visual_ref: str) -> Path | None:
    if not visual_ref:
        return None
    path = Path(visual_ref)
    if path.is_absolute():
        return path if path.exists() else None
    candidate = data_root / visual_ref
    if candidate.exists():
        return candidate
    return None


def build_sidecars(data_root: Path, dataset: Path, out_path: Path) -> dict[str, Any]:
    sidecars: list[dict[str, Any]] = []
    seen: set[str] = set()
    transition_count = 0
    visual_ref_count = 0
    for record in iter_jsonl(dataset):
        transition_count += 1
        frame = record.get("observation_t", {}).get("frame_ref", {})
        visual_ref = str(frame.get("visual_ref") or "")
        if not visual_ref:
            continue
        visual_ref_count += 1
        if visual_ref in seen:
            continue
        seen.add(visual_ref)
        path = resolve_visual(data_root, visual_ref)
        if path is None:
            descriptor = {
                "image_hash": str(frame.get("visual_hash") or sha256_json({"missing": visual_ref})),
                "file_size_bytes": 0,
                "width": 0,
                "height": 0,
                "mean_rgb": [],
                "std_rgb": [],
                "edge_density": 0.0,
                "brightness_bucket": "unknown",
                "descriptor_status": "missing_file",
            }
            source_path = visual_ref
        else:
            descriptor = image_descriptor(path)
            source_path = normalize_path_ref(path, data_root)
        sidecars.append(
            {
                "schema_version": VISUAL_SIDECAR_SCHEMA_VERSION,
                "visual_ref": visual_ref,
                "source_path": source_path,
                "visual_hash": descriptor["image_hash"],
                "visual_feature_ref": f"visual:{sha256_json({'visual_ref': visual_ref})[-16:]}",
                "visual_feature_method": "low_cost_pillow_descriptor_v1",
                "visual_encoder_used": False,
                "descriptor": descriptor,
            }
        )
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with out_path.open("w", encoding="utf-8") as handle:
        for sidecar in sidecars:
            json.dump(sidecar, handle, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
            handle.write("\n")
    summary = {
        "schema_version": "cozmio_predictive_round1_visual_sidecar_summary_v1",
        "transition_count": transition_count,
        "visual_ref_count": visual_ref_count,
        "unique_visual_ref_count": len(sidecars),
        "visual_encoder_used": False,
        "visual_feature_method": "low_cost_pillow_descriptor_v1",
        "sidecar_ref": out_path.as_posix(),
        "descriptor_status_counts": {},
    }
    counts: dict[str, int] = {}
    for sidecar in sidecars:
        status = str(sidecar.get("descriptor", {}).get("descriptor_status", "unknown"))
        counts[status] = counts.get(status, 0) + 1
    summary["descriptor_status_counts"] = counts
    write_json(out_path.parent / "visual_sidecar_summary.json", summary)
    return summary


def main() -> None:
    parser = argparse.ArgumentParser(description="Build Predictive Round 1 visual sidecars")
    parser.add_argument("--data-root", type=Path, required=True)
    parser.add_argument("--dataset", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    summary = build_sidecars(args.data_root, args.dataset, args.out)
    print(f"visual_sidecars={args.out}")
    print(f"visual_ref_count={summary['visual_ref_count']}")
    print(f"unique_visual_ref_count={summary['unique_visual_ref_count']}")
    print(f"descriptor_status_counts={json.dumps(summary['descriptor_status_counts'], sort_keys=True)}")


if __name__ == "__main__":
    main()
