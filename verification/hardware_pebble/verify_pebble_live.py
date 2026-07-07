#!/usr/bin/env python3
"""Probe a live Pebble D1 HTTP endpoint and write hardware evidence.

This verifier is intentionally HTTP-only. It proves that the ESP32 exposes the
same contract that the desktop bridge consumes; the Tauri sync command remains
the desktop-side importer.
"""

from __future__ import annotations

import argparse
import binascii
import hashlib
import json
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Any
from urllib.error import HTTPError, URLError
from urllib.parse import quote
from urllib.request import Request, urlopen


RECORDING_STATUS_FIELDS = [
    "recording_state", "audio_active", "sample_rate", "bits", "channels",
    "audio_chunk_count", "audio_bytes_total", "last_audio_error",
]

RECORDING_EVENT_TYPES = {
    "recording_start_requested",
    "recording_started",
    "recording_stop_requested",
    "recording_stopped",
    "recording_blocked",
    "recording_failed",
    "audio_input_started",
    "audio_input_stopped",
    "audio_chunk_opened",
    "audio_chunk_closed",
    "audio_write_error",
}

REQUIRED_RECORDING_EVENTS = {
    "session_started",
    "recording_started",
    "audio_input_started",
    "audio_chunk_opened",
    "audio_chunk_closed",
}

REQUIRED_AUDIO_CHUNK_FIELDS = [
    "file",
    "start_ts_ms",
    "end_ts_ms",
    "sample_rate",
    "bits",
    "channels",
    "byte_size",
    "crc32",
]


class Probe:
    def __init__(self) -> None:
        self.checks: list[dict[str, Any]] = []

    def add(
        self,
        name: str,
        status: str,
        details: str,
        artifact: str | None = None,
    ) -> None:
        item: dict[str, Any] = {
            "name": name,
            "status": status,
            "details": details,
        }
        if artifact:
            item["artifact"] = artifact
        self.checks.append(item)

    @property
    def has_failures(self) -> bool:
        return any(check["status"] == "FAIL" for check in self.checks)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Probe Pebble D1 /status, /sessions, events, and audio endpoints."
    )
    parser.add_argument("--base-url", default="http://192.168.4.1")
    parser.add_argument("--out-dir", default="verification/hardware_pebble/live")
    parser.add_argument("--session-id", default="")
    parser.add_argument("--timeout-sec", type=float, default=5.0)
    parser.add_argument("--max-chunks", type=int, default=2)
    parser.add_argument("--allow-legacy-status", action="store_true")
    parser.add_argument("--require-audio-evidence", action="store_true")
    parser.add_argument("--require-recording-events", action="store_true")
    parser.add_argument("--skip-chunk-download", action="store_true")
    return parser.parse_args()


def normalize_base_url(value: str) -> str:
    value = value.strip().rstrip("/")
    if not value:
        value = "http://192.168.4.1"
    if value.startswith("http://") or value.startswith("https://"):
        return value
    return f"http://{value}"


def safe_name(value: str) -> str:
    return "".join(ch if ch.isalnum() or ch in "._-" else "_" for ch in value) or "unknown"


def write_json(path: Path, payload: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, indent=2, sort_keys=True), encoding="utf-8")


def fetch_json(
    probe: Probe,
    base_url: str,
    endpoint: str,
    out_path: Path,
    timeout_sec: float,
    required: bool = True,
) -> Any | None:
    url = f"{base_url}{endpoint}"
    request = Request(url, headers={"Accept": "application/json"})
    try:
        with urlopen(request, timeout=timeout_sec) as response:
            body = response.read()
            payload = json.loads(body.decode("utf-8"))
    except HTTPError as err:
        status = "FAIL" if required else "WARN"
        probe.add(endpoint, status, f"HTTP {err.code}: {err.reason}")
        return None
    except (URLError, TimeoutError, json.JSONDecodeError, OSError) as err:
        status = "FAIL" if required else "WARN"
        probe.add(endpoint, status, str(err))
        return None

    write_json(out_path, payload)
    probe.add(endpoint, "PASS", f"fetched {url}", str(out_path))
    return payload


