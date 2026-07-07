#!/usr/bin/env python3
"""Stdlib Pebble D1 HTTP fixture server for RP-10 verification."""

from __future__ import annotations

import argparse
import json
import re
from functools import partial
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlparse


class PebbleFixtureHandler(BaseHTTPRequestHandler):
    fixture_root: Path

    def __init__(self, *args, fixture_root: Path, **kwargs):
        self.fixture_root = fixture_root
        super().__init__(*args, **kwargs)

    def do_GET(self) -> None:
        parsed = urlparse(self.path)
        path = parsed.path.rstrip("/") or "/"

        if path == "/health":
            self._send_json({"status": "ok"})
            return
        if path == "/status":
            self._send_fixture("status.json")
            return
        if path == "/diagnostics":
            self._send_fixture("diagnostics.json")
            return
        if path == "/selftest":
            self._send_fixture("selftest.json")
            return
        if path == "/sessions":
            self._send_fixture("sessions.json")
            return

        match = re.fullmatch(r"/sessions/([^/]+)/events", path)
        if match:
            session_id = unquote(match.group(1))
            safe_id = re.sub(r"[^A-Za-z0-9_.-]", "_", session_id)
            self._send_fixture(f"events_{safe_id}.json")
            return

        match = re.fullmatch(r"/sessions/([^/]+)/audio/manifest", path)
        if match:
            session_id = unquote(match.group(1))
            safe_id = re.sub(r"[^A-Za-z0-9_.-]", "_", session_id)
            self._send_fixture(f"audio_manifest_{safe_id}.json")
            return

        match = re.fullmatch(r"/sessions/([^/]+)/audio/(chunk_[0-9]{4}\.raw)", path)
        if match:
            session_id = unquote(match.group(1))
            chunk_file = unquote(match.group(2))
            safe_id = re.sub(r"[^A-Za-z0-9_.-]", "_", session_id)
            self._send_binary_fixture(
                f"audio_chunk_{safe_id}_{chunk_file}",
                content_type="application/octet-stream",
            )
            return

        self._send_json({"error": "not_found", "path": path}, status=404)

    def log_message(self, format: str, *args) -> None:
        return

    def _send_fixture(self, name: str) -> None:
        fixture_path = (self.fixture_root / name).resolve()
        try:
            fixture_path.relative_to(self.fixture_root.resolve())
        except ValueError:
            self._send_json({"error": "invalid_fixture_path"}, status=400)
            return

        if not fixture_path.exists():
            self._send_json({"error": "fixture_not_found", "fixture": name}, status=404)
            return

        with fixture_path.open("r", encoding="utf-8") as fh:
            payload = json.load(fh)
        self._send_json(payload)

    def _send_json(self, payload: object, status: int = 200) -> None:
        body = json.dumps(payload, indent=2, sort_keys=True).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _send_binary_fixture(self, name: str, content_type: str) -> None:
        fixture_path = (self.fixture_root / name).resolve()
        try:
            fixture_path.relative_to(self.fixture_root.resolve())
        except ValueError:
            self._send_json({"error": "invalid_fixture_path"}, status=400)
            return

        if not fixture_path.exists():
            self._send_json({"error": "fixture_not_found", "fixture": name}, status=404)
            return

        body = fixture_path.read_bytes()
        self.send_response(200)
        self.send_header("Content-Type", content_type)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--host", default="127.0.0.1")
    parser.add_argument("--port", type=int, default=18765)
    parser.add_argument(
        "--fixture-root",
        default=str(Path(__file__).with_name("fixtures")),
        help="Directory containing status.json, sessions.json, events_<id>.json, and audio fixtures.",
    )
    args = parser.parse_args()

    fixture_root = Path(args.fixture_root).resolve()
    handler = partial(PebbleFixtureHandler, fixture_root=fixture_root)
    server = ThreadingHTTPServer((args.host, args.port), handler)
    print(f"mock_pebble_server listening on http://{args.host}:{args.port}", flush=True)
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        return 0
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
