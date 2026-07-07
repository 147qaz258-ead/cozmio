#!/usr/bin/env python3
"""Focused audit for Settings.js writing root cozmio.json instead of config.json."""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


REQUIRED_RUNTIME_INVOKES = [
    "invoke('get_runtime_config')",
    "invoke('get_runtime_config_path')",
    "invoke('save_runtime_config'",
]

FORBIDDEN_SETTINGS_INVOKES = [
    "invoke('get_config')",
    "invoke('save_config'",
]

DISABLED_FAKE_CONTROLS = [
    "window-change-detection",
    "execute-auto",
    "shadow-mode-enabled",
    "autonomy-mode",
    "execute-delay",
    "update-channel",
]


def repo_root() -> Path:
    return Path(__file__).resolve().parents[1]


def check_source(settings_js: Path) -> list[str]:
    failures: list[str] = []
    source = settings_js.read_text(encoding="utf-8")
    for needle in REQUIRED_RUNTIME_INVOKES:
        if needle not in source:
            failures.append(f"missing runtime config invoke: {needle}")
    for needle in FORBIDDEN_SETTINGS_INVOKES:
        if needle in source:
            failures.append(f"Settings.js still uses stale config invoke: {needle}")
    for control_id in DISABLED_FAKE_CONTROLS:
        idx = source.find(f'id="{control_id}"')
        if idx == -1:
            failures.append(f"missing expected control id: {control_id}")
            continue
        snippet = source[idx : idx + 180]
        if "disabled" not in snippet:
            failures.append(f"fake/stale control is not disabled: {control_id}")
    return failures