def fetch_binary(
    probe: Probe,
    base_url: str,
    endpoint: str,
    out_path: Path,
    timeout_sec: float,
    expected_bytes: int | None,
    expected_crc32: str | None,
) -> int | None:
    url = f"{base_url}{endpoint}"
    request = Request(url, headers={"Accept": "application/octet-stream"})
    try:
        with urlopen(request, timeout=timeout_sec) as response:
            body = response.read()
    except HTTPError as err:
        probe.add(endpoint, "FAIL", f"HTTP {err.code}: {err.reason}")
        return None
    except (URLError, TimeoutError, OSError) as err:
        probe.add(endpoint, "FAIL", str(err))
        return None

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(body)
    digest = hashlib.sha256(body).hexdigest()
    actual_crc32 = f"{binascii.crc32(body) & 0xFFFFFFFF:08x}"
    details = f"{len(body)} bytes sha256={digest[:16]} crc32={actual_crc32}"
    if expected_bytes is not None and len(body) != expected_bytes:
        probe.add(
            endpoint,
            "FAIL",
            f"{details}; expected {expected_bytes} bytes from manifest",
            str(out_path),
        )
        return len(body)
    if expected_crc32 and actual_crc32.lower() != expected_crc32.strip().lower():
        probe.add(
            endpoint,
            "FAIL",
            f"{details}; expected crc32={expected_crc32} from manifest",
            str(out_path),
        )
        return len(body)

    probe.add(endpoint, "PASS", details, str(out_path))
    return len(body)


def unwrap_items(payload: Any, keys: list[str]) -> list[dict[str, Any]]:
    if isinstance(payload, list):
        return [item for item in payload if isinstance(item, dict)]
    if not isinstance(payload, dict):
        return []
    for key in keys:
        items = payload.get(key)
        if isinstance(items, list):
            return [item for item in items if isinstance(item, dict)]
    return []


def validate_status(probe: Probe, status: Any, allow_legacy: bool) -> None:
    if not isinstance(status, dict):
        probe.add("status_shape", "FAIL", "/status did not return a JSON object")
        return

    identity_missing = [
        field for field in ["device_id", "session_id"] if not str(status.get(field, "")).strip()
    ]
    if identity_missing:
        probe.add("status_identity", "FAIL", f"missing required fields: {', '.join(identity_missing)}")
    else:
        probe.add("status_identity", "PASS", f"device={status.get('device_id')} session={status.get('session_id')}")

    missing_recording = [
        field for field in RECORDING_STATUS_FIELDS if field not in status
    ]
    if missing_recording:
        probe.add("status_recording_fields", "WARN" if allow_legacy else "FAIL", f"missing current firmware fields: {', '.join(missing_recording)}")
    else:
        probe.add("status_recording_fields", "PASS", "recording/audio status fields are present")

    if status.get("last_audio_error"):
        probe.add("status_last_audio_error", "FAIL", f"last_audio_error={status.get('last_audio_error')}")
    else:
        probe.add("status_last_audio_error", "PASS", "no audio error reported")


def validate_selftest(probe: Probe, selftest: Any, require_audio_evidence: bool) -> None:
    if not isinstance(selftest, dict):
        probe.add("selftest_shape", "FAIL", "/selftest did not return a JSON object")
        return

    if selftest.get("storage_write_probe") is True:
        probe.add("selftest_storage_write_probe", "PASS", "SD write probe succeeded")
    else:
        probe.add("selftest_storage_write_probe", "FAIL", "storage_write_probe was not true")

    audio = selftest.get("audio_readback")
    if isinstance(audio, dict):
        manifest_ok = audio.get("manifest_readable") is True
        last_chunk_ok = audio.get("last_chunk_readable") is True
        chunk_count = audio.get("chunk_count")
        if manifest_ok:
            probe.add("selftest_audio_manifest_readable", "PASS", "manifest can be opened")
        else:
            probe.add(
                "selftest_audio_manifest_readable",
                "FAIL" if require_audio_evidence else "WARN",
                "manifest_readable was not true",
            )
        if not require_audio_evidence or not isinstance(chunk_count, int) or chunk_count == 0:
            probe.add("selftest_audio_last_chunk_readable", "PASS", "last chunk read-back not required for empty audio")
        elif last_chunk_ok:
            probe.add("selftest_audio_last_chunk_readable", "PASS", "latest chunk can be opened")
        else:
            probe.add("selftest_audio_last_chunk_readable", "FAIL", "last_chunk_readable was not true")
    else:
        probe.add("selftest_audio_readback_shape", "FAIL", "audio_readback object is missing")

    i2s = selftest.get("i2s_probe")
    if isinstance(i2s, dict):
        available = i2s.get("available") is True
        readable = i2s.get("readable") is True
        skipped = i2s.get("skipped") is True
        if available and (readable or skipped):
            detail = "i2s probe skipped safely" if skipped else "i2s probe read samples"
            probe.add("selftest_i2s_probe", "PASS", detail)
        else:
            probe.add("selftest_i2s_probe", "FAIL", f"i2s_probe unavailable/unreadable: {i2s.get('error', '')}")
    else:
        probe.add("selftest_i2s_probe_shape", "FAIL", "i2s_probe object is missing")


