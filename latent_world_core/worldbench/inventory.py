from __future__ import annotations

import argparse
import hashlib
import json
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


FLYWHEEL_FILES = [
    "claude-progress.txt",
    "feature_list.json",
    "verification/last_result.json",
]

VERIFICATION_FILES = [
    "verification/raw_text_export.jsonl",
    "verification/batch_inject_report.json",
    "verification/activity_terrain_packet.json",
    "verification/rollout_thinker_report.json",
    "verification/long_run_report.json",
    "verification/prediction_error_report.json",
    "verification/pressure_report.json",
    "verification/cozmio_live_workbench.png",
    "verification/cozmio_live_workbench_topmost.png",
]


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def file_record(repo_root: Path, rel_path: str, group: str, artifact_type: str) -> dict[str, Any]:
    path = repo_root / rel_path
    exists = path.exists()
    record: dict[str, Any] = {
        "path": rel_path.replace("\\", "/"),
        "group": group,
        "artifact_type": artifact_type,
        "exists": exists,
    }
    if not exists or not path.is_file():
        record.update({"size_bytes": 0, "mtime_utc": "", "sha256": ""})
        return record
    stat = path.stat()
    record.update(
        {
            "size_bytes": stat.st_size,
            "mtime_utc": datetime.fromtimestamp(stat.st_mtime, timezone.utc).isoformat(),
            "sha256": sha256_file(path),
        }
    )
    return record


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def classify(rel_path: str) -> tuple[str, str]:
    if rel_path in FLYWHEEL_FILES:
        return "flywheel", "flywheel_state"
    suffix = Path(rel_path).suffix.lower()
    if rel_path.endswith("raw_text_export.jsonl"):
        return "existing_verification", "raw_input"
    if suffix in {".png", ".jpg", ".jpeg", ".webp"}:
        return "existing_verification", "screenshot"
    if "terrain" in rel_path or "world" in rel_path:
        return "existing_verification", "world_output"
    return "existing_verification", "evidence_report"


def build_inventory(repo_root: Path) -> dict[str, Any]:
    repo_root = repo_root.resolve()
    paths = list(dict.fromkeys(FLYWHEEL_FILES + VERIFICATION_FILES))
    files = []
    for rel_path in paths:
        group, artifact_type = classify(rel_path)
        files.append(file_record(repo_root, rel_path, group, artifact_type))
    existing = [item for item in files if item["exists"]]
    latest = max((item.get("mtime_utc", "") for item in existing), default="")
    return {
        "created_at": now_iso(),
        "repo_root": str(repo_root),
        "latest_mtime_utc": latest,
        "file_count": len(files),
        "existing_file_count": len(existing),
        "files": files,
    }


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True, ensure_ascii=False)
        handle.write("\n")


def main() -> None:
    parser = argparse.ArgumentParser(description="Inventory Worldbench seed artifacts")
    parser.add_argument("--repo-root", type=Path, default=Path("."))
    parser.add_argument("--out", type=Path, default=Path("verification/worldbench/inventory.json"))
    args = parser.parse_args()
    inventory = build_inventory(args.repo_root)
    write_json(args.out, inventory)
    print(f"inventory_out={args.out}")
    print(f"existing_file_count={inventory['existing_file_count']}")


if __name__ == "__main__":
    main()