def run_node_helper(settings_js: Path, brand_mark_js: Path) -> dict:
    with tempfile.TemporaryDirectory(prefix="cozmio_settings_audit_") as tmp:
        tmp_dir = Path(tmp)
        settings_mjs = tmp_dir / "Settings.mjs"
        brand_mjs = tmp_dir / "BrandMark.mjs"
        runner_mjs = tmp_dir / "runner.mjs"
        data_root = tmp_dir / "data"
        data_root.mkdir()

        brand_mjs.write_text(brand_mark_js.read_text(encoding="utf-8"), encoding="utf-8")
        settings_source = settings_js.read_text(encoding="utf-8").replace(
            "./BrandMark.js", "./BrandMark.mjs"
        )
        settings_mjs.write_text(settings_source, encoding="utf-8")

        runner_mjs.write_text(
            f"""
import fs from 'node:fs';
import path from 'node:path';
global.window = {{
  __TAURI__: {{
    core: {{ invoke: async () => {{ throw new Error('invoke should not run in this audit'); }} }},
    event: {{ listen: async () => async () => {{}} }}
  }}
}};
global.localStorage = {{
  getItem: () => null,
  setItem: () => {{}}
}};
const mod = await import({json.dumps(settings_mjs.as_uri())});
const dataRoot = {json.dumps(data_root.as_posix())};
const configPath = path.join(dataRoot, 'cozmio.json');
const legacyPath = path.join(dataRoot, 'config.json');
const root = {{
  schema_version: 1,
  roots: {{
    data_root: 'cozmio',
    screen: 'data/screen',
    memory: 'memory',
    world: 'world',
    sessions: 'sessions',
    archive: 'archive'
  }},
  models: {{
    providers: {{
      local_ollama: {{ provider_type: 'ollama', endpoint: 'http://old:11434', api_key_env: null }}
    }},
    routes: {{
      local_vision: {{ provider: 'local_ollama', model: 'old-model', timeout_secs: 300 }},
      local_text: {{ provider: 'local_ollama', model: 'old-model', timeout_secs: 300 }}
    }},
    default_route: 'local_vision'
  }},
  agents: {{ routes: {{ recall_agent: 'local_vision' }}, default_route: null }},
  screen: {{
    enabled: true,
    screenpipe_base_url: 'http://old-screenpipe:3030',
    screenpipe_content_type: 'all',
    import_limit: 20,
    poll_interval_secs: 3,
    same_window_recheck_secs: 15
  }},
  ocr: {{ backend_id: 'paddle_gpu', device: 'auto', det_limit_side_len: 1280, confidence_floor_for_world: 0.5, runtime_owner_path: null }},
  world: {{ root: 'world', current_file: 'current.md' }},
  memory: {{ root: 'memory', flywheel_enabled: true, maintenance_mode: 'local', consolidation_model: 'keep-summary', curator_model: null, curator_nightly_hour: null }},
  sessions: {{ root: 'sessions' }},
  retention: {{ fact_stream_days: 13, temp_files_days: 5, logs_days: 31 }},
  logging: {{ level: 'info', file_enabled: true, file: 'cozmio.log' }},
  tools: {{ agent_query_endpoint: 'http://127.0.0.1:8317', agent_query_token_ref: 'env:COZMIO_API_TOKEN' }},
  future_section: {{ keep: 'yes' }}
}};
fs.writeFileSync(configPath, JSON.stringify(root, null, 2));
const before = fs.statSync(configPath).mtimeMs;
await new Promise((resolve) => setTimeout(resolve, 20));
const updated = mod.applySettingsToRuntimeConfig(root, {{
  provider_type: 'ollama',
  ollama_url: 'http://new-ollama:11434',
  model_name: 'new-model',
  model_timeout_secs: 777,
  poll_interval_secs: 9,
  memory_flywheel_enabled: true,
  memory_maintenance_mode: 'local',
  consolidation_model_name: 'keep-summary',
  screenpipe_enabled: false,
  screenpipe_base_url: 'http://new-screenpipe:3030',
  screenpipe_content_type: 'ocr',
  screenpipe_import_limit: 42
}});
fs.writeFileSync(configPath, JSON.stringify(updated, null, 2));
const after = fs.statSync(configPath).mtimeMs;
const saved = JSON.parse(fs.readFileSync(configPath, 'utf8'));
const failures = [];
if (after <= before) failures.push('cozmio.json mtime did not change');
if (saved.models.providers.local_ollama.endpoint !== 'http://new-ollama:11434') failures.push('ollama endpoint did not change');
if (saved.models.routes.local_vision.model !== 'new-model') failures.push('model route did not change');
if (saved.screen.poll_interval_secs !== 9) failures.push('poll interval did not change');
if (saved.screen.enabled !== false) failures.push('screenpipe enabled did not change');
if (saved.screen.screenpipe_base_url !== 'http://new-screenpipe:3030') failures.push('screenpipe base url did not change');
if (saved.screen.screenpipe_content_type !== 'ocr') failures.push('screenpipe content type did not change');
if (saved.screen.import_limit !== 42) failures.push('screenpipe import limit did not change');
if (saved.memory.consolidation_model !== 'keep-summary') failures.push('memory summary model was not preserved');
if (saved.retention.fact_stream_days !== 13) failures.push('unowned retention section was changed');
if (saved.future_section?.keep !== 'yes') failures.push('unknown future_section was not preserved');
if (fs.existsSync(legacyPath)) failures.push('legacy config.json was created');
const roundTrip = mod.settingsFromRuntimeConfig(saved);
if (roundTrip.model_name !== 'new-model') failures.push('roundtrip model_name mismatch');
if (roundTrip.poll_interval_secs !== 9) failures.push('roundtrip poll interval mismatch');
console.log(JSON.stringify({{ failures, configPath, legacyPath, after }}, null, 2));
if (failures.length) process.exit(1);
""",
            encoding="utf-8",
        )

        node = shutil.which("node")
        if not node:
            raise RuntimeError("node is not available")
        proc = subprocess.run(
            [node, str(runner_mjs)],
            cwd=repo_root(),
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        )
        if proc.returncode != 0:
            raise RuntimeError(
                f"node audit failed with exit {proc.returncode}\nSTDOUT:\n{proc.stdout}\nSTDERR:\n{proc.stderr}"
            )
        return json.loads(proc.stdout)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--json", action="store_true", help="emit machine-readable JSON")
    args = parser.parse_args()

    root = repo_root()
    settings_js = root / "cozmio" / "src-tauri" / "src" / "components" / "Settings.js"
    brand_mark_js = root / "cozmio" / "src-tauri" / "src" / "components" / "BrandMark.js"
    failures = check_source(settings_js)
    result = {"source_failures": failures, "node_audit": None}
    if not failures:
        try:
            result["node_audit"] = run_node_helper(settings_js, brand_mark_js)
        except Exception as exc:  # noqa: BLE001
            failures.append(str(exc))
            result["source_failures"] = failures

    if args.json:
        print(json.dumps(result, indent=2, ensure_ascii=False))
    else:
        if failures:
            print("FAIL: Settings root config audit failed", file=sys.stderr)
            for failure in failures:
                print(f"- {failure}", file=sys.stderr)
        else:
            print("PASS: Settings root config audit")
            print(json.dumps(result["node_audit"], indent=2))
    return 1 if failures else 0


if __name__ == "__main__":
    raise SystemExit(main())