def validate_audio_manifest_chunks(
    probe: Probe,
    chunks: list[dict[str, Any]],
    require_audio_evidence: bool,
) -> None:
    if not chunks:
        return

    failures: list[str] = []
    for index, chunk in enumerate(chunks):
        missing = [field for field in REQUIRED_AUDIO_CHUNK_FIELDS if field not in chunk]
        if missing:
            failures.append(f"chunk[{index}] missing {','.join(missing)}")
        crc32_value = str(chunk.get("crc32", "")).strip()
        if crc32_value and (len(crc32_value) != 8 or any(ch not in "0123456789abcdefABCDEF" for ch in crc32_value)):
            failures.append(f"chunk[{index}] invalid crc32={crc32_value}")
        if not str(chunk.get("file", "")).startswith("chunk_"):
            failures.append(f"chunk[{index}] invalid file={chunk.get('file')}")

    if failures:
        probe.add(
            "audio_manifest_required_fields",
            "FAIL" if require_audio_evidence else "WARN",
            "; ".join(failures),
        )
    else:
        probe.add("audio_manifest_required_fields", "PASS", "chunk metadata includes transfer-integrity fields")


def select_session_id(args: argparse.Namespace, status: Any, sessions: list[dict[str, Any]]) -> str:
    if args.session_id.strip():
        return args.session_id.strip()
    if isinstance(status, dict) and str(status.get("session_id", "")).strip():
        return str(status["session_id"]).strip()
    if sessions:
        return str(sessions[0].get("session_id", "")).strip()
    return ""


