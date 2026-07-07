from __future__ import annotations

import json
from pathlib import Path
from typing import Any


def latest_raw_ocr_experiment_is_clean(output_dir: Path) -> tuple[bool, str]:
    summary_path = _latest_summary(output_dir)
    if summary_path is None:
        return True, "no wake experiment summary found"
    data = json.loads(summary_path.read_text(encoding="utf-8"))
    if data.get("source_kind") != "raw_ocr_export":
        return True, f"latest wake experiment is {data.get('source_kind')}"
    failures = []
    for field in (
        "sample_anchor_winner_count",
        "sample_evidence_ref_count",
        "keyword_reason_count",
        "non_null_surface_upgrade_count",
    ):
        if _as_int(data.get(field)) != 0:
            failures.append(f"{field}={data.get(field)}")
    quality_status = str(data.get("quality_status") or "")
    if quality_status.startswith("blocked"):
        failures.append(f"quality_status={quality_status}")
    if failures:
        return False, f"{summary_path}: " + ", ".join(failures)
    return True, f"{summary_path}: raw OCR contamination counts are zero"


def _latest_summary(output_dir: Path) -> Path | None:
    roots = [output_dir / "wake_experiments", output_dir]
    candidates: list[Path] = []
    for root in roots:
        if root.exists():
            candidates.extend(root.glob("*/experiment_summary.json"))
    if not candidates:
        return None
    return max(candidates, key=lambda path: path.stat().st_mtime)


def _as_int(value: Any) -> int:
    try:
        return int(value)
    except (TypeError, ValueError):
        return 0
