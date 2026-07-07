from __future__ import annotations

import argparse
import base64
import json
import mimetypes
import time
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any
from urllib.parse import parse_qs, unquote, urlparse


class WorldbenchServer(ThreadingHTTPServer):
    def __init__(self, addr: tuple[str, int], handler: type[BaseHTTPRequestHandler], repo_root: Path, artifact_root: Path) -> None:
        super().__init__(addr, handler)
        self.repo_root = repo_root.resolve()
        self.artifact_root = _resolve_under(self.repo_root, artifact_root)
        self.static_root = (self.repo_root / "worldbench" / "dist").resolve()
        self.started_at = _now()


class Handler(BaseHTTPRequestHandler):
    server: WorldbenchServer

    def do_GET(self) -> None:
        parsed = urlparse(self.path)
        if parsed.path.startswith("/api/"):
            self._handle_api(parsed.path, parse_qs(parsed.query))
            return
        self._serve_static(parsed.path)

    def log_message(self, fmt: str, *args: Any) -> None:
        print(f"{self.address_string()} - {fmt % args}")

    def _handle_api(self, path: str, query: dict[str, list[str]]) -> None:
        try:
            if path == "/api/manifest":
                self._send_json(load_manifest(self.server.artifact_root))
            elif path == "/api/bakeoff/manifest":
                self._send_json(load_bakeoff_manifest(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/bakeoff/leaderboard":
                self._send_json(load_bakeoff_leaderboard(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/bakeoff/candidates":
                self._send_json(load_bakeoff_candidates(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/bakeoff/prediction":
                self._send_json(
                    load_bakeoff_prediction(
                        self.server.repo_root,
                        self.server.artifact_root,
                        _first(query, "run_id"),
                        _first(query, "transition_id") or "",
                        _first(query, "candidate") or "",
                    )
                )
            elif path == "/api/bakeoff/error-spikes":
                self._send_json(load_bakeoff_error_spikes(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/bakeoff/artifact":
                self._send_json(load_bakeoff_artifact(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), _first(query, "ref") or ""))
            elif path == "/api/predictive-round1/latest":
                self._send_json(load_predictive_round1_latest(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/predictive-round1/runs":
                self._send_json(load_predictive_round1_runs(self.server.repo_root, self.server.artifact_root))
            elif path == "/api/predictive-round1/source-coverage":
                self._send_json(load_predictive_round1_source_coverage(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/predictive-round1/strata-scores":
                self._send_json(load_predictive_round1_strata_scores(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path.startswith("/api/predictive-round1/candidate/") and path.endswith("/predictions"):
                candidate = path.removeprefix("/api/predictive-round1/candidate/").removesuffix("/predictions")
                self._send_json(
                    load_predictive_round1_candidate_predictions(
                        self.server.repo_root,
                        self.server.artifact_root,
                        _first(query, "run_id"),
                        unquote(candidate),
                    )
                )
            elif path.startswith("/api/predictive-round1/transition/"):
                transition_id = unquote(path.removeprefix("/api/predictive-round1/transition/"))
                self._send_json(
                    load_predictive_round1_transition(
                        self.server.repo_root,
                        self.server.artifact_root,
                        _first(query, "run_id"),
                        transition_id,
                        _first(query, "candidate"),
                    )
                )
            elif path.startswith("/api/predictive-round1/visual/"):
                ref = unquote(path.removeprefix("/api/predictive-round1/visual/"))
                self._send_json(load_predictive_round1_visual(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), ref))
            elif path == "/api/predictive-round1/artifact":
                self._send_json(load_predictive_round1_artifact(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), _first(query, "ref") or ""))
            elif path == "/api/round2/latest":
                self._send_json(load_round2_latest(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/round2/runs":
                self._send_json(load_round2_runs(self.server.repo_root, self.server.artifact_root))
            elif path == "/api/round2/coverage":
                self._send_json(load_round2_coverage(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/round2/diagnostics":
                self._send_json(load_round2_diagnostics(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path == "/api/round2/leaderboard":
                self._send_json(load_round2_leaderboard(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), _first(query, "stratum")))
            elif path == "/api/round2/candidates":
                self._send_json(load_round2_candidates(self.server.repo_root, self.server.artifact_root, _first(query, "run_id")))
            elif path.startswith("/api/round2/transition/"):
                transition_id = unquote(path.removeprefix("/api/round2/transition/"))
                self._send_json(load_round2_transition(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), transition_id, _first(query, "candidate")))
            elif path.startswith("/api/round2/visual/"):
                ref = unquote(path.removeprefix("/api/round2/visual/"))
                self._send_json(load_round2_visual(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), ref))
            elif path.startswith("/api/round2/action-trace/"):
                parts = path.removeprefix("/api/round2/action-trace/").split("/", 1)
                candidate = unquote(parts[0]) if parts else ""
                transition_id = unquote(parts[1]) if len(parts) > 1 else ""
                self._send_json(load_round2_action_trace(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), candidate, transition_id))
            elif path.startswith("/api/round2/dependency/"):
                candidate = unquote(path.removeprefix("/api/round2/dependency/"))
                self._send_json(load_round2_dependency(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), candidate))
            elif path == "/api/round2/artifact":
                self._send_json(load_round2_artifact(self.server.repo_root, self.server.artifact_root, _first(query, "run_id"), _first(query, "ref") or ""))
            elif path == "/api/raw-activity":
                self._send_json({"records": read_jsonl(self.server.artifact_root / "raw_activity_log.jsonl", 500)})
            elif path == "/api/field-snapshot":
                self._send_json(load_field_snapshot(self.server.artifact_root, _first(query, "tick") or "latest"))
            elif path == "/api/trace":
                self._send_json(load_trace(self.server.artifact_root, _first(query, "activity_id") or ""))
            elif path == "/api/crash":
                self._send_json(load_crash(self.server.artifact_root, _first(query, "run_id") or ""))
            elif path == "/api/thinker-runs":
                self._send_json({"records": load_thinker_runs(self.server.artifact_root)})
            elif path == "/api/world-live":
                self._send_world_live_events()
            elif path == "/api/world-crashes":
                self._send_json(load_world_crashes(self.server.artifact_root))
            elif path == "/api/events":
                self._send_events()
            else:
                self._send_json({"error": "unknown_api_endpoint", "path": path}, HTTPStatus.NOT_FOUND)
        except ValueError as exc:
            self._send_json({"error": "bad_request", "detail": str(exc)}, HTTPStatus.BAD_REQUEST)
        except Exception as exc:
            self._send_json({"error": "server_error", "detail": f"{type(exc).__name__}: {exc}"}, HTTPStatus.INTERNAL_SERVER_ERROR)

    def _serve_static(self, path: str) -> None:
        if not self.server.static_root.exists():
            self._send_json(
                {
                    "error": "static_dist_missing",
                    "detail": "Build worldbench/dist before using the lab UI.",
                    "api_manifest": "/api/manifest",
                },
                HTTPStatus.SERVICE_UNAVAILABLE,
            )
            return
        rel = unquote(path.lstrip("/")) or "index.html"
        if rel.endswith("/"):
            rel += "index.html"
        if rel == "favicon.ico":
            self.send_response(HTTPStatus.NO_CONTENT)
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            return
        target = (self.server.static_root / rel).resolve()
        if not _is_under(target, self.server.static_root) or not target.is_file():
            self.send_error(HTTPStatus.NOT_FOUND)
            return
        mime = mimetypes.guess_type(str(target))[0] or "application/octet-stream"
        body = target.read_bytes()
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", mime)
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_json(self, value: Any, status: HTTPStatus = HTTPStatus.OK) -> None:
        body = (json.dumps(value, ensure_ascii=False, sort_keys=True) + "\n").encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Cache-Control", "no-store")
        self.end_headers()
        self.wfile.write(body)

    def _send_events(self) -> None:
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "keep-alive")
        self.end_headers()

        def emit(name: str, payload: dict[str, Any]) -> None:
            self.wfile.write(f"event: {name}\n".encode("utf-8"))
            self.wfile.write(("data: " + json.dumps(payload, ensure_ascii=False, sort_keys=True) + "\n\n").encode("utf-8"))
            self.wfile.flush()

        emit("hello", {"server_started_at": self.server.started_at, "artifact_root": str(self.server.artifact_root)})
        while True:
            time.sleep(15)
            try:
                emit("heartbeat", {"timestamp": _now()})
            except (BrokenPipeError, ConnectionAbortedError, ConnectionResetError):
                return

    def _send_world_live_events(self) -> None:
        self.send_response(HTTPStatus.OK)
        self.send_header("Content-Type", "text/event-stream; charset=utf-8")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Connection", "keep-alive")
        self.end_headers()

        def emit(name: str, payload: dict[str, Any]) -> None:
            self.wfile.write(f"event: {name}\n".encode("utf-8"))
            self.wfile.write(("data: " + json.dumps(payload, ensure_ascii=False, sort_keys=True) + "\n\n").encode("utf-8"))
            self.wfile.flush()

        snapshot_path = self.server.artifact_root / "state_snapshot.json"
        stopped_path = self.server.artifact_root / "DAEMON_STOPPED"
        last_tick = -1
        emit("hello", {"mode": "world-live", "snapshot_path": str(snapshot_path)})

        while True:
            time.sleep(1.0)
            try:
                if stopped_path.exists():
                    emit("daemon-stopped", {"reason": (stopped_path.read_text(encoding="utf-8").strip())})
                    return
                if snapshot_path.exists():
                    data = read_json(snapshot_path)
                    if isinstance(data, dict) and data.get("tick") != last_tick:
                        last_tick = data.get("tick", -1)
                        emit("world-state", data)
            except (BrokenPipeError, ConnectionAbortedError, ConnectionResetError):
                return
            except Exception:
                pass


def load_manifest(root: Path) -> dict[str, Any]:
    path = root / "worldbench_replay_manifest.json"
    if not path.exists():
        return {
            "run_id": "artifact-missing",
            "artifact_root": str(root),
            "created_at": _now(),
            "field_cells": 10000,
            "missing_files": ["worldbench_replay_manifest.json"],
            "server_status": "artifact_missing",
        }
    data = read_json(path)
    if not isinstance(data, dict):
        raise ValueError("manifest must be a JSON object")
    data = dict(data)
    data.setdefault("artifact_root", str(root))
    data.setdefault("missing_files", missing_manifest_refs(root, data))
    return data


def load_field_snapshot(root: Path, tick: str) -> dict[str, Any]:
    path = latest_snapshot(root) if tick == "latest" else root / f"field_snapshot_{_safe_tick(tick)}.json"
    if path is None or not path.exists():
        return missing_field_snapshot(root, tick)
    data = read_json(path)
    if not isinstance(data, dict):
        raise ValueError("field snapshot must be a JSON object")
    return data


def load_trace(root: Path, activity_id: str) -> dict[str, Any]:
    raw_rows = read_jsonl(root / "raw_activity_log.jsonl", 5000)
    raw = find_row(raw_rows, activity_id, ("activity_id", "raw_activity_id", "source_ref", "signal_id"))
    source_ref = str((raw or {}).get("source_ref") or (raw or {}).get("activity_id") or activity_id)

    signals = read_jsonl(root / "activity_signal_log.jsonl", 5000)
    signal = find_row(signals, source_ref, ("source_ref", "signal_id")) or find_row(signals, activity_id, ("source_ref", "signal_id"))
    signal_id = str((signal or {}).get("signal_id") or activity_id)

    enc = find_row(read_jsonl(root / "encoder_result_log.jsonl", 5000), signal_id, ("signal_id", "source_ref"))
    proj = find_row(read_jsonl(root / "projection_fusion_trace.jsonl", 5000), signal_id, ("signal_id", "source_ref"))
    disturbance = find_row(read_jsonl(root / "disturbance_trace.jsonl", 5000), signal_id, ("signal_id", "source_ref", "disturbance_id"))
    disturbance_id = str((disturbance or {}).get("disturbance_id") or "")
    propagation = find_row(read_jsonl(root / "propagation_trace.jsonl", 5000), disturbance_id, ("disturbance_id", "source_ref"))
    terrain = latest_json(root, "terrain_snapshot_*.json")
    thinker = find_row(read_jsonl(root / "model_hypothesis_disturbance_trace.jsonl", 5000), disturbance_id, ("disturbance_id", "source_disturbance_id"))

    return {
        "activity_id": activity_id,
        "raw_activity": section("Raw External Activity", root / "raw_activity_log.jsonl", raw),
        "activity_signal": section("ActivitySignal", root / "activity_signal_log.jsonl", signal),
        "encoder_result": section("EncoderProvider result", root / "encoder_result_log.jsonl", enc),
        "projection_fusion_trace": section("Projection/Fusion trace", root / "projection_fusion_trace.jsonl", proj),
        "disturbance_vector": section("DisturbanceVector[D=128]", root / "disturbance_trace.jsonl", disturbance),
        "world_inject": section("world.inject", root / "disturbance_trace.jsonl", disturbance),
        "field_delta": section("FieldState delta", latest_snapshot(root), latest_snapshot(root).name if latest_snapshot(root) else None),
        "propagation_trace": section("propagation trace", root / "propagation_trace.jsonl", propagation),
        "terrain_snapshot": section("TerrainSnapshot/Packet", terrain, read_json(terrain) if terrain else None),
        "thinker_impact": section("Thinker hypothesis disturbance", root / "model_hypothesis_disturbance_trace.jsonl", thinker),
    }


def load_crash(root: Path, run_id: str) -> dict[str, Any]:
    crashes = []
    for path in sorted((root / "crash_artifacts").glob("**/*.json")) if (root / "crash_artifacts").exists() else []:
        try:
            crashes.append(read_json(path))
        except Exception:
            crashes.append({"artifact_ref": str(path), "status": "unreadable"})
    selected = None
    for item in crashes:
        if not run_id or str(item.get("run_id", "")) == run_id:
            selected = item
            break
    return {"crash": selected, "records": crashes}


def load_world_crashes(root: Path) -> dict[str, Any]:
    crash_dir = root / "crash_records"
    if not crash_dir.exists():
        return {"crashes": [], "daemon_stopped": (root / "DAEMON_STOPPED").exists()}
    crashes = []
    for p in sorted(crash_dir.glob("crash_*.json")):
        try:
            crashes.append(read_json(p))
        except (json.JSONDecodeError, OSError):
            pass
    return {"crashes": crashes[-20:], "daemon_stopped": (root / "DAEMON_STOPPED").exists()}


def load_thinker_runs(root: Path) -> list[dict[str, Any]]:
    report_path = root / "thinker_ab_report.json"
    if not report_path.exists():
        return []
    report = read_json(report_path)
    if isinstance(report, dict) and isinstance(report.get("runs"), list):
        return report["runs"]
    if isinstance(report, dict):
        return [report]
    return []


def load_bakeoff_manifest(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_bakeoff_root(repo_root, artifact_root, run_id)
    if root is None or not root.exists():
        missing_root = bakeoff_base(repo_root) / (run_id or "latest")
        return missing_bakeoff_manifest(missing_root, ["bakeoff run directory"])

    dataset_manifest = read_optional_json(root / "dataset_manifest.json")
    run_manifest = read_optional_json(root / "results" / "run_manifest.json") or read_optional_json(root / "run_manifest.json")
    leaderboard = read_optional_json(root / "results" / "leaderboard.json") or read_optional_json(root / "leaderboard.json")
    required = [
        "dataset_manifest.json",
        "splits.json",
        "candidate_inputs/test.jsonl",
        "gold/test_state_t1.jsonl",
        "results/leaderboard.json",
        "results/evaluation_trace.jsonl",
    ]
    missing = [ref for ref in required if not safe_join(root, ref).exists()]
    inferred_run_id = run_id or str(
        value_from_dict(run_manifest, "run_id")
        or value_from_dict(dataset_manifest, "run_id")
        or value_from_dict(dataset_manifest, "dataset_id")
        or root.name
    )
    return {
        "status": "present" if not missing else "partial",
        "run_id": inferred_run_id,
        "artifact_root": str(root),
        "source_mode": "server",
        "dataset_manifest": dataset_manifest,
        "run_manifest": run_manifest,
        "leaderboard_ref": relative_ref(root, root / "results" / "leaderboard.json")
        if (root / "results" / "leaderboard.json").exists()
        else None,
        "candidate_count": len(leaderboard_entries(leaderboard)),
        "artifact_completeness": artifact_completeness(root),
        "missing_files": missing,
        "created_at": str(value_from_dict(run_manifest, "generated_at") or value_from_dict(dataset_manifest, "created_at") or _now()),
    }


def load_bakeoff_leaderboard(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_bakeoff_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_bakeoff_payload("leaderboard", bakeoff_base(repo_root), ["results/leaderboard.json"])
    data = read_optional_json(root / "results" / "leaderboard.json") or read_optional_json(root / "leaderboard.json")
    if data is None:
        return missing_bakeoff_payload("leaderboard", root, ["results/leaderboard.json"])
    entries = [normalize_leaderboard_entry(item) for item in leaderboard_entries(data)]
    return {
        "status": "present",
        "run_id": str(value_from_dict(data, "run_id") or root.name),
        "artifact_root": str(root),
        "entries": entries,
        "raw": data,
    }


def load_bakeoff_candidates(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_bakeoff_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_bakeoff_payload("candidates", bakeoff_base(repo_root), ["results/leaderboard.json"])
    leaderboard = load_bakeoff_leaderboard(repo_root, artifact_root, run_id)
    if leaderboard.get("status") != "present":
        return leaderboard | {"kind": "candidates"}
    candidates = []
    for entry in leaderboard.get("entries", []):
        candidate_id = str(entry.get("candidate_id", "unknown"))
        fit_report = read_optional_json(root / "results" / "candidate_fit_reports" / f"{candidate_id}.json")
        score = read_optional_json(root / "results" / "scores" / f"{candidate_id}.json")
        failure = read_optional_json(root / "results" / "candidate_failures" / f"{candidate_id}.json")
        candidates.append(
            {
                **entry,
                "display_name": candidate_display_name(candidate_id, entry.get("display_name")),
                "fit_report": fit_report,
                "score": score,
                "failure": failure,
                "artifact_refs": {
                    "fit_report": existing_relative_ref(root, root / "results" / "candidate_fit_reports" / f"{candidate_id}.json"),
                    "predictions": existing_relative_ref(root, root / "results" / "candidate_predictions" / f"{candidate_id}.jsonl"),
                    "score": existing_relative_ref(root, root / "results" / "scores" / f"{candidate_id}.json"),
                    "failure": existing_relative_ref(root, root / "results" / "candidate_failures" / f"{candidate_id}.json"),
                },
            }
        )
    return {
        "status": "present",
        "run_id": leaderboard.get("run_id", root.name),
        "artifact_root": str(root),
        "candidates": candidates,
        "artifact_completeness": artifact_completeness(root),
    }


def load_bakeoff_prediction(
    repo_root: Path,
    artifact_root: Path,
    run_id: str | None,
    transition_id: str,
    candidate: str,
) -> dict[str, Any]:
    if not transition_id:
        raise ValueError("transition_id is required")
    if not candidate:
        raise ValueError("candidate is required")
    candidate = safe_candidate_id(candidate)
    root = resolve_bakeoff_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_bakeoff_payload("prediction", bakeoff_base(repo_root), ["results/candidate_predictions/<candidate>.jsonl"])

    prediction = find_jsonl_row(root / "results" / "candidate_predictions" / f"{candidate}.jsonl", transition_id, ("transition_id",))
    candidate_input = find_transition_in_splits(root / "candidate_inputs", transition_id)
    actual = find_transition_in_splits(root / "gold", transition_id)
    transition = find_jsonl_row(root / "transition_dataset.jsonl", transition_id, ("transition_id",))
    eval_row = find_jsonl_row(root / "results" / "evaluation_trace.jsonl", transition_id, ("transition_id",))
    raw_ref = value_from_dict(transition, "source_refs", "raw") or value_from_dict(candidate_input, "source_refs", "raw")
    raw_activity = find_raw_activity(root, raw_ref)
    return {
        "status": "present" if prediction else "missing_artifact",
        "run_id": root.name,
        "candidate_id": candidate,
        "display_name": candidate_display_name(candidate, value_from_dict(prediction, "display_name")),
        "transition_id": transition_id,
        "raw_activity": raw_activity,
        "candidate_input": candidate_input,
        "predicted_state": value_from_dict(prediction, "state_pred") or value_from_dict(prediction, "predicted_state"),
        "actual_state_t1": value_from_dict(actual, "state_t1") or value_from_dict(actual, "actual_state_t1"),
        "error_decomposition": value_from_dict(eval_row, "error_decomposition")
        or value_from_dict(eval_row, "per_channel_error")
        or value_from_dict(eval_row, "channel_errors"),
        "source_refs": value_from_dict(transition, "source_refs") or value_from_dict(candidate_input, "source_refs") or {},
        "candidate_diagnostics": value_from_dict(prediction, "diagnostics") or {},
        "artifact_refs": {
            "prediction": existing_relative_ref(root, root / "results" / "candidate_predictions" / f"{candidate}.jsonl"),
            "candidate_input": relative_ref(root, split_file_for_transition(root / "candidate_inputs", transition_id))
            if split_file_for_transition(root / "candidate_inputs", transition_id)
            else None,
            "gold": relative_ref(root, split_file_for_transition(root / "gold", transition_id))
            if split_file_for_transition(root / "gold", transition_id)
            else None,
            "evaluation_trace": existing_relative_ref(root, root / "results" / "evaluation_trace.jsonl"),
        },
        "missing_files": missing_prediction_refs(root, candidate, transition_id),
    }


def load_bakeoff_error_spikes(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_bakeoff_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_bakeoff_payload("error_spikes", bakeoff_base(repo_root), ["results/evaluation_trace.jsonl"])
    rows = read_jsonl(root / "results" / "evaluation_trace.jsonl", 10000)
    spikes = [normalize_error_spike(row) for row in rows if row.get("transition_id")]
    spikes.sort(key=lambda item: item.get("error", 0), reverse=True)
    return {
        "status": "present" if spikes else "missing_artifact",
        "run_id": root.name,
        "artifact_root": str(root),
        "spikes": spikes[:100],
        "missing_files": [] if spikes else ["results/evaluation_trace.jsonl"],
    }


def load_bakeoff_artifact(repo_root: Path, artifact_root: Path, run_id: str | None, ref: str) -> dict[str, Any]:
    if not ref:
        raise ValueError("ref is required")
    root = resolve_bakeoff_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_bakeoff_payload("artifact", bakeoff_base(repo_root), [ref])
    path = safe_join(root, ref)
    if not _is_under(path, root):
        raise ValueError("artifact ref must stay under bakeoff run root")
    if not path.exists() or not path.is_file():
        return missing_bakeoff_payload("artifact", root, [ref])
    if path.suffix == ".json":
        body = read_json(path)
    elif path.suffix == ".jsonl":
        body = {"records": read_jsonl(path, 1000)}
    else:
        body = path.read_text(encoding="utf-8", errors="replace")
    return {
        "status": "present",
        "run_id": root.name,
        "ref": relative_ref(root, path),
        "content_type": mimetypes.guess_type(str(path))[0] or "text/plain",
        "body": body,
    }


def predictive_round1_base(repo_root: Path) -> Path:
    return (repo_root / "verification" / "worldbench" / "predictive_round1").resolve()


def resolve_predictive_round1_root(repo_root: Path, artifact_root: Path, run_id: str | None) -> Path | None:
    candidates: list[Path] = []
    base = predictive_round1_base(repo_root)
    if run_id:
        candidates.append(base / safe_run_id(run_id))
    if is_predictive_round1_run_root(artifact_root):
        candidates.append(artifact_root)
    latest = base / "latest"
    if latest.exists():
        candidates.append(latest)
    if base.exists():
        run_dirs = [path for path in base.iterdir() if path.is_dir() and is_predictive_round1_run_root(path)]
        run_dirs.sort(key=lambda path: path.stat().st_mtime, reverse=True)
        candidates.extend(run_dirs)
    for candidate in candidates:
        resolved = candidate.resolve()
        if (_is_under(resolved, base) or _is_under(resolved, artifact_root)) and is_predictive_round1_run_root(resolved):
            return resolved
    return None


def is_predictive_round1_run_root(path: Path) -> bool:
    return any(
        (path / ref).exists()
        for ref in (
            "run_manifest.json",
            "source_inventory.json",
            "coverage_report.json",
            "transition_dataset.jsonl",
            "scores.json",
            "strata_scores.json",
            "results/strata_scores.json",
            "results/candidate_predictions",
        )
    )


def load_predictive_round1_latest(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        missing_root = predictive_round1_base(repo_root) / (run_id or "latest")
        return missing_predictive_round1_payload("latest", missing_root, ["run_manifest.json", "transition_dataset.jsonl"])
    run_manifest = read_optional_json(root / "run_manifest.json")
    dataset_manifest = read_optional_json(root / "dataset_manifest.json")
    scores = first_optional_json(root, ("scores.json", "results/scores.json"))
    strata = first_optional_json(root, ("strata_scores.json", "results/strata_scores.json"))
    failures = first_optional_json(root, ("failure_findings.json", "results/failure_findings.json"))
    thinker_gate = first_optional_json(root, ("llm_thinker_gate.json", "results/llm_thinker_gate.json"))
    candidates = predictive_round1_candidates(root, scores, strata)
    inferred_run_id = str(
        value_from_dict(run_manifest, "run_id")
        or value_from_dict(dataset_manifest, "run_id")
        or value_from_dict(scores, "run_id")
        or root.name
    )
    missing = predictive_round1_missing_refs(root)
    return {
        "status": "present" if not missing else "partial",
        "run_id": inferred_run_id,
        "artifact_root": str(root),
        "source_mode": "server",
        "created_at": str(value_from_dict(run_manifest, "generated_at") or value_from_dict(run_manifest, "created_at") or _now()),
        "run_manifest": run_manifest,
        "dataset_manifest": dataset_manifest,
        "scores": scores,
        "candidate_count": len(candidates),
        "candidates": candidates,
        "strata_summary": summarize_strata(strata),
        "failure_findings": normalize_failure_findings(failures),
        "thinker_gate": normalize_thinker_gate(thinker_gate),
        "artifact_completeness": predictive_round1_artifact_completeness(root),
        "missing_files": missing,
    }


def load_predictive_round1_runs(repo_root: Path, artifact_root: Path) -> dict[str, Any]:
    base = predictive_round1_base(repo_root)
    runs: list[dict[str, Any]] = []
    roots: list[Path] = []
    if base.exists():
        roots.extend(path for path in base.iterdir() if path.is_dir())
    if is_predictive_round1_run_root(artifact_root):
        roots.append(artifact_root)
    seen: set[Path] = set()
    for root in sorted({path.resolve() for path in roots}, key=lambda path: path.stat().st_mtime if path.exists() else 0, reverse=True):
        if root in seen or not is_predictive_round1_run_root(root):
            continue
        seen.add(root)
        manifest = read_optional_json(root / "run_manifest.json")
        runs.append(
            {
                "run_id": str(value_from_dict(manifest, "run_id") or root.name),
                "artifact_root": str(root),
                "created_at": str(value_from_dict(manifest, "generated_at") or value_from_dict(manifest, "created_at") or _now()),
                "status": "present" if not predictive_round1_missing_refs(root) else "partial",
                "missing_files": predictive_round1_missing_refs(root),
            }
        )
    return {
        "status": "present" if runs else "artifact_missing",
        "runs": runs,
        "base": str(base),
        "missing_files": [] if runs else ["verification/worldbench/predictive_round1/<run_id>"],
    }


def load_predictive_round1_source_coverage(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_predictive_round1_payload("source_coverage", predictive_round1_base(repo_root) / (run_id or "latest"), ["source_inventory.json", "coverage_report.json"])
    inventory = first_optional_json(root, ("source_inventory.json", "inventory/source_inventory.json"))
    coverage = first_optional_json(root, ("coverage_report.json", "results/coverage_report.json"))
    projection = first_optional_json(root, ("projection_freshness.json", "results/projection_freshness.json"))
    sidecars = read_jsonl(first_existing_path(root, ("visual_sidecars.jsonl", "visual/visual_sidecars.jsonl")) or root / "visual_sidecars.jsonl", 200)
    flat_inventory = flatten_round1_source_inventory(inventory, coverage)
    return {
        "status": "present" if inventory or coverage else "missing_artifact",
        "run_id": root.name,
        "artifact_root": str(root),
        "source_inventory": flat_inventory,
        "source_inventory_raw": inventory,
        "coverage_report": coverage,
        "projection_freshness": projection,
        "visual_sidecars": sidecars[:50],
        "visual_ref_count": len(sidecars),
        "missing_files": [
            ref
            for ref in ("source_inventory.json", "coverage_report.json", "projection_freshness.json", "visual_sidecars.jsonl")
            if first_existing_path(root, (ref, f"results/{ref}", f"visual/{ref}")) is None
        ],
    }


def load_predictive_round1_strata_scores(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_predictive_round1_payload("strata_scores", predictive_round1_base(repo_root) / (run_id or "latest"), ["strata_scores.json", "scores.json"])
    strata = first_optional_json(root, ("strata_scores.json", "results/strata_scores.json"))
    winners = first_optional_json(root, ("winner_by_stratum.json", "results/winner_by_stratum.json"))
    scores = first_optional_json(root, ("scores.json", "results/scores.json"))
    curves = first_optional_json(root, ("learning_curves.json", "results/learning_curves.json", "online_learning_curve.json"))
    failures = first_optional_json(root, ("failure_findings.json", "results/failure_findings.json"))
    evaluation_path = first_existing_path(root, ("evaluation_trace.jsonl", "results/evaluation_trace.jsonl"))
    if evaluation_path:
        spikes = [normalize_round1_error_spike(row) for row in read_jsonl(evaluation_path, 10000) if row.get("transition_id")]
    else:
        spikes = synthesize_round1_error_spikes(root)
    spikes.sort(key=lambda item: item.get("error", 0), reverse=True)
    missing = [
        ref
        for ref in ("strata_scores.json", "winner_by_stratum.json", "scores.json", "learning_curves.json", "failure_findings.json")
        if first_existing_path(root, (ref, f"results/{ref}")) is None
    ]
    return {
        "status": "present" if strata or scores or spikes else "missing_artifact",
        "run_id": root.name,
        "artifact_root": str(root),
        "strata_scores": strata,
        "strata_summary": summarize_strata(strata),
        "winner_by_stratum": winners,
        "scores": scores,
        "candidates": predictive_round1_candidates(root, scores, strata),
        "learning_curves": normalize_round1_learning_curves(curves),
        "learning_curves_raw": curves,
        "failure_findings": normalize_failure_findings(failures),
        "error_spikes": spikes[:120],
        "missing_files": missing,
    }


def load_predictive_round1_candidate_predictions(repo_root: Path, artifact_root: Path, run_id: str | None, candidate: str) -> dict[str, Any]:
    if not candidate:
        raise ValueError("candidate is required")
    candidate = safe_candidate_id(candidate)
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_predictive_round1_payload("candidate_predictions", predictive_round1_base(repo_root) / (run_id or "latest"), [f"results/candidate_predictions/{candidate}.jsonl"])
    path = first_existing_path(root, candidate_prediction_refs(candidate))
    predictions = read_jsonl(path or root / "missing.jsonl", 5000)
    manifest = first_optional_json(root, (f"results/candidate_manifests/{candidate}.json", f"candidate_manifests/{candidate}.json", f"results/candidate_fit_reports/{candidate}.json"))
    score = first_optional_json(root, (f"results/scores/{candidate}.json", f"scores/{candidate}.json"))
    failure = first_optional_json(root, (f"results/candidate_failures/{candidate}.json", f"candidate_failures/{candidate}.json"))
    return {
        "status": "present" if predictions else "missing_artifact",
        "run_id": root.name,
        "candidate_id": candidate,
        "display_name": candidate_display_name(candidate, value_from_dict(manifest, "display_name")),
        "predictions": predictions,
        "manifest": manifest,
        "score": score,
        "failure": failure,
        "artifact_refs": {
            "predictions": relative_ref(root, path) if path else None,
            "manifest": existing_first_relative_ref(root, (f"results/candidate_manifests/{candidate}.json", f"candidate_manifests/{candidate}.json", f"results/candidate_fit_reports/{candidate}.json")),
            "score": existing_first_relative_ref(root, (f"results/scores/{candidate}.json", f"scores/{candidate}.json")),
            "failure": existing_first_relative_ref(root, (f"results/candidate_failures/{candidate}.json", f"candidate_failures/{candidate}.json")),
        },
        "missing_files": [] if predictions else [candidate_prediction_refs(candidate)[-1]],
    }


def load_predictive_round1_transition(
    repo_root: Path,
    artifact_root: Path,
    run_id: str | None,
    transition_id: str,
    candidate: str | None,
) -> dict[str, Any]:
    if not transition_id:
        raise ValueError("transition_id is required")
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_predictive_round1_payload("transition", predictive_round1_base(repo_root) / (run_id or "latest"), ["transition_dataset.jsonl"])
    safe_candidate = safe_candidate_id(candidate) if candidate else first_candidate_id(root)
    transition = find_jsonl_row(root / "transition_dataset.jsonl", transition_id, ("transition_id",))
    candidate_input = find_transition_in_splits(root / "candidate_inputs", transition_id)
    gold = find_transition_in_splits(root / "gold", transition_id)
    prediction = None
    if safe_candidate:
        prediction_path = first_existing_path(root, candidate_prediction_refs(safe_candidate))
        prediction = find_jsonl_row(prediction_path, transition_id, ("transition_id",)) if prediction_path else None
    eval_path = first_existing_path(root, ("results/evaluation_trace.jsonl", "evaluation_trace.jsonl"))
    eval_row = find_jsonl_row(eval_path, transition_id, ("transition_id",)) if eval_path else None
    visual_ref = first_visual_ref(transition, candidate_input, gold, prediction)
    return {
        "status": "present" if transition or candidate_input or prediction else "missing_artifact",
        "run_id": root.name,
        "transition_id": transition_id,
        "candidate_id": safe_candidate,
        "display_name": candidate_display_name(safe_candidate or "unknown", value_from_dict(prediction, "display_name")),
        "transition": transition,
        "candidate_input": candidate_input,
        "prediction": prediction,
        "actual_observation_t1": value_from_dict(gold, "actual_observation_t1") or value_from_dict(transition, "actual_observation_t1"),
        "actual_state_t1": value_from_dict(gold, "actual_state_t1") or value_from_dict(transition, "actual_state_t1"),
        "predicted_observation_features_t1": value_from_dict(prediction, "predicted_observation_features_t1"),
        "predicted_state_t1": value_from_dict(prediction, "predicted_state_t1") or value_from_dict(prediction, "state_pred"),
        "error_decomposition": value_from_dict(eval_row, "error_decomposition") or value_from_dict(eval_row, "channel_errors") or value_from_dict(eval_row, "per_stratum_error"),
        "candidate_diagnostics": value_from_dict(prediction, "diagnostics") or {},
        "source_refs": value_from_dict(transition, "source_refs") or value_from_dict(candidate_input, "source_refs") or {},
        "visual_ref": visual_ref,
        "artifact_refs": {
            "transition_dataset": existing_relative_ref(root, root / "transition_dataset.jsonl"),
            "candidate_input": relative_ref(root, split_file_for_transition(root / "candidate_inputs", transition_id)) if split_file_for_transition(root / "candidate_inputs", transition_id) else None,
            "gold": relative_ref(root, split_file_for_transition(root / "gold", transition_id)) if split_file_for_transition(root / "gold", transition_id) else None,
            "prediction": existing_first_relative_ref(root, candidate_prediction_refs(safe_candidate)) if safe_candidate else None,
            "evaluation_trace": existing_first_relative_ref(root, ("results/evaluation_trace.jsonl", "evaluation_trace.jsonl")),
        },
        "missing_files": missing_round1_transition_refs(root, safe_candidate, transition_id),
    }


def load_predictive_round1_visual(repo_root: Path, artifact_root: Path, run_id: str | None, ref: str) -> dict[str, Any]:
    if not ref:
        raise ValueError("visual ref is required")
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_predictive_round1_payload("visual", predictive_round1_base(repo_root) / (run_id or "latest"), [ref])
    sidecar = find_visual_sidecar(root, ref)
    path: Path | None = None
    try:
        path = safe_join(root, ref)
    except ValueError:
        path = None
    if (path is None or not path.exists()) and isinstance(sidecar, dict):
        data_ref = str(sidecar.get("source_path") or sidecar.get("visual_ref") or ref)
        path = safe_data_root_join(root, data_ref)
    elif path is None or not path.exists():
        path = safe_data_root_join(root, ref)
    payload: dict[str, Any] = {
        "status": "present" if sidecar or (path and path.exists()) else "missing_artifact",
        "run_id": root.name,
        "ref": ref,
        "sidecar": sidecar,
        "content_type": mimetypes.guess_type(ref)[0] or "application/octet-stream",
        "data_url": None,
        "read_guard": "run_root_or_declared_data_root",
        "missing_files": [] if sidecar or (path and path.exists()) else [ref],
    }
    if path and path.exists() and path.is_file():
        size = path.stat().st_size
        payload["size_bytes"] = size
        payload["content_type"] = mimetypes.guess_type(str(path))[0] or payload["content_type"]
        if size <= 5_000_000 and (payload["content_type"] or "").startswith("image/"):
            payload["data_url"] = f"data:{payload['content_type']};base64,{base64.b64encode(path.read_bytes()).decode('ascii')}"
    return payload


def load_predictive_round1_artifact(repo_root: Path, artifact_root: Path, run_id: str | None, ref: str) -> dict[str, Any]:
    if not ref:
        raise ValueError("ref is required")
    root = resolve_predictive_round1_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_predictive_round1_payload("artifact", predictive_round1_base(repo_root) / (run_id or "latest"), [ref])
    path = safe_join(root, ref)
    if not path.exists() or not path.is_file():
        return missing_predictive_round1_payload("artifact", root, [ref])
    content_type = mimetypes.guess_type(str(path))[0] or "text/plain"
    if path.suffix == ".json":
        body = read_json(path)
    elif path.suffix == ".jsonl":
        body = {"records": read_jsonl(path, 1000)}
    elif content_type.startswith("image/") and path.stat().st_size <= 5_000_000:
        body = {"data_url": f"data:{content_type};base64,{base64.b64encode(path.read_bytes()).decode('ascii')}"}
    else:
        body = path.read_text(encoding="utf-8", errors="replace")
    return {
        "status": "present",
        "run_id": root.name,
        "ref": relative_ref(root, path),
        "content_type": content_type,
        "body": body,
        "read_guard": "run_root_only",
    }


def round2_base(repo_root: Path) -> Path:
    return repo_root / "verification" / "worldbench" / "round2_eventful_external"


def is_round2_run_root(path: Path) -> bool:
    return any(
        (path / ref).exists()
        for ref in (
            "run_manifest.json",
            "source_inventory.json",
            "eventful_transition_dataset.jsonl",
            "leaderboard.json",
            "strata_scores.json",
            "verify_round2_report.json",
        )
    )


def resolve_round2_root(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> Path | None:
    base = round2_base(repo_root)
    candidates: list[Path] = []
    if run_id:
        candidates.append(base / safe_run_id(run_id))
    else:
        candidates.append(base / "latest")
    if is_round2_run_root(artifact_root):
        candidates.append(artifact_root)
    for candidate in candidates:
        if candidate.exists() and is_round2_run_root(candidate):
            return candidate.resolve()
    return None


def load_round2_latest(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("latest", round2_base(repo_root) / (run_id or "latest"), ["run_manifest.json", "leaderboard.json"])
    run_manifest = read_optional_json(root / "run_manifest.json")
    verify_report = read_optional_json(root / "verify_round2_report.json")
    leaderboard = load_round2_leaderboard(repo_root, artifact_root, root.name)
    candidates = load_round2_candidates(repo_root, artifact_root, root.name)
    coverage = load_round2_coverage(repo_root, artifact_root, root.name)
    diagnostics = load_round2_diagnostics(repo_root, artifact_root, root.name)
    run_id_value = str(value_from_dict(run_manifest, "run_id") or value_from_dict(leaderboard, "run_id") or root.name)
    missing = round2_missing_refs(root)
    return {
        "status": "present" if not missing else "partial",
        "run_id": run_id_value,
        "artifact_root": str(root),
        "source_mode": "server",
        "generated_at": str(value_from_dict(run_manifest, "generated_at") or value_from_dict(run_manifest, "created_at") or _now()),
        "verifier_status": str(value_from_dict(verify_report, "status") or value_from_dict(verify_report, "verifier_status") or "missing_artifact"),
        "predictive_gate_status": str(value_from_dict(verify_report, "predictive_gate_status") or value_from_dict(leaderboard, "predictive_gate_status") or "unknown"),
        "thinker_gate": normalize_round2_thinker_gate(value_from_dict(verify_report, "thinker_gate") or value_from_dict(run_manifest, "thinker_gate")),
        "llm_calls_made": int(value_from_dict(verify_report, "llm_calls_made") or value_from_dict(run_manifest, "llm_calls_made") or 0),
        "run_manifest": run_manifest,
        "coverage": coverage,
        "diagnostics": diagnostics,
        "leaderboard": leaderboard.get("entries", []),
        "candidates": candidates.get("candidates", []),
        "failure_findings": load_round2_failure_findings(root),
        "coverage_insufficient": bool(value_from_dict(coverage, "coverage_insufficient")),
        "artifact_refs": round2_artifact_refs(root),
        "artifact_completeness": round2_artifact_completeness(root),
        "missing_files": missing,
    }


def load_round2_runs(repo_root: Path, artifact_root: Path) -> dict[str, Any]:
    base = round2_base(repo_root)
    roots: list[Path] = []
    if base.exists():
        roots.extend(path for path in base.iterdir() if path.is_dir())
    if is_round2_run_root(artifact_root):
        roots.append(artifact_root)
    runs: list[dict[str, Any]] = []
    seen: set[Path] = set()
    for root in sorted({path.resolve() for path in roots}, key=lambda path: path.stat().st_mtime if path.exists() else 0, reverse=True):
        if root in seen or not is_round2_run_root(root):
            continue
        seen.add(root)
        manifest = read_optional_json(root / "run_manifest.json")
        runs.append(
            {
                "run_id": str(value_from_dict(manifest, "run_id") or root.name),
                "artifact_root": str(root),
                "generated_at": str(value_from_dict(manifest, "generated_at") or value_from_dict(manifest, "created_at") or _now()),
                "status": "present" if not round2_missing_refs(root) else "partial",
                "missing_files": round2_missing_refs(root),
            }
        )
    return {"status": "present" if runs else "artifact_missing", "runs": runs, "base": str(base), "missing_files": [] if runs else ["verification/worldbench/round2_eventful_external/latest"]}


def load_round2_coverage(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("coverage", round2_base(repo_root) / (run_id or "latest"), ["source_inventory.json", "eventful_strata_report.json"])
    inventory = read_optional_json(root / "source_inventory.json")
    strata = read_optional_json(root / "eventful_strata_report.json")
    quota = read_optional_json(root / "eventful_quota_report.json")
    selection = read_optional_json(root / "eventful_selection_manifest.json")
    coverage_report = value_from_dict(inventory, "coverage_report")
    if not isinstance(coverage_report, dict):
        coverage_report = {}
    coverage_insufficient = bool(
        value_from_dict(quota, "coverage_insufficient")
        or value_from_dict(strata, "coverage_insufficient")
        or value_from_dict(selection, "coverage_insufficient")
    )
    return {
        "status": "present" if inventory or strata or quota else "missing_artifact",
        "run_id": root.name,
        "artifact_root": str(root),
        "source_inventory": inventory,
        "screen_frames": coverage_report.get("screen_frames"),
        "ocr_lines": coverage_report.get("ocr_lines"),
        "window_events": coverage_report.get("window_events"),
        "segments": coverage_report.get("segments"),
        "visual_files": coverage_report.get("visual_files"),
        "mp4_files": coverage_report.get("mp4_files"),
        "eventful_strata_report": strata,
        "eventful_quota_report": quota,
        "eventful_selection_manifest": selection,
        "coverage_insufficient": coverage_insufficient,
        "artifact_refs": {
            "source_inventory": existing_relative_ref(root, root / "source_inventory.json"),
            "eventful_strata_report": existing_relative_ref(root, root / "eventful_strata_report.json"),
            "eventful_quota_report": existing_relative_ref(root, root / "eventful_quota_report.json"),
            "eventful_selection_manifest": existing_relative_ref(root, root / "eventful_selection_manifest.json"),
        },
        "missing_files": [ref for ref in ("source_inventory.json", "eventful_strata_report.json", "eventful_quota_report.json", "eventful_selection_manifest.json") if not (root / ref).exists()],
    }


def load_round2_diagnostics(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("diagnostics", round2_base(repo_root) / (run_id or "latest"), ["persistence_trap_diagnostics.json"])
    persistence_trap = read_optional_json(root / "persistence_trap_diagnostics.json")
    vector_schema = read_optional_json(root / "evaluation_vector_schema.json")
    metric_variants = read_optional_json(root / "metric_variant_scores.json")
    per_feature = read_optional_json(root / "per_feature_error_by_candidate.json")
    value_diff = read_optional_json(root / "candidate_value_diff_summary.json")
    return {
        "status": "present" if persistence_trap or vector_schema else "missing_artifact",
        "run_id": root.name,
        "artifact_root": str(root),
        "persistence_trap": persistence_trap,
        "evaluation_vector_schema": vector_schema,
        "metric_variant_scores": metric_variants,
        "per_feature_error_by_candidate": per_feature,
        "candidate_value_diff_summary": value_diff,
        "artifact_refs": {
            "persistence_trap_diagnostics": existing_relative_ref(root, root / "persistence_trap_diagnostics.json"),
            "evaluation_vector_schema": existing_relative_ref(root, root / "evaluation_vector_schema.json"),
            "metric_variant_scores": existing_relative_ref(root, root / "metric_variant_scores.json"),
            "per_feature_error_by_candidate": existing_relative_ref(root, root / "per_feature_error_by_candidate.json"),
            "candidate_value_diff_summary": existing_relative_ref(root, root / "candidate_value_diff_summary.json"),
        },
        "missing_files": [
            ref
            for ref in (
                "persistence_trap_diagnostics.json",
                "evaluation_vector_schema.json",
                "metric_variant_scores.json",
                "per_feature_error_by_candidate.json",
                "candidate_value_diff_summary.json",
            )
            if not (root / ref).exists()
        ],
    }


def load_round2_leaderboard(repo_root: Path, artifact_root: Path, run_id: str | None = None, stratum: str | None = None) -> dict[str, Any]:
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("leaderboard", round2_base(repo_root) / (run_id or "latest"), ["leaderboard.json", "strata_scores.json"])
    leaderboard = read_optional_json(root / "leaderboard.json")
    strata = read_optional_json(root / "strata_scores.json")
    entries = normalize_round2_leaderboard_entries(leaderboard, strata, stratum)
    return {
        "status": "present" if leaderboard or strata else "missing_artifact",
        "run_id": root.name,
        "artifact_root": str(root),
        "selected_stratum": stratum or "eventful_primary_score",
        "predictive_gate_status": str(value_from_dict(leaderboard, "predictive_gate_status") or "unknown"),
        "entries": entries,
        "strata_scores": strata,
        "artifact_refs": {"leaderboard": existing_relative_ref(root, root / "leaderboard.json"), "strata_scores": existing_relative_ref(root, root / "strata_scores.json")},
        "missing_files": [ref for ref in ("leaderboard.json", "strata_scores.json") if not (root / ref).exists()],
    }


def load_round2_candidates(repo_root: Path, artifact_root: Path, run_id: str | None = None) -> dict[str, Any]:
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("candidates", round2_base(repo_root) / (run_id or "latest"), ["candidate_manifests/*.json"])
    candidates: list[dict[str, Any]] = []
    manifest_dir = root / "candidate_manifests"
    if manifest_dir.exists():
        for path in sorted(manifest_dir.glob("*.json")):
            row = read_optional_json(path)
            if isinstance(row, dict):
                candidate_id = str(value_from_dict(row, "candidate_id") or path.stem)
                candidates.append(normalize_round2_candidate(row, candidate_id, root, relative_ref(root, path)))
    if not candidates:
        candidates = [normalize_round2_candidate(entry, str(entry.get("candidate_id")), root, None) for entry in normalize_round2_leaderboard_entries(read_optional_json(root / "leaderboard.json"), read_optional_json(root / "strata_scores.json"), None)]
    return {"status": "present" if candidates else "missing_artifact", "run_id": root.name, "artifact_root": str(root), "candidates": candidates, "missing_files": [] if candidates else ["candidate_manifests/*.json"]}


def load_round2_transition(repo_root: Path, artifact_root: Path, run_id: str | None, transition_id: str, candidate: str | None) -> dict[str, Any]:
    if not transition_id:
        raise ValueError("transition id is required")
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("transition", round2_base(repo_root) / (run_id or "latest"), ["eventful_transition_dataset.jsonl"])
    safe_candidate = safe_candidate_id(candidate) if candidate else first_round2_candidate_id(root)
    transition = find_jsonl_row(root / "eventful_transition_dataset.jsonl", transition_id, ("transition_id",))
    candidate_input = find_transition_in_splits(root / "sealed_candidate_inputs", transition_id)
    gold = find_transition_in_splits(root / "gold", transition_id)
    prediction_path = first_existing_path(root, round2_candidate_output_refs(safe_candidate)) if safe_candidate else None
    prediction = find_jsonl_row(prediction_path, transition_id, ("transition_id",)) if prediction_path else None
    eval_path = first_existing_path(root, ("evaluation_trace.jsonl", "candidate_logs/evaluation_trace.jsonl"))
    eval_row = find_round2_evaluation_row(eval_path, transition_id, safe_candidate) if eval_path else None
    visual_ref = first_visual_ref(transition, candidate_input, gold, prediction)
    artifact_refs = {
        "transition_dataset": existing_relative_ref(root, root / "eventful_transition_dataset.jsonl"),
        "candidate_input": relative_ref(root, split_file_for_transition(root / "sealed_candidate_inputs", transition_id)) if split_file_for_transition(root / "sealed_candidate_inputs", transition_id) else None,
        "gold": relative_ref(root, split_file_for_transition(root / "gold", transition_id)) if split_file_for_transition(root / "gold", transition_id) else None,
        "prediction": relative_ref(root, prediction_path) if prediction_path else None,
        "evaluation_trace": relative_ref(root, eval_path) if eval_path else None,
        "persistence_trap_diagnostics": existing_relative_ref(root, root / "persistence_trap_diagnostics.json"),
    }
    return {
        "status": "present" if transition or candidate_input or prediction else "missing_artifact",
        "run_id": root.name,
        "transition_id": transition_id,
        "candidate_id": safe_candidate,
        "display_name": candidate_display_name(safe_candidate or "unknown", value_from_dict(prediction, "display_name")),
        "transition": transition,
        "candidate_input": candidate_input,
        "prediction": prediction,
        "actual_observation_t1": value_from_dict(gold, "actual_observation_t1") or value_from_dict(transition, "actual_observation_t1"),
        "actual_state_t1": value_from_dict(gold, "actual_state_t1") or value_from_dict(transition, "actual_state_t1"),
        "predicted_observation_features_t1": value_from_dict(prediction, "predicted_observation_features_t1"),
        "predicted_state_t1": value_from_dict(prediction, "predicted_state_t1") or value_from_dict(prediction, "state_pred"),
        "error_decomposition": value_from_dict(eval_row, "error_decomposition") or value_from_dict(eval_row, "channel_errors"),
        "candidate_diagnostics": value_from_dict(prediction, "diagnostics") or {},
        "source_refs": value_from_dict(transition, "source_refs") or value_from_dict(candidate_input, "source_refs") or {},
        "visual_ref": visual_ref,
        "diagnostics": round2_transition_diagnostics(root, transition_id, safe_candidate, transition, candidate_input, gold, prediction, eval_row, artifact_refs),
        "artifact_refs": artifact_refs,
        "missing_files": [] if transition or candidate_input or prediction else ["eventful_transition_dataset.jsonl", "sealed_candidate_inputs/*.jsonl", "candidate_outputs/*.jsonl"],
    }


def load_round2_visual(repo_root: Path, artifact_root: Path, run_id: str | None, ref: str) -> dict[str, Any]:
    if not ref:
        raise ValueError("visual ref is required")
    validate_relative_artifact_ref(ref)
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("visual", round2_base(repo_root) / (run_id or "latest"), [ref])
    path = safe_join(root, ref)
    payload: dict[str, Any] = {
        "status": "present" if path.exists() and path.is_file() else "missing_artifact",
        "run_id": root.name,
        "ref": ref,
        "content_type": mimetypes.guess_type(str(path))[0] or "application/octet-stream",
        "data_url": None,
        "read_guard": "run_root_only",
        "missing_files": [] if path.exists() and path.is_file() else [ref],
    }
    if path.exists() and path.is_file() and path.stat().st_size <= 5_000_000 and str(payload["content_type"]).startswith("image/"):
        payload["data_url"] = f"data:{payload['content_type']};base64,{base64.b64encode(path.read_bytes()).decode('ascii')}"
    return payload


def load_round2_action_trace(repo_root: Path, artifact_root: Path, run_id: str | None, candidate: str, transition_id: str) -> dict[str, Any]:
    if not candidate or not transition_id:
        raise ValueError("candidate and transition id are required")
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("action_trace", round2_base(repo_root) / (run_id or "latest"), ["candidate_outputs/*.jsonl"])
    safe_candidate = safe_candidate_id(candidate)
    path = first_existing_path(root, round2_candidate_output_refs(safe_candidate))
    row = find_jsonl_row(path, transition_id, ("transition_id",)) if path else None
    trace = value_from_dict(row, "action_trace") or value_from_dict(row, "proposed_action_trace") or value_from_dict(row, "trace")
    return {
        "status": "present" if trace else "missing_artifact",
        "run_id": root.name,
        "candidate_id": safe_candidate,
        "transition_id": transition_id,
        "read_only": True,
        "allowed_action_types": ["no_action", "inspect_ref", "read_evidence_ref", "proposed_next_observation_hint"],
        "trace": trace,
        "artifact_refs": {"candidate_output": relative_ref(root, path) if path else None},
        "missing_files": [] if trace else [f"candidate_outputs/{safe_candidate}.jsonl"],
    }


def load_round2_dependency(repo_root: Path, artifact_root: Path, run_id: str | None, candidate: str) -> dict[str, Any]:
    if not candidate:
        raise ValueError("candidate is required")
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("dependency", round2_base(repo_root) / (run_id or "latest"), [f"candidate_manifests/{candidate}.json"])
    safe_candidate = safe_candidate_id(candidate)
    manifest = first_optional_json(root, (f"candidate_manifests/{safe_candidate}.json", f"probe_results/{safe_candidate}.json"))
    dependency_status = str(value_from_dict(manifest, "dependency_status") or value_from_dict(manifest, "probe_status") or value_from_dict(manifest, "status") or "unknown")
    integrated = bool(value_from_dict(manifest, "integrated"))
    return {
        "status": "present" if manifest else "missing_artifact",
        "run_id": root.name,
        "candidate_id": safe_candidate,
        "dependency_status": dependency_status,
        "integrated": integrated,
        "manifest": manifest,
        "artifact_refs": {"manifest": existing_first_relative_ref(root, (f"candidate_manifests/{safe_candidate}.json", f"probe_results/{safe_candidate}.json"))},
        "missing_files": [] if manifest else [f"candidate_manifests/{safe_candidate}.json"],
    }


def find_round2_evaluation_row(path: Path | None, transition_id: str, candidate_id: str | None) -> dict[str, Any] | None:
    if path is None or not path.exists():
        return None
    fallback: dict[str, Any] | None = None
    for row in read_jsonl(path, 100_000):
        if str(row.get("transition_id")) != transition_id:
            continue
        if fallback is None:
            fallback = row
        if candidate_id and str(row.get("candidate_id")) == candidate_id:
            return row
    return fallback


def round2_state_values(state: Any) -> dict[str, float]:
    if not isinstance(state, dict):
        return {}
    values = state.get("values")
    if not isinstance(values, dict):
        return {}
    result: dict[str, float] = {}
    for key, value in values.items():
        if isinstance(value, bool):
            result[str(key)] = 1.0 if value else 0.0
        elif isinstance(value, (int, float)):
            result[str(key)] = float(value)
    return result


def round2_dimension_errors(candidate_input: Any, gold: Any, prediction: Any) -> list[dict[str, Any]]:
    state_t = round2_state_values(value_from_dict(candidate_input, "state_t"))
    actual = round2_state_values(value_from_dict(gold, "actual_state_t1"))
    predicted = round2_state_values(value_from_dict(prediction, "predicted_state_t1"))
    rows: list[dict[str, Any]] = []
    for key in sorted(set(state_t) | set(actual) | set(predicted)):
        actual_value = actual.get(key)
        predicted_value = predicted.get(key)
        rows.append(
            {
                "dimension": key,
                "state_t": state_t.get(key),
                "actual_state_t1": actual_value,
                "predicted_state_t1": predicted_value,
                "abs_error": abs(float(predicted_value) - float(actual_value)) if predicted_value is not None and actual_value is not None else None,
                "actual_delta_from_t": abs(float(actual_value) - float(state_t[key])) if actual_value is not None and key in state_t else None,
            }
        )
    rows.sort(key=lambda row: float(row.get("abs_error") or 0.0), reverse=True)
    return rows


def round2_transition_diagnostics(
    root: Path,
    transition_id: str,
    candidate_id: str | None,
    transition: dict[str, Any] | None,
    candidate_input: dict[str, Any] | None,
    gold: dict[str, Any] | None,
    prediction: dict[str, Any] | None,
    eval_row: dict[str, Any] | None,
    artifact_refs: dict[str, str | None],
) -> dict[str, Any]:
    strata = value_from_dict(transition, "mechanical_strata") or value_from_dict(candidate_input, "mechanical_strata") or {}
    observation = value_from_dict(candidate_input, "observation_t") or value_from_dict(transition, "observation_t") or {}
    ocr_ref = value_from_dict(observation, "ocr_ref") or {}
    visual_ref = value_from_dict(observation, "visual_ref") or {}
    window_ref = value_from_dict(observation, "window_ref") or {}
    dimension_errors = round2_dimension_errors(candidate_input, gold, prediction)
    persistence_prediction = find_jsonl_row(root / "candidate_outputs" / "persistence.jsonl", transition_id, ("transition_id",))
    persistence_errors = round2_dimension_errors(candidate_input, gold, persistence_prediction)
    selected_error = value_from_dict(eval_row, "one_step_error") or value_from_dict(eval_row, "error_decomposition", "state_values_l1_mean")
    persistence_error = None
    if persistence_errors:
        values = [float(row["abs_error"]) for row in persistence_errors if row.get("abs_error") is not None]
        persistence_error = sum(values) / len(values) if values else None
    artifact_chain = {
        key: {"ref": ref, "present": bool(ref)}
        for key, ref in artifact_refs.items()
    }
    return {
        "schema_version": "cozmio_round2_transition_diagnostics_v1",
        "transition_id": transition_id,
        "candidate_id": candidate_id,
        "slice_truth": strata,
        "source_evidence": {
            "timestamp_gap_ms": value_from_dict(candidate_input, "timestamp_gap_ms") or value_from_dict(transition, "timestamp_gap_ms"),
            "sequence_index": value_from_dict(candidate_input, "sequence_index") or value_from_dict(transition, "sequence_index"),
            "ocr_char_count": value_from_dict(ocr_ref, "char_count"),
            "ocr_line_count": value_from_dict(ocr_ref, "line_count"),
            "visual_evidence_present": value_from_dict(visual_ref, "visual_evidence_present"),
            "visual_hash": value_from_dict(visual_ref, "visual_hash"),
            "window_title_length": value_from_dict(window_ref, "window_title_length"),
            "process_name": value_from_dict(window_ref, "process_name"),
        },
        "persistence_comparison": {
            "selected_candidate_error": selected_error,
            "persistence_error": persistence_error,
            "selected_beats_persistence": bool(selected_error is not None and persistence_error is not None and float(selected_error) < float(persistence_error)),
        },
        "state_dimension_errors": dimension_errors,
        "top_changed_dimensions": sorted(dimension_errors, key=lambda row: float(row.get("actual_delta_from_t") or 0.0), reverse=True)[:8],
        "artifact_chain": artifact_chain,
    }


def load_round2_artifact(repo_root: Path, artifact_root: Path, run_id: str | None, ref: str) -> dict[str, Any]:
    if not ref:
        raise ValueError("ref is required")
    validate_relative_artifact_ref(ref)
    root = resolve_round2_root(repo_root, artifact_root, run_id)
    if root is None:
        return missing_round2_payload("artifact", round2_base(repo_root) / (run_id or "latest"), [ref])
    path = safe_join(root, ref)
    if not path.exists() or not path.is_file():
        return missing_round2_payload("artifact", root, [ref])
    content_type = mimetypes.guess_type(str(path))[0] or "text/plain"
    if path.suffix == ".json":
        body: Any = read_json(path)
    elif path.suffix == ".jsonl":
        body = {"records": read_jsonl(path, 1000)}
    elif content_type.startswith("image/") and path.stat().st_size <= 5_000_000:
        body = {"data_url": f"data:{content_type};base64,{base64.b64encode(path.read_bytes()).decode('ascii')}"}
    else:
        body = path.read_text(encoding="utf-8", errors="replace")
    return {"status": "present", "run_id": root.name, "ref": relative_ref(root, path), "content_type": content_type, "body": body, "read_guard": "run_root_only"}


def missing_round2_payload(kind: str, root: Path, missing_files: list[str]) -> dict[str, Any]:
    return {
        "status": "artifact_missing",
        "kind": kind,
        "run_id": root.name,
        "artifact_root": str(root),
        "source_mode": "server",
        "missing_files": missing_files,
        "runs": [],
        "candidates": [],
        "entries": [],
        "failure_findings": [],
        "coverage_insufficient": True,
        "detail": "No Round 2 artifact root was found under verification/worldbench/round2_eventful_external/latest.",
    }


def round2_missing_refs(root: Path) -> list[str]:
    refs = [
        "run_manifest.json",
        "source_inventory.json",
        "eventful_transition_dataset.jsonl",
        "leaderboard.json",
        "strata_scores.json",
        "evaluation_vector_schema.json",
        "metric_variant_scores.json",
        "per_feature_error_by_candidate.json",
        "candidate_value_diff_summary.json",
        "persistence_trap_diagnostics.json",
        "failure_findings.json",
        "verify_round2_report.json",
    ]
    return [ref for ref in refs if not (root / ref).exists()]


def round2_artifact_refs(root: Path) -> dict[str, str | None]:
    refs = (
        "run_manifest.json",
        "source_inventory.json",
        "eventful_strata_report.json",
        "eventful_quota_report.json",
        "eventful_transition_dataset.jsonl",
        "leaderboard.json",
        "strata_scores.json",
        "evaluation_vector_schema.json",
        "metric_variant_scores.json",
        "per_feature_error_by_candidate.json",
        "candidate_value_diff_summary.json",
        "persistence_trap_diagnostics.json",
        "failure_findings.json",
        "verify_round2_report.json",
    )
    return {ref.removesuffix(".json").removesuffix(".jsonl"): existing_relative_ref(root, root / ref) for ref in refs}


def round2_artifact_completeness(root: Path) -> list[dict[str, Any]]:
    return [{"label": label.replace("_", " "), "ref": ref, "status": "present" if (root / ref).exists() else "missing"} for label, ref in round2_artifact_refs(root).items()]


def normalize_round2_thinker_gate(value: Any) -> dict[str, Any]:
    row = value if isinstance(value, dict) else {}
    return {"locked": row.get("locked") is not False, "reason": str(row.get("reason") or "Round 2 keeps Thinker locked; no live LLM calls are part of this lab view."), "raw": value}


def load_round2_failure_findings(root: Path) -> list[dict[str, Any]]:
    value = read_optional_json(root / "failure_findings.json")
    if isinstance(value, list):
        return [item if isinstance(item, dict) else {"finding_id": str(item)} for item in value]
    if isinstance(value, dict):
        rows = value.get("findings") or value.get("failure_findings")
        if isinstance(rows, list):
            return [item if isinstance(item, dict) else {"finding_id": str(item)} for item in rows]
        return [{"finding_id": key, **child} if isinstance(child, dict) else {"finding_id": key, "detail": str(child)} for key, child in value.items()]
    return []


def normalize_round2_candidate(value: dict[str, Any], candidate_id: str, root: Path, manifest_ref: str | None) -> dict[str, Any]:
    dependency_status = str(value_from_dict(value, "dependency_status") or value_from_dict(value, "probe_status") or value_from_dict(value, "status") or "unknown")
    return {
        **value,
        "candidate_id": candidate_id,
        "display_name": str(value_from_dict(value, "display_name") or candidate_display_name(candidate_id, None)),
        "status": str(value_from_dict(value, "status") or dependency_status),
        "dependency_status": dependency_status,
        "integrated": bool(value_from_dict(value, "integrated")),
        "artifact_refs": {**(value.get("artifact_refs") if isinstance(value.get("artifact_refs"), dict) else {}), "manifest": manifest_ref, "output": existing_first_relative_ref(root, round2_candidate_output_refs(candidate_id))},
    }


def normalize_round2_leaderboard_entries(leaderboard: Any, strata: Any, stratum: str | None) -> list[dict[str, Any]]:
    rows = as_records(value_from_dict(leaderboard, "entries") or value_from_dict(leaderboard, "leaderboard") or leaderboard)
    if not rows:
        rows = as_records(value_from_dict(strata, "entries") or value_from_dict(strata, "rows") or strata)
    entries: list[dict[str, Any]] = []
    for index, row in enumerate(rows):
        candidate_id = str(value_from_dict(row, "candidate_id") or value_from_dict(row, "candidate") or f"candidate-{index}")
        selected_score = value_from_dict(row, stratum) if stratum else None
        entries.append(
            {
                **row,
                "candidate_id": candidate_id,
                "display_name": str(value_from_dict(row, "display_name") or candidate_display_name(candidate_id, None)),
                "status": str(value_from_dict(row, "status") or "unknown"),
                "dependency_status": str(value_from_dict(row, "dependency_status") or value_from_dict(row, "probe_status") or "unknown"),
                "integrated": bool(value_from_dict(row, "integrated")),
                "eventful_primary_score": value_from_dict(row, "eventful_primary_score") or value_from_dict(row, "primary_score"),
                "selected_stratum_score": selected_score,
                "one_step_error": value_from_dict(row, "one_step_error"),
                "five_step_error": value_from_dict(row, "five_step_error") or value_from_dict(row, "rollout_5_step_error"),
            }
        )
    entries.sort(key=lambda row: float(row.get("eventful_primary_score") or row.get("selected_stratum_score") or row.get("one_step_error") or 999999))
    return entries


def as_records(value: Any) -> list[dict[str, Any]]:
    if isinstance(value, list):
        return [item for item in value if isinstance(item, dict)]
    if isinstance(value, dict):
        return [{"candidate_id": key, **child} if isinstance(child, dict) else {"candidate_id": key, "value": child} for key, child in value.items()]
    return []


def round2_candidate_output_refs(candidate: str | None) -> tuple[str, ...]:
    safe = safe_candidate_id(candidate or "")
    return (f"candidate_outputs/{safe}.jsonl", f"candidate_logs/{safe}.jsonl", f"probe_outputs/{safe}.jsonl")


def validate_relative_artifact_ref(ref: str) -> None:
    path = Path(ref)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError("artifact ref must be relative and must not contain parent traversal")


def first_round2_candidate_id(root: Path) -> str | None:
    leaderboard = normalize_round2_leaderboard_entries(read_optional_json(root / "leaderboard.json"), read_optional_json(root / "strata_scores.json"), None)
    if leaderboard:
        return str(leaderboard[0].get("candidate_id"))
    manifest_dir = root / "candidate_manifests"
    first = next(iter(sorted(manifest_dir.glob("*.json"))), None) if manifest_dir.exists() else None
    return first.stem if first else None


def missing_predictive_round1_payload(kind: str, root: Path, missing_files: list[str]) -> dict[str, Any]:
    return {
        "status": "artifact_missing",
        "kind": kind,
        "run_id": root.name,
        "artifact_root": str(root),
        "source_mode": "server",
        "missing_files": missing_files,
        "runs": [],
        "candidates": [],
        "error_spikes": [],
        "failure_findings": [],
        "detail": "No Predictive Round 1 artifact root was found under verification/worldbench/predictive_round1.",
    }


def predictive_round1_missing_refs(root: Path) -> list[str]:
    refs = [
        "run_manifest.json",
        "source_inventory.json",
        "coverage_report.json",
        "transition_dataset.jsonl",
        "strata_scores.json",
        "scores.json",
        "failure_findings.json",
        "llm_thinker_gate.json",
    ]
    return [ref for ref in refs if first_existing_path(root, (ref, f"results/{ref}")) is None]


def predictive_round1_artifact_completeness(root: Path) -> list[dict[str, Any]]:
    refs = [
        ("run manifest", "run_manifest.json"),
        ("source inventory", "source_inventory.json"),
        ("coverage report", "coverage_report.json"),
        ("transition dataset", "transition_dataset.jsonl"),
        ("visual sidecars", "visual_sidecars.jsonl"),
        ("scores", "scores.json"),
        ("strata scores", "strata_scores.json"),
        ("learning curves", "learning_curves.json"),
        ("failure findings", "failure_findings.json"),
        ("Thinker lock", "llm_thinker_gate.json"),
    ]
    return [
        {
            "label": label,
            "ref": ref,
            "status": "present" if first_existing_path(root, (ref, f"results/{ref}", f"visual/{ref}")) else "missing",
        }
        for label, ref in refs
    ]


def flatten_round1_source_inventory(inventory: Any, coverage: Any) -> dict[str, Any]:
    flat: dict[str, Any] = {}
    if isinstance(coverage, dict):
        flat.update(coverage)
    embedded_coverage = value_from_dict(inventory, "coverage_report")
    if isinstance(embedded_coverage, dict):
        flat.update({key: value for key, value in embedded_coverage.items() if key not in flat})
    if isinstance(inventory, dict):
        for key in ("data_root", "generated_at"):
            if key in inventory:
                flat.setdefault(key, inventory[key])
    return flat


def normalize_round1_learning_curves(value: Any) -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    if isinstance(value, list):
        return [item for item in value if isinstance(item, dict)]
    if not isinstance(value, dict):
        return rows
    candidates = value.get("candidates")
    if isinstance(candidates, dict):
        for candidate_id, curve in candidates.items():
            if not isinstance(curve, list):
                continue
            for item in curve:
                if isinstance(item, dict):
                    rows.append({"candidate_id": str(candidate_id), **item})
        return rows
    for key, curve in value.items():
        if isinstance(curve, list):
            for item in curve:
                if isinstance(item, dict):
                    rows.append({"curve": str(key), **item})
    return rows


def first_existing_mapping(*values: Any) -> dict[str, Any]:
    for value in values:
        if isinstance(value, dict):
            return value
    return {}


def first_number(*mappings: Any, keys: tuple[str, ...]) -> float | None:
    for mapping in mappings:
        if not isinstance(mapping, dict):
            continue
        for key in keys:
            number = number_or_none(mapping.get(key))
            if number is not None:
                return number
    return None


def round1_candidate_rank_key(candidate: dict[str, Any]) -> tuple[int, float, str]:
    value = number_or_none(candidate.get("one_step_error"))
    return (0 if value is not None else 1, value if value is not None else 1_000_000.0, str(candidate.get("candidate_id") or ""))


def predictive_round1_candidates(root: Path, scores: Any, strata: Any) -> list[dict[str, Any]]:
    rows = leaderboard_entries(scores) or leaderboard_entries(strata)
    if not rows:
        pred_dir = first_existing_dir(root, ("results/candidate_predictions", "candidate_predictions", "candidate_outputs"))
        rows = [
            {"candidate_id": path.stem, "status": "predictions_present"}
            for path in sorted(pred_dir.glob("*.jsonl"))
            if not path.stem.endswith("_learning_curve")
        ] if pred_dir.exists() else []
    candidates = []
    for index, row in enumerate(rows):
        candidate_id = str(row.get("candidate_id") or row.get("id") or row.get("name") or f"candidate-{index}")
        metrics = value_from_dict(row, "metrics") if isinstance(value_from_dict(row, "metrics"), dict) else {}
        all_stratum = value_from_dict(row, "strata", "all") if isinstance(value_from_dict(row, "strata", "all"), dict) else {}
        changed_stratum = first_existing_mapping(
            value_from_dict(row, "strata", "window_or_source_switch"),
            value_from_dict(row, "strata", "ocr_change"),
            value_from_dict(row, "strata", "visual_descriptor_change"),
            value_from_dict(row, "strata", "high_field_delta"),
        )
        manifest = first_optional_json(
            root,
            (
                f"candidate_manifests/{candidate_id}.json",
                f"results/candidate_manifests/{candidate_id}.json",
                f"results/candidate_fit_reports/{candidate_id}.json",
            ),
        )
        learned_dynamics = row.get("learned_dynamics")
        if learned_dynamics is None and isinstance(manifest, dict):
            learned_dynamics = manifest.get("learned_dynamics")
        candidates.append(
            {
                **row,
                "candidate_id": candidate_id,
                "display_name": candidate_display_name(candidate_id, row.get("display_name") or value_from_dict(manifest, "display_name") or row.get("label") or row.get("name")),
                "status": str(row.get("status") or row.get("result_status") or value_from_dict(manifest, "status") or "unknown"),
                "one_step_error": first_number(row, metrics, all_stratum, keys=("one_step_error", "primary_error", "test_error", "one_step_error_mean")),
                "five_step_error": first_number(row, metrics, all_stratum, keys=("five_step_error", "rollout_error", "five_step_error_mean", "rollout_5_step_mean")),
                "changed_transition_error": first_number(row, changed_stratum, keys=("changed_transition_error", "one_step_error_mean", "primary_error")),
                "copy_rate": first_number(row, metrics, all_stratum, keys=("copy_rate",)),
                "learned_dynamics": learned_dynamics,
                "sample_count": first_number(row, metrics, all_stratum, keys=("sample_count", "n", "count")),
            }
        )
    return sorted(candidates, key=round1_candidate_rank_key)


def summarize_round1_strata_map(strata: dict[str, Any]) -> list[dict[str, Any]]:
    summary: list[dict[str, Any]] = []
    for stratum, candidate_scores in strata.items():
        if not isinstance(candidate_scores, dict):
            continue
        scored = [
            (candidate_id, metrics)
            for candidate_id, metrics in candidate_scores.items()
            if isinstance(metrics, dict) and number_or_none(metrics.get("one_step_error_mean")) is not None
        ]
        if not scored:
            continue
        winner_id, winner_metrics = min(scored, key=lambda item: float(item[1].get("one_step_error_mean") or 1_000_000.0))
        winner_error = number_or_none(winner_metrics.get("one_step_error_mean"))
        persistence_error = number_or_none(value_from_dict(candidate_scores, "persistence", "one_step_error_mean"))
        improvement: float | None = None
        if winner_error is not None and persistence_error not in (None, 0):
            improvement = (persistence_error - winner_error) / persistence_error
        summary.append(
            {
                "stratum": str(stratum),
                "winner_candidate_id": str(winner_id),
                "sample_count": number_or_none(winner_metrics.get("sample_count")),
                "one_step_error": winner_error,
                "improvement_vs_persistence": improvement,
                "copy_rate": number_or_none(winner_metrics.get("copy_rate")),
                "candidate_count": len(scored),
            }
        )
    return sorted(summary, key=lambda item: str(item.get("stratum") or ""))


def summarize_strata(data: Any) -> list[dict[str, Any]]:
    rows = leaderboard_entries(data)
    if rows:
        return rows
    if isinstance(data, dict):
        strata = data.get("strata")
        if isinstance(strata, dict):
            return summarize_round1_strata_map(strata)
        summary = []
        for key, value in data.items():
            if isinstance(value, dict):
                summary.append({"stratum": key, **value})
        return summary
    return []


def normalize_failure_findings(value: Any) -> list[dict[str, Any]]:
    def normalize(item: dict[str, Any]) -> dict[str, Any]:
        code = str(item.get("finding_id") or item.get("code") or item.get("failure_id") or "finding")
        return {
            **item,
            "finding_id": str(item.get("finding_id") or code),
            "title": str(item.get("title") or code),
            "status": str(item.get("status") or "recorded"),
            "detail": str(item.get("detail") or item.get("reason") or item.get("description") or code),
        }

    if isinstance(value, list):
        return [normalize(item) for item in value if isinstance(item, dict)]
    if isinstance(value, dict):
        for key in ("findings", "failures", "records", "items"):
            rows = value.get(key)
            if isinstance(rows, list):
                return [normalize(item) for item in rows if isinstance(item, dict)]
        return [normalize(value)]
    return []


def normalize_thinker_gate(value: Any) -> dict[str, Any]:
    if isinstance(value, dict):
        return {
            "locked": bool(value.get("locked", True)),
            "reason": str(value.get("reason") or value.get("detail") or "terrain is not eligible for LLM active-inference A/B"),
            "raw": value,
        }
    return {
        "locked": True,
        "reason": "llm_thinker_gate.json missing; Thinker A/B remains locked for this UI surface",
        "raw": None,
    }


def normalize_round1_error_spike(row: dict[str, Any]) -> dict[str, Any]:
    candidate_id = str(row.get("candidate_id") or row.get("candidate") or "unknown")
    error = number_or_none(row.get("error") or row.get("one_step_error") or row.get("weighted_normalized_error") or row.get("primary_error"))
    return {
        "transition_id": str(row.get("transition_id")),
        "candidate_id": candidate_id,
        "display_name": candidate_display_name(candidate_id, row.get("display_name")),
        "timestamp_ms": row.get("timestamp_ms"),
        "error": error if error is not None else 0,
        "stratum": row.get("stratum") or row.get("split") or value_from_dict(row, "mechanical_strata", "all"),
        "visual_ref": row.get("visual_ref") or value_from_dict(row, "source_refs", "visual_ref"),
        "artifact_ref": "results/evaluation_trace.jsonl",
    }


def synthesize_round1_error_spikes(root: Path) -> list[dict[str, Any]]:
    transitions = {
        str(row.get("transition_id")): row
        for row in read_jsonl(root / "transition_dataset.jsonl", 10000)
        if row.get("transition_id")
    }
    pred_dir = first_existing_dir(root, ("candidate_outputs", "candidate_predictions", "results/candidate_predictions"))
    if not pred_dir.exists():
        return []
    spikes: list[dict[str, Any]] = []
    for path in sorted(pred_dir.glob("*.jsonl")):
        candidate_id = path.stem
        for prediction in read_jsonl(path, 10000):
            transition_id = str(prediction.get("transition_id") or "")
            transition = transitions.get(transition_id)
            if not transition:
                continue
            error = round1_state_error(
                prediction.get("predicted_state_t1") or prediction.get("state_pred"),
                transition.get("actual_state_t1"),
            )
            spikes.append(
                {
                    "transition_id": transition_id,
                    "candidate_id": candidate_id,
                    "display_name": candidate_display_name(candidate_id, prediction.get("display_name")),
                    "timestamp_ms": transition.get("timestamp_ms") or value_from_dict(transition, "source_refs", "source_timestamp_ms"),
                    "error": error,
                    "stratum": first_round1_stratum(transition),
                    "visual_ref": first_visual_ref(transition, prediction),
                    "artifact_ref": relative_ref(root, path),
                }
            )
    return spikes


def round1_state_error(predicted: Any, actual: Any) -> float:
    pred_values = round1_state_values(predicted)
    actual_values = round1_state_values(actual)
    keys = sorted(set(pred_values) & set(actual_values))
    if not keys:
        return 0.0
    scale = max(sum(abs(actual_values[key]) for key in keys) / len(keys), 1.0)
    return sum(abs(pred_values[key] - actual_values[key]) for key in keys) / len(keys) / scale


def round1_state_values(value: Any) -> dict[str, float]:
    if not isinstance(value, dict):
        return {}
    values = value.get("values")
    if isinstance(values, dict):
        return {str(key): float(number) for key, number in values.items() if number_or_none(number) is not None}
    return {str(key): float(number) for key, number in value.items() if number_or_none(number) is not None}


def first_round1_stratum(transition: dict[str, Any]) -> str:
    strata = transition.get("mechanical_strata")
    if isinstance(strata, dict):
        for key in ("window_or_source_switch", "ocr_change", "visual_descriptor_change", "high_field_delta", "visual_ref_present"):
            value = strata.get(key)
            if value and value not in {"no", "same_or_missing"}:
                return key
    return "all"


def first_candidate_id(root: Path) -> str | None:
    candidates = predictive_round1_candidates(root, first_optional_json(root, ("scores.json", "results/scores.json")), None)
    return str(candidates[0]["candidate_id"]) if candidates else None


def first_visual_ref(*values: Any) -> str | None:
    keys = ("visual_ref", "image_ref", "visual_feature_ref")
    stack = [value for value in values if value is not None]
    while stack:
        value = stack.pop(0)
        if isinstance(value, dict):
            for key in keys:
                candidate = value.get(key)
                if isinstance(candidate, str) and candidate:
                    return candidate
            stack.extend(value.values())
        elif isinstance(value, list):
            stack.extend(value)
    return None


def find_visual_sidecar(root: Path, ref: str) -> dict[str, Any] | None:
    for path in (
        root / "visual_sidecars.jsonl",
        root / "visual" / "visual_sidecars.jsonl",
        root / "results" / "visual_sidecars.jsonl",
    ):
        for row in read_jsonl(path, 10000):
            if ref in {str(row.get("visual_ref") or ""), str(row.get("image_ref") or ""), str(row.get("visual_feature_ref") or "")}:
                return row
    return None


def missing_round1_transition_refs(root: Path, candidate: str | None, transition_id: str) -> list[str]:
    missing = []
    if not find_jsonl_row(root / "transition_dataset.jsonl", transition_id, ("transition_id",)):
        missing.append("transition_dataset.jsonl")
    if not find_transition_in_splits(root / "candidate_inputs", transition_id):
        missing.append("candidate_inputs/<split>.jsonl")
    if not find_transition_in_splits(root / "gold", transition_id):
        missing.append("gold/<split>.jsonl")
    if candidate and first_existing_path(root, candidate_prediction_refs(candidate)) is None:
        missing.append(candidate_prediction_refs(candidate)[-1])
    return missing


def candidate_prediction_refs(candidate: str) -> tuple[str, ...]:
    return (
        f"results/candidate_predictions/{candidate}.jsonl",
        f"candidate_predictions/{candidate}.jsonl",
        f"candidate_outputs/{candidate}.jsonl",
    )


def first_optional_json(root: Path, refs: tuple[str, ...]) -> Any:
    path = first_existing_path(root, refs)
    return read_json(path) if path else None


def first_existing_path(root: Path, refs: tuple[str, ...]) -> Path | None:
    for ref in refs:
        path = safe_join(root, ref)
        if path.exists():
            return path
    return None


def first_existing_dir(root: Path, refs: tuple[str, ...]) -> Path:
    for ref in refs:
        path = safe_join(root, ref)
        if path.exists() and path.is_dir():
            return path
    return root / refs[-1]


def safe_data_root_join(run_root: Path, ref: str) -> Path | None:
    run_manifest = read_optional_json(run_root / "run_manifest.json")
    data_root_text = value_from_dict(run_manifest, "data_root")
    if not isinstance(data_root_text, str) or not data_root_text:
        return None
    relative = Path(ref)
    if relative.is_absolute() or ".." in relative.parts:
        raise ValueError("visual ref must be relative to the declared data root")
    data_root = Path(data_root_text).resolve()
    target = (data_root / relative).resolve()
    if not _is_under(target, data_root):
        raise ValueError("visual ref must stay under the declared data root")
    return target


def existing_first_relative_ref(root: Path, refs: tuple[str, ...]) -> str | None:
    path = first_existing_path(root, refs)
    return relative_ref(root, path) if path else None


def section(title: str, artifact: Path | None, body: Any) -> dict[str, Any]:
    present = body is not None and artifact is not None and artifact.exists()
    return {
        "title": title,
        "status": "present" if present else "missing",
        "artifact_ref": str(artifact) if artifact else None,
        "body": body,
    }


def read_json(path: Path) -> Any:
    if not _is_under(path.resolve(), path.parent.resolve()):
        raise ValueError("invalid artifact path")
    with path.open("r", encoding="utf-8") as handle:
        return json.load(handle)


def read_jsonl(path: Path, max_rows: int) -> list[dict[str, Any]]:
    if not path.exists():
        return []
    rows: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as handle:
        for line in handle:
            if len(rows) >= max_rows:
                break
            text = line.strip()
            if not text:
                continue
            try:
                value = json.loads(text)
            except json.JSONDecodeError:
                rows.append({"status": "json_decode_error", "raw_line_ref": f"{path.name}:{len(rows) + 1}"})
                continue
            if isinstance(value, dict):
                rows.append(value)
    return rows


def find_row(rows: list[dict[str, Any]], needle: str, keys: tuple[str, ...]) -> dict[str, Any] | None:
    for row in rows:
        for key in keys:
            if needle and str(row.get(key, "")) == needle:
                return row
    return rows[0] if rows else None


def latest_snapshot(root: Path) -> Path | None:
    return latest_json(root, "field_snapshot_*.json")


def latest_json(root: Path, pattern: str) -> Path | None:
    files = sorted(root.glob(pattern), key=lambda p: p.stat().st_mtime)
    return files[-1] if files else None


def missing_field_snapshot(root: Path, tick: str) -> dict[str, Any]:
    return {
        "status": "missing_artifact",
        "artifact_root": str(root),
        "tick": tick,
        "cells": 10000,
        "energy": [],
        "activation": [],
        "prediction_error": [],
        "stability": [],
        "drift": [],
        "missing_files": ["field_snapshot_<tick>.json"],
    }


def missing_manifest_refs(root: Path, manifest: dict[str, Any]) -> list[str]:
    refs = []
    for key in ("raw_activity_log_ref", "disturbance_trace_ref", "recovery_marker_index"):
        value = manifest.get(key)
        if isinstance(value, str) and value and not (root / value).exists():
            refs.append(value)
    return refs


def bakeoff_base(repo_root: Path) -> Path:
    return (repo_root / "verification" / "worldbench" / "bakeoff").resolve()


def resolve_bakeoff_root(repo_root: Path, artifact_root: Path, run_id: str | None) -> Path | None:
    candidates: list[Path] = []
    if run_id:
        candidates.append(bakeoff_base(repo_root) / safe_run_id(run_id))
    if is_bakeoff_run_root(artifact_root):
        candidates.append(artifact_root)
    base = bakeoff_base(repo_root)
    if base.exists():
        run_dirs = [path for path in base.iterdir() if path.is_dir() and is_bakeoff_run_root(path)]
        run_dirs.sort(key=lambda path: path.stat().st_mtime, reverse=True)
        candidates.extend(run_dirs)
    for candidate in candidates:
        resolved = candidate.resolve()
        if _is_under(resolved, base) or _is_under(resolved, artifact_root):
            if is_bakeoff_run_root(resolved):
                return resolved
    return None


def is_bakeoff_run_root(path: Path) -> bool:
    return any(
        (path / ref).exists()
        for ref in (
            "dataset_manifest.json",
            "transition_dataset.jsonl",
            "results/leaderboard.json",
            "leaderboard.json",
            "candidate_inputs/test.jsonl",
        )
    )


def missing_bakeoff_manifest(root: Path, missing_files: list[str]) -> dict[str, Any]:
    return {
        "status": "artifact_missing",
        "run_id": root.name,
        "artifact_root": str(root),
        "source_mode": "server",
        "created_at": _now(),
        "candidate_count": 0,
        "artifact_completeness": artifact_completeness(root),
        "missing_files": missing_files,
        "detail": "No bakeoff artifact root was found under verification/worldbench/bakeoff.",
    }


def missing_bakeoff_payload(kind: str, root: Path, missing_files: list[str]) -> dict[str, Any]:
    return {
        "status": "artifact_missing",
        "kind": kind,
        "run_id": root.name,
        "artifact_root": str(root),
        "missing_files": missing_files,
        "records": [],
        "entries": [],
        "candidates": [],
        "spikes": [],
        "detail": "Bakeoff artifact is missing; run the bakeoff dataset/evaluator pipeline to populate this endpoint.",
    }


def artifact_completeness(root: Path) -> list[dict[str, Any]]:
    refs = [
        ("dataset manifest", "dataset_manifest.json"),
        ("sealed splits", "splits.json"),
        ("test candidate input", "candidate_inputs/test.jsonl"),
        ("test gold state", "gold/test_state_t1.jsonl"),
        ("leaderboard", "results/leaderboard.json"),
        ("evaluation trace", "results/evaluation_trace.jsonl"),
        ("efficiency", "results/efficiency.json"),
    ]
    return [
        {
            "label": label,
            "ref": ref,
            "status": "present" if safe_join(root, ref).exists() else "missing",
        }
        for label, ref in refs
    ]


def leaderboard_entries(data: Any) -> list[dict[str, Any]]:
    if isinstance(data, list):
        return [item for item in data if isinstance(item, dict)]
    if isinstance(data, dict):
        for key in ("entries", "leaderboard", "candidates", "rows", "results"):
            value = data.get(key)
            if isinstance(value, list):
                return [item for item in value if isinstance(item, dict)]
            if isinstance(value, dict):
                return [
                    {"candidate_id": str(candidate_id), **item}
                    for candidate_id, item in value.items()
                    if isinstance(item, dict)
                ]
    return []


def normalize_leaderboard_entry(item: dict[str, Any]) -> dict[str, Any]:
    candidate_id = str(item.get("candidate_id") or item.get("id") or item.get("name") or "unknown")
    display_name = candidate_display_name(candidate_id, item.get("display_name") or item.get("label") or item.get("name"))
    status = str(item.get("status") or item.get("result_status") or ("failed" if item.get("failure") else "evaluated"))
    primary_error = number_or_none(
        item.get("primary_error")
        or item.get("primary_score")
        or item.get("one_step_error")
        or item.get("one_step_mean")
        or item.get("test_error")
    )
    rollout_error = number_or_none(item.get("rollout_error") or item.get("five_step_error"))
    return {
        **item,
        "candidate_id": candidate_id,
        "display_name": display_name,
        "status": status,
        "primary_error": primary_error,
        "rollout_error": rollout_error,
        "artifact_completeness": item.get("artifact_completeness") or item.get("portable_artifacts") or "unknown",
        "runtime_cost": item.get("runtime_cost") or item.get("elapsed_ms") or item.get("wall_clock_ms") or item.get("wall_clock_seconds"),
        "friction": item.get("friction") or item.get("dependency_fail_count") or item.get("candidate_failure"),
    }


def normalize_error_spike(row: dict[str, Any]) -> dict[str, Any]:
    candidate_id = str(row.get("candidate_id") or row.get("candidate") or "unknown")
    error = number_or_none(
        row.get("error")
        or row.get("primary_error")
        or row.get("weighted_normalized_error")
        or row.get("one_step_error")
    )
    return {
        "transition_id": str(row.get("transition_id")),
        "candidate_id": candidate_id,
        "display_name": candidate_display_name(candidate_id, row.get("display_name")),
        "tick": row.get("tick") or row.get("tick_t"),
        "error": error if error is not None else 0,
        "source_ref": value_from_dict(row, "source_refs", "raw") or row.get("source_ref"),
        "channel_errors": row.get("channel_errors") or row.get("per_channel_error") or row.get("error_decomposition"),
        "artifact_ref": "results/evaluation_trace.jsonl",
    }


def candidate_display_name(candidate_id: str, value: Any) -> str:
    if candidate_id in {"candidate_a", "current_field_dynamics"}:
        return "Candidate A: Cozmio Field Prototype"
    if isinstance(value, str) and value.strip():
        return value
    return candidate_id.replace("_", " ").title()


def safe_run_id(run_id: str) -> str:
    if not run_id or any(ch not in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-" for ch in run_id):
        raise ValueError("run_id contains unsupported characters")
    return run_id


def safe_candidate_id(candidate: str) -> str:
    if not candidate or any(ch not in "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789._-" for ch in candidate):
        raise ValueError("candidate contains unsupported characters")
    return candidate


def safe_join(root: Path, ref: str) -> Path:
    path = Path(ref)
    if path.is_absolute() or ".." in path.parts:
        raise ValueError("artifact ref must be relative and must not contain parent traversal")
    target = (root / path).resolve()
    if not _is_under(target, root.resolve()):
        raise ValueError("artifact ref must stay under artifact root")
    return target


def read_optional_json(path: Path) -> Any:
    if not path.exists():
        return None
    return read_json(path)


def find_jsonl_row(path: Path, needle: str, keys: tuple[str, ...]) -> dict[str, Any] | None:
    return find_row(read_jsonl(path, 10000), needle, keys)


def find_transition_in_splits(root: Path, transition_id: str) -> dict[str, Any] | None:
    for path in sorted(root.glob("*.jsonl")) if root.exists() else []:
        row = find_jsonl_row(path, transition_id, ("transition_id",))
        if row:
            return row
    return None


def split_file_for_transition(root: Path, transition_id: str) -> Path | None:
    for path in sorted(root.glob("*.jsonl")) if root.exists() else []:
        if find_jsonl_row(path, transition_id, ("transition_id",)):
            return path
    return None


def find_raw_activity(root: Path, raw_ref: Any) -> dict[str, Any] | None:
    needle = str(raw_ref or "")
    if not needle:
        return None
    return find_row(read_jsonl(root / "raw_activity_log.jsonl", 10000), needle, ("source_ref", "activity_id", "raw_activity_id"))


def missing_prediction_refs(root: Path, candidate: str, transition_id: str) -> list[str]:
    missing = []
    if not (root / "results" / "candidate_predictions" / f"{candidate}.jsonl").exists():
        missing.append(f"results/candidate_predictions/{candidate}.jsonl")
    if not find_transition_in_splits(root / "candidate_inputs", transition_id):
        missing.append("candidate_inputs/<split>.jsonl")
    if not find_transition_in_splits(root / "gold", transition_id):
        missing.append("gold/<split>_state_t1.jsonl")
    if not (root / "results" / "evaluation_trace.jsonl").exists():
        missing.append("results/evaluation_trace.jsonl")
    return missing


def value_from_dict(value: Any, *keys: str) -> Any:
    current = value
    for key in keys:
        if not isinstance(current, dict):
            return None
        current = current.get(key)
    return current


def number_or_none(value: Any) -> float | None:
    try:
        if value is None:
            return None
        return float(value)
    except (TypeError, ValueError):
        return None


def existing_relative_ref(root: Path, path: Path) -> str | None:
    return relative_ref(root, path) if path.exists() else None


def relative_ref(root: Path, path: Path | None) -> str | None:
    if path is None:
        return None
    try:
        return path.resolve().relative_to(root.resolve()).as_posix()
    except ValueError:
        return None


def _resolve_under(repo_root: Path, path: Path) -> Path:
    resolved = (repo_root / path).resolve() if not path.is_absolute() else path.resolve()
    # Absolute paths are accepted as-is (the caller is responsible for
    # pointing at a legitimate data directory).  Relative paths must stay
    # under the repo root to prevent path traversal.
    if not path.is_absolute() and not _is_under(resolved, repo_root.resolve()):
        raise ValueError("relative artifact root must stay under repo root")
    return resolved


def _is_under(path: Path, root: Path) -> bool:
    try:
        path.relative_to(root)
        return True
    except ValueError:
        return False


def _safe_tick(tick: str) -> str:
    if not tick.isdigit():
        raise ValueError("tick must be a number or latest")
    return tick


def _first(query: dict[str, list[str]], key: str) -> str | None:
    vals = query.get(key)
    return vals[0] if vals else None


def _now() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())


def main() -> None:
    parser = argparse.ArgumentParser(description="Worldbench local artifact server")
    parser.add_argument("--repo-root", type=Path, default=Path("."))
    parser.add_argument("--artifact-root", type=Path, default=Path("verification/worldbench/latest"))
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--host", default="127.0.0.1")
    args = parser.parse_args()

    httpd = WorldbenchServer((args.host, args.port), Handler, args.repo_root, args.artifact_root)
    print(f"worldbench_server=http://{args.host}:{args.port}")
    print(f"artifact_root={httpd.artifact_root}")
    print(f"static_root={httpd.static_root}")
    httpd.serve_forever()


if __name__ == "__main__":
    main()