def main() -> int:
    args = parse_args()
    base_url = normalize_base_url(args.base_url)
    timestamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out_root = Path(args.out_dir)
    run_dir = out_root / f"probe_{timestamp}"
    run_dir.mkdir(parents=True, exist_ok=True)

    probe = Probe()
    status = fetch_json(probe, base_url, "/status", run_dir / "status.json", args.timeout_sec)
    validate_status(probe, status, args.allow_legacy_status)

    diagnostics = fetch_json(probe, base_url, "/diagnostics", run_dir / "diagnostics.json", args.timeout_sec, required=True)
    selftest = fetch_json(probe, base_url, "/selftest", run_dir / "selftest.json", args.timeout_sec, required=True)
    validate_selftest(probe, selftest, args.require_audio_evidence)
    sessions_payload = fetch_json(probe, base_url, "/sessions", run_dir / "sessions.json", args.timeout_sec)
    sessions = unwrap_items(sessions_payload, ["sessions"])
    if sessions:
        probe.add("sessions_shape", "PASS", f"{len(sessions)} sessions")
    else:
        probe.add("sessions_shape", "FAIL", "no sessions returned")

    session_id = select_session_id(args, status, sessions)
    if not session_id:
        probe.add("session_selection", "FAIL", "no session id available")
    else:
        probe.add("session_selection", "PASS", session_id)

    events: list[dict[str, Any]] = []
    chunks: list[dict[str, Any]] = []
    downloaded_chunks: list[dict[str, Any]] = []
    if session_id:
        quoted_session = quote(session_id, safe="")
        events_payload = fetch_json(
            probe,
            base_url,
            f"/sessions/{quoted_session}/events",
            run_dir / f"events_{safe_name(session_id)}.json",
            args.timeout_sec,
        )
        events = unwrap_items(events_payload, ["events"])
        if events:
            probe.add("events_shape", "PASS", f"{len(events)} events")
        else:
            probe.add("events_shape", "FAIL", "events endpoint returned no events")

        event_types = {
            str(event.get("event_type", "")) for event in events if isinstance(event, dict)
        }
        found_recording_events = sorted(event_types & RECORDING_EVENT_TYPES)
        if found_recording_events:
            probe.add("recording_event_evidence", "PASS", ", ".join(found_recording_events))
        else:
            probe.add("recording_event_evidence", "FAIL" if args.require_recording_events else "WARN", "no recording_* event found; double-click recording path may not have been exercised")
        if args.require_recording_events:
            missing_required = sorted(REQUIRED_RECORDING_EVENTS - event_types)
            if missing_required:
                probe.add("recording_required_events", "FAIL", f"missing: {', '.join(missing_required)}")
            else:
                probe.add("recording_required_events", "PASS", "recording/input/chunk lifecycle events are present")
            if "session_ended" in event_types and "audio_input_stopped" not in event_types:
                probe.add("recording_stop_lifecycle", "FAIL", "session ended without audio_input_stopped evidence")
            elif "recording_stopped" in event_types:
                probe.add("recording_stop_lifecycle", "PASS", "recording stop evidence is present")

        manifest_payload = fetch_json(
            probe,
            base_url,
            f"/sessions/{quoted_session}/audio/manifest",
            run_dir / f"audio_manifest_{safe_name(session_id)}.json",
            args.timeout_sec,
            required=args.require_audio_evidence,
        )
        chunks = unwrap_items(manifest_payload, ["manifest", "chunks", "audio_manifest"])
        if chunks:
            probe.add("audio_manifest_shape", "PASS", f"{len(chunks)} chunks")
            validate_audio_manifest_chunks(probe, chunks, args.require_audio_evidence)
        else:
            probe.add("audio_manifest_shape", "FAIL" if args.require_audio_evidence else "WARN", "no audio manifest chunks returned")

        if chunks and not args.skip_chunk_download:
            for chunk in chunks[: max(args.max_chunks, 0)]:
                chunk_file = str(chunk.get("file", ""))
                if not chunk_file.startswith("chunk_") or not chunk_file.endswith(".raw"):
                    probe.add("audio_chunk_file", "FAIL", f"invalid chunk file {chunk_file}")
                    continue
                expected = chunk.get("byte_size")
                expected_bytes = int(expected) if isinstance(expected, int) else None
                expected_crc32 = str(chunk.get("crc32", "")).strip() or None
                out_path = run_dir / "audio" / safe_name(session_id) / chunk_file
                size = fetch_binary(
                    probe,
                    base_url,
                    f"/sessions/{quoted_session}/audio/{quote(chunk_file, safe='')}",
                    out_path,
                    args.timeout_sec,
                    expected_bytes,
                    expected_crc32,
                )
                if size is not None:
                    downloaded_chunks.append({"file": chunk_file, "bytes": size, "artifact": str(out_path)})

        if args.require_audio_evidence and not downloaded_chunks:
            probe.add("audio_chunk_download_evidence", "FAIL", "audio evidence was required but no raw chunk was downloaded")

    audio_bytes = sum(item["bytes"] for item in downloaded_chunks)
    if probe.has_failures:
        status_name = "fail_live_http_probe"
    elif downloaded_chunks:
        status_name = "pass_live_http_audio_probe"
    else:
        status_name = "pass_live_status_events_audio_pending"

    report = {
        "eval_name": "pebble_d1_live_http_probe",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "status": status_name,
        "base_url": base_url,
        "session_id": session_id,
        "summary": {
            "checks": len(probe.checks),
            "failures": sum(1 for check in probe.checks if check["status"] == "FAIL"),
            "warnings": sum(1 for check in probe.checks if check["status"] == "WARN"),
            "events": len(events),
            "audio_manifest_chunks": len(chunks),
            "downloaded_audio_chunks": len(downloaded_chunks),
            "downloaded_audio_bytes": audio_bytes,
        },
        "status_snapshot": status,
        "diagnostics_snapshot": diagnostics,
        "selftest_snapshot": selftest,
        "downloaded_chunks": downloaded_chunks,
        "checks": probe.checks,
        "desktop_followup": [
            "Run the desktop Hardware page against the same base URL.",
            "Click the sync control that invokes sync_pebble_session_from_device.",
            "Confirm local hardware_sessions contains events.jsonl, timeline.md, audio_manifest.jsonl, and raw chunks.",
        ],
        "m3_boundary": "This script proves live ESP32 HTTP read-back. Full desktop M3 still requires Tauri UI click-through evidence.",
    }

    report_path = run_dir / "report.json"
    latest_path = out_root / "latest_report.json"
    write_json(report_path, report)
    write_json(latest_path, report)
    print(json.dumps({"status": status_name, "report": str(report_path)}, indent=2))
    return 1 if probe.has_failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
