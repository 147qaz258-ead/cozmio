from __future__ import annotations

import json
import time
import traceback
import uuid
from datetime import datetime, timezone
from pathlib import Path
from typing import Any


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


class CrashRecorder:
    def __init__(self, out_dir: Path, run_id: str) -> None:
        self.out_dir = out_dir
        self.run_id = run_id
        self.started = time.perf_counter()
        self.snapshot_refs: list[str] = []
        self.disturbance_refs: list[str] = []
        self.last_field_summary: dict[str, Any] = {}

    def note_snapshot(self, ref: str) -> None:
        self.snapshot_refs.append(ref)
        self.snapshot_refs = self.snapshot_refs[-100:]

    def note_disturbance(self, ref: str) -> None:
        self.disturbance_refs.append(ref)
        self.disturbance_refs = self.disturbance_refs[-10:]

    def note_field_summary(self, summary: dict[str, Any]) -> None:
        self.last_field_summary = summary

    def write_crash(self, exc: BaseException, tick: int) -> Path:
        failure_id = f"crash-{uuid.uuid4().hex[:12]}"
        crash_root = self.out_dir / "crash_artifacts" / self.run_id
        crash_root.mkdir(parents=True, exist_ok=True)
        traceback_path = crash_root / "traceback.txt"
        traceback_path.write_text("".join(traceback.format_exception(exc)), encoding="utf-8")
        marker = {
            "marker_id": f"recovery-{uuid.uuid4().hex[:12]}",
            "run_id": self.run_id,
            "tick": tick,
            "created_at": now_iso(),
            "failure_id": failure_id,
            "marker_type": "recorded_after_crash",
        }
        marker_path = self.out_dir / "recovery_markers.jsonl"
        with marker_path.open("a", encoding="utf-8") as handle:
            json.dump(marker, handle, sort_keys=True)
            handle.write("\n")
        result = {
            "run_id": self.run_id,
            "failure_id": failure_id,
            "tick": tick,
            "created_at": now_iso(),
            "artifact_root": str(crash_root.as_posix()),
            "last_tick_snapshot_refs": list(self.snapshot_refs),
            "last_disturbance_refs": list(self.disturbance_refs),
            "field_summary": self.last_field_summary,
            "traceback_ref": str(traceback_path.as_posix()),
            "process_metrics": process_metrics(self.started),
            "recovery_marker_ref": str(marker_path.as_posix()),
            "restart_attempt_count": 0,
            "restart_limit": 3,
            "auto_restart_disabled": False,
        }
        result_path = crash_root / "result.json"
        result_path.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        return result_path


def process_metrics(started: float) -> dict[str, Any]:
    elapsed_ms = int((time.perf_counter() - started) * 1000.0)
    metrics: dict[str, Any] = {"elapsed_ms": elapsed_ms}
    try:
        import psutil  # type: ignore

        process = psutil.Process()
        metrics["rss_bytes"] = int(process.memory_info().rss)
    except Exception as exc:
        metrics["rss_bytes"] = None
        metrics["rss_unavailable"] = f"{type(exc).__name__}: {exc}"
    return metrics
