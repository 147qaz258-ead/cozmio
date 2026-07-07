#!/usr/bin/env python3
"""Audit visible desktop agent surfaces against config/runtime honesty rules."""

from __future__ import annotations

import argparse
import datetime as dt
import html
import json
import re
import sys
from collections import Counter
from pathlib import Path
from typing import Any


CATEGORIES = {
    "editable_config",
    "read_only_config",
    "runtime_diagnostic",
    "draft",
    "disabled_missing_consumer",
    "unknown",
}

TARGET_COMPONENTS = [
    "App.js",
    "Settings.js",
    "Chat.js",
    "RecallWorkbench.js",
    "RecallThreadRail.js",
    "RecallRightRail.js",
    "StatusPanel.js",
    "MemoryInspector.js",
    "DevicePanel.js",
]

ATTR_RE = re.compile(r"([A-Za-z_:][-A-Za-z0-9_:.]*)\s*=\s*([\"'])(.*?)\2", re.DOTALL)
CONST_RE = re.compile(r"\bconst\s+([A-Z0-9_]+)\s*=\s*([\"'])(.*?)\2")
LABEL_RE = re.compile(
    r"<label\b[^>]*\bfor\s*=\s*([\"'])(?P<target>.*?)\1[^>]*>(?P<body>.*?)</label>",
    re.DOTALL | re.IGNORECASE,
)
TAG_PATTERNS = [
    ("button", re.compile(r"<button\b(?P<attrs>[^>]*)>(?P<body>.*?)</button>", re.DOTALL | re.IGNORECASE)),
    ("input", re.compile(r"<input\b(?P<attrs>[^>]*)>", re.DOTALL | re.IGNORECASE)),
    ("select", re.compile(r"<select\b(?P<attrs>[^>]*)>(?P<body>.*?)</select>", re.DOTALL | re.IGNORECASE)),
    ("textarea", re.compile(r"<textarea\b(?P<attrs>[^>]*)>(?P<body>.*?)</textarea>", re.DOTALL | re.IGNORECASE)),
]
NAV_RE = re.compile(
    r"<li\b(?P<attrs>[^>]*\bdata-panel\s*=\s*([\"']).*?\2[^>]*)>(?P<body>.*?)</li>",
    re.DOTALL | re.IGNORECASE,
)
DATA_ACTION_RE = re.compile(r"<(?P<tag>[A-Za-z][^>\s/]*)\b(?P<attrs>[^>]*\bdata-action\s*=\s*([\"']).*?\3[^>]*)>", re.DOTALL)
INVOKE_RE = re.compile(r"\binvoke\s*\(\s*([\"'])(?P<command>.*?)\1", re.DOTALL)
DYNAMIC_INVOKE_RE = re.compile(r"\binvoke\s*\(\s*(?P<command>[A-Za-z_$][A-Za-z0-9_$]*)\s*[,)]")


SETTINGS_CONTROL_RULES = {
    "provider-type": ("editable_config", "models.default_route; models.providers.*.provider_type", "cozmio/src-tauri/src/runtime_config/; cozmio/src-tauri/src/model_route_registry.rs"),
    "ollama-url": ("editable_config", "models.providers.local_ollama.endpoint", "cozmio/src-tauri/src/runtime_config/; cozmio/src-tauri/src/model_route_registry.rs"),
    "model-name": ("editable_config", "models.routes.local_vision.model; models.routes.local_text.model", "cozmio/src-tauri/src/runtime_config/; cozmio/src-tauri/src/model_route_registry.rs"),
    "model-timeout-secs": ("editable_config", "models.routes.local_vision.timeout_secs; models.routes.local_text.timeout_secs", "cozmio/src-tauri/src/runtime_config/"),
    "cloud-endpoint": ("editable_config", "models.providers.cloud.endpoint", "cozmio/src-tauri/src/runtime_config/; cozmio/src-tauri/src/model_route_registry.rs"),
    "cloud-model": ("editable_config", "models.routes.cloud_default.model", "cozmio/src-tauri/src/runtime_config/; cozmio/src-tauri/src/model_route_registry.rs"),
    "cloud-timeout-secs": ("editable_config", "models.routes.cloud_default.timeout_secs", "cozmio/src-tauri/src/runtime_config/"),
    "poll-interval": ("editable_config", "screen.poll_interval_secs", "cozmio/src-tauri/src/runtime_config/"),
    "screenpipe-enabled": ("editable_config", "screen.enabled", "cozmio/src-tauri/src/runtime_config/; screenpipe commands"),
    "screenpipe-base-url": ("editable_config", "screen.screenpipe_base_url", "cozmio/src-tauri/src/runtime_config/; screenpipe commands"),
    "screenpipe-content-type": ("editable_config", "screen.screenpipe_content_type", "cozmio/src-tauri/src/runtime_config/; screenpipe commands"),
    "screenpipe-import-limit": ("editable_config", "screen.import_limit", "cozmio/src-tauri/src/runtime_config/; screenpipe commands"),
    "thinking-display-mode": ("read_only_config", "localStorage.cozmio_thinking_display_mode", "cozmio/src-tauri/src/components/Chat.js"),
    "chat-display-mode": ("read_only_config", "localStorage.cozmio_chat_display_mode", "cozmio/src-tauri/src/components/Chat.js"),
}

SETTINGS_DISABLED_PATHS = {
    "cloud-api-key": "models.providers.*.api_key_env",
    "toggle-api-key-btn": "models.providers.*.api_key_env",
    "window-change-detection": "screen.window_change_detection",
    "execute-auto": "tools.execution.auto",
    "shadow-mode-enabled": "sessions.shadow_mode.enabled",
    "autonomy-mode": "tools.execution.autonomy_mode",
    "execute-delay": "tools.execution.delay_secs",
    "update-channel": "updates.channel",
}

SETTINGS_BUTTON_RULES = {
    "discover-models-btn": ("runtime_diagnostic", "models.providers.*", "list_models / list_cloud_models"),
    "check-update-btn": ("runtime_diagnostic", "updates.state", "check_for_updates"),
    "restart-update-btn": ("runtime_diagnostic", "updates.state", "restart_application"),
    "dismiss-update-btn": ("runtime_diagnostic", "updates.state", "dismiss_update_reminder"),
    "open-worldbench-btn": ("runtime_diagnostic", "dev.worldbench", "open_worldbench_lab"),
    "refresh-worldbench-btn": ("runtime_diagnostic", "dev.worldbench", "worldbench_status"),
    "reset-btn": ("read_only_config", "cozmio.json root", "get_runtime_config"),
    "save-btn": ("editable_config", "cozmio.json root", "save_runtime_config"),
}

INVOKE_RULES = {
    "get_runtime_config": ("read_only_config", "cozmio.json root", "runtime_config commands"),
    "get_runtime_config_path": ("read_only_config", "cozmio.json path", "runtime_config commands"),
    "save_runtime_config": ("editable_config", "cozmio.json root", "runtime_config commands"),
    "recall_start_session": ("runtime_diagnostic", "agents.routes.recall_agent", "recall_agent commands"),
    "recall_send_message": ("runtime_diagnostic", "agents.routes.recall_agent", "recall_agent commands"),
    "recall_stop_generation": ("runtime_diagnostic", "agents.routes.recall_agent", "recall_agent commands"),
    "recall_close_session": ("runtime_diagnostic", "agents.routes.recall_agent", "recall_agent commands"),
    "get_agent_route_snapshot": ("runtime_diagnostic", "agents.routes.*", "model route registry"),
    "get_memory_inspector_snapshot": ("runtime_diagnostic", "memory inspector snapshot", "memory inspector commands"),
    "skill_review_create_from_recall_session": ("draft", "skill_review.drafts", "cozmio/src-tauri/src/skill_review/"),
    "skill_review_update_status": ("draft", "skill_review.drafts", "cozmio/src-tauri/src/skill_review/"),
    "start_running": ("runtime_diagnostic", "relay manual execution", "relay_bridge / running state commands"),
    "stop_running": ("runtime_diagnostic", "relay manual execution", "relay_bridge / running state commands"),
    "interrupt_current_task": ("runtime_diagnostic", "relay manual execution", "relay_bridge / running state commands"),
    "get_ui_state": ("runtime_diagnostic", "", "state commands"),
    "get_running_state": ("runtime_diagnostic", "", "state commands"),
    "get_run_guide": ("runtime_diagnostic", "", "run guide commands"),
    "get_app_version": ("runtime_diagnostic", "app.version", "tauri app metadata command"),
    "list_executor_adapters": ("runtime_diagnostic", "", "executor adapter commands"),
    "get_claude_code_observer_status": ("runtime_diagnostic", "claude_code_observer.status", "Claude Code observer commands"),
    "create_eval_case": ("draft", "eval case drafts", "eval authoring commands"),
    "import_eval_case_fixtures": ("draft", "eval fixtures", "eval authoring commands"),
}


def repo_root_from_script() -> Path:
    return Path(__file__).resolve().parents[1]


def line_number(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def parse_attrs(raw: str) -> dict[str, str]:
    attrs: dict[str, str] = {}
    for match in ATTR_RE.finditer(raw or ""):
        attrs[match.group(1).lower()] = html.unescape(match.group(3).strip())
    return attrs


def consts_from_text(text: str) -> dict[str, str]:
    return {m.group(1): m.group(3) for m in CONST_RE.finditer(text)}


def resolve_template(text: str, consts: dict[str, str]) -> str:
    value = text or ""
    for name, replacement in consts.items():
        value = value.replace("${escapeHtml(" + name + ")}", replacement)
        value = value.replace("${" + name + "}", replacement)
    return value


def clean_text(raw: str, consts: dict[str, str] | None = None) -> str:
    value = resolve_template(raw or "", consts or {})
    value = re.sub(r"<script\b.*?</script>", " ", value, flags=re.DOTALL | re.IGNORECASE)
    value = re.sub(r"<style\b.*?</style>", " ", value, flags=re.DOTALL | re.IGNORECASE)
    value = re.sub(r"<[^>]+>", " ", value)
    value = re.sub(r"\$\{[^}]+\}", " ", value)
    value = html.unescape(value)
    return re.sub(r"\s+", " ", value).strip(" `\t\r\n")


def label_map_from_text(text: str, consts: dict[str, str]) -> dict[str, str]:
    labels: dict[str, str] = {}
    for match in LABEL_RE.finditer(text):
        labels[match.group("target")] = clean_text(match.group("body"), consts)
    return labels


def snippet(text: str, start: int, end: int) -> str:
    value = text[start:end]
    value = re.sub(r"\s+", " ", value).strip()
    if len(value) > 220:
        return value[:217] + "..."
    return value


def item_base(
    *,
    source_path: str,
    line: int,
    surface: str,
    kind: str,
    label: str,
    action: str,
    evidence: str,
    attrs: dict[str, str] | None = None,
) -> dict[str, Any]:
    attrs = attrs or {}
    visible = label or action or attrs.get("id") or attrs.get("data-action") or kind
    control_id = attrs.get("id", "")
    item = {
        "surface_id": stable_surface_id(source_path, line, kind, visible),
        "label": label,
        "action": action,
        "source_path": source_path,
        "line": line,
        "category": "",
        "config_path": "",
        "runtime_consumer": "",
        "evidence": evidence,
        "finding": "",
        "severity": "info",
        "kind": kind,
        "control_id": control_id,
        "disabled": attr_has_disabled(attrs),
    }
    return item


def stable_surface_id(source_path: str, line: int, kind: str, visible: str) -> str:
    safe = re.sub(r"[^A-Za-z0-9_.-]+", "-", visible.lower()).strip("-")[:48] or "surface"
    return f"{Path(source_path).stem}:{line}:{kind}:{safe}"


def attr_has_disabled(attrs: dict[str, str]) -> bool:
    if "disabled" in attrs:
        return True
    raw = " ".join(f"{k}={v}" for k, v in attrs.items())
    return "disabled" in raw


def disabled_from_raw(raw_attrs: str) -> bool:
    return bool(re.search(r"(^|\s|\{)disabled(\s|>|=|\}|$)", raw_attrs or ""))


def scan_file(path: Path, repo_root: Path) -> list[dict[str, Any]]:
    text = path.read_text(encoding="utf-8")
    source_path = path.relative_to(repo_root).as_posix()
    surface = path.stem
    consts = consts_from_text(text)
    labels = label_map_from_text(text, consts)
    items: list[dict[str, Any]] = []

    if path.name == "App.js":
        for match in NAV_RE.finditer(text):
            attrs = parse_attrs(match.group("attrs"))
            label = clean_text(match.group("body"), consts)
            action = attrs.get("data-panel", "")
            items.append(item_base(
                source_path=source_path,
                line=line_number(text, match.start()),
                surface=surface,
                kind="nav",
                label=label,
                action=action,
                evidence=snippet(text, match.start(), match.end()),
                attrs=attrs,
            ))

    for kind, pattern in TAG_PATTERNS:
        for match in pattern.finditer(text):
            raw_attrs = match.group("attrs") or ""
            attrs = parse_attrs(raw_attrs)
            body = match.groupdict().get("body") or ""
            control_id = attrs.get("id", "")
            label = clean_text(body, consts)
            if not label and control_id:
                label = labels.get(control_id, "")
            if not label:
                label = clean_text(attrs.get("title", ""), consts) or attrs.get("aria-label", "")
            if not label:
                label = control_id or attrs.get("data-action", "") or attrs.get("data-settings-tab", "")
            item_kind = "checkbox" if kind == "input" and attrs.get("type", "").lower() == "checkbox" else kind
            item = item_base(
                source_path=source_path,
                line=line_number(text, match.start()),
                surface=surface,
                kind=item_kind,
                label=label,
                action=attrs.get("data-action") or attrs.get("data-settings-tab") or attrs.get("data-skill-draft-status", ""),
                evidence=snippet(text, match.start(), match.end()),
                attrs=attrs,
            )
            item["disabled"] = item["disabled"] or disabled_from_raw(raw_attrs)
            items.append(item)

    for match in DATA_ACTION_RE.finditer(text):
        attrs = parse_attrs(match.group("attrs"))
        action = attrs.get("data-action", "")
        if not action:
            continue
        items.append(item_base(
            source_path=source_path,
            line=line_number(text, match.start()),
            surface=surface,
            kind="data_action",
            label=attrs.get("id", "") or action,
            action=action,
            evidence=snippet(text, match.start(), match.end()),
            attrs=attrs,
        ))

    for match in INVOKE_RE.finditer(text):
        command = match.group("command")
        items.append(item_base(
            source_path=source_path,
            line=line_number(text, match.start()),
            surface=surface,
            kind="invoke",
            label=command,
            action=command,
            evidence=snippet(text, match.start(), match.end()),
        ))

    for match in DYNAMIC_INVOKE_RE.finditer(text):
        command = match.group("command")
        if command in {"command"}:
            items.append(item_base(
                source_path=source_path,
                line=line_number(text, match.start()),
                surface=surface,
                kind="invoke",
                label=f"dynamic invoke: {command}",
                action=command,
                evidence=snippet(text, match.start(), match.end()),
            ))

    if path.name == "Chat.js":
        for marker in ("subagent_started", "subagent_completed"):
            offset = text.find(marker)
            if offset >= 0:
                items.append(item_base(
                    source_path=source_path,
                    line=line_number(text, offset),
                    surface=surface,
                    kind="capability_claim",
                    label="Agent team event renderer",
                    action=marker,
                    evidence=snippet(text, offset, min(len(text), offset + 160)),
                ))

    if path.name == "utils.js" and "Sessions" in path.parts:
        for match in re.finditer(
            r"id\s*:\s*([\"'])(?P<adapter_id>[^\"']+)\1(?P<body>.*?display_name\s*:\s*([\"'])(?P<name>[^\"']+)\4)",
            text,
            re.DOTALL,
        ):
            items.append(item_base(
                source_path=source_path,
                line=line_number(text, match.start()),
                surface=surface,
                kind="capability_claim",
                label=match.group("name"),
                action=match.group("adapter_id"),
                evidence=snippet(text, match.start(), match.end()),
            ))

    return dedupe_items(items)


def dedupe_items(items: list[dict[str, Any]]) -> list[dict[str, Any]]:
    seen: set[tuple[str, int, str, str, str]] = set()
    unique: list[dict[str, Any]] = []
    for item in items:
        key = (
            item["source_path"],
            item["line"],
            item["kind"],
            item.get("action") or "",
            item.get("control_id") or item.get("label") or "",
        )
        if key in seen:
            continue
        seen.add(key)
        unique.append(item)
    return unique


def classify_items(items: list[dict[str, Any]]) -> None:
    for item in items:
        classify_item(item)
        if item["category"] not in CATEGORIES:
            item["category"] = "unknown"
            item["finding"] = "Missing supported category."
            item["severity"] = "red"
        item["high_risk_unknown"] = is_high_risk_unknown(item)


def classify_item(item: dict[str, Any]) -> None:
    path = item["source_path"]
    name = Path(path).name
    control_id = item.get("control_id") or ""
    action = item.get("action") or ""
    label = item.get("label") or ""
    text = f"{control_id} {action} {label} {item.get('evidence', '')}".lower()

    if item.get("disabled") and name == "Settings.js":
        item.update({
            "category": "disabled_missing_consumer",
            "config_path": SETTINGS_DISABLED_PATHS.get(control_id, ""),
            "runtime_consumer": "",
            "finding": "Visible Settings control is disabled; no runtime consumer is proven by this UI surface.",
            "severity": "red",
        })
        return

    if name == "Settings.js" and control_id in SETTINGS_CONTROL_RULES:
        category, config_path, consumer = SETTINGS_CONTROL_RULES[control_id]
        finding = "Editable Settings control maps to root config save/load path."
        if category == "read_only_config":
            finding = "Display preference is local UI state, not an agent runtime setting."
        item.update({
            "category": category,
            "config_path": config_path,
            "runtime_consumer": consumer,
            "finding": finding,
            "severity": "info" if category == "editable_config" else "amber",
        })
        return

    if name == "Settings.js" and control_id in SETTINGS_BUTTON_RULES:
        category, config_path, consumer = SETTINGS_BUTTON_RULES[control_id]
        item.update({
            "category": category,
            "config_path": config_path,
            "runtime_consumer": consumer,
            "finding": "Settings action has an explicit command or config path.",
            "severity": "info",
        })
        return

    if name == "Settings.js" and item["kind"] == "button" and action:
        item.update({
            "category": "read_only_config",
            "config_path": f"ui.settings_tab.{action}",
            "runtime_consumer": "Settings.js tab switcher",
            "finding": "Settings category tab is local panel navigation.",
            "severity": "info",
        })
        return

    if name in {"RecallThreadRail.js", "RecallRightRail.js", "RecallWorkbench.js"}:
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "agents.routes.recall_agent",
            "runtime_consumer": "recall workbench runtime events and replay state",
            "finding": "Recall workbench control or evidence surface is backed by session/runtime events.",
            "severity": "info",
        })
        return

    if name == "Chat.js" and item["kind"] in {"button", "input", "data_action", "capability_claim"}:
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "agents.routes.recall_agent",
            "runtime_consumer": "recall chat session commands and runtime event renderer",
            "finding": "Chat control or runtime chip belongs to the Recall conversation surface.",
            "severity": "info",
        })
        return

    if name == "DevicePanel.js":
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "hardware.pebble device runtime",
            "runtime_consumer": "hardware_pebble commands and event stream",
            "finding": "Device panel action is a hardware runtime diagnostic/control surface.",
            "severity": "amber",
        })
        return

    if name == "StatusPanel.js" and item["kind"] in {"button", "data_action"}:
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "runtime signal diagnostics",
            "runtime_consumer": "runtime signal commands",
            "finding": "Status panel action records or ignores explicit runtime diagnostics.",
            "severity": "amber",
        })
        return

    if name == "MemoryInspector.js":
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "memory inspector diagnostics",
            "runtime_consumer": "memory inspector and context packet commands",
            "finding": "Memory inspector action is an internal diagnostic surface.",
            "severity": "amber",
        })
        return

    if item["source_path"].endswith("components/Sessions/index.js"):
        item.update({
            "category": "draft",
            "config_path": "sessions self-iteration drafts",
            "runtime_consumer": "session creation commands",
            "finding": "Self-iteration session creation is a draft/manual session workflow.",
            "severity": "amber",
        })
        return

    if item["source_path"].endswith("components/Sessions/utils.js") and item["kind"] == "capability_claim":
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "executor adapters",
            "runtime_consumer": "executor adapter registry",
            "finding": "Executor adapter display is a manual adapter capability claim.",
            "severity": "amber",
        })
        return

    if item["kind"] == "nav":
        panel = action or "unknown"
        consumers = {
            "status": "StatusPanel.js",
            "sessions": "Sessions/index.js",
            "chat": "Chat.js",
            "memory": "MemoryInspector.js",
            "device": "DevicePanel.js",
            "settings": "Settings.js",
        }
        severity = "amber" if panel in {"status", "memory"} else "info"
        item.update({
            "category": "runtime_diagnostic",
            "config_path": f"ui.panels.{panel}",
            "runtime_consumer": consumers.get(panel, "App.js panel switcher"),
            "finding": "App navigation is hardcoded; later RP should gate panel visibility through root config when agent-facing.",
            "severity": severity,
        })
        return

    command = action
    if item["kind"] == "invoke" and command in INVOKE_RULES:
        category, config_path, consumer = INVOKE_RULES[command]
        item.update({
            "category": category,
            "config_path": config_path,
            "runtime_consumer": consumer,
            "finding": "Direct invoke call has a known audit classification.",
            "severity": "info" if category != "draft" else "amber",
        })
        return

    if item["kind"] == "invoke" and label == "dynamic invoke: command":
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "sessions proposal commands",
            "runtime_consumer": "shadow proposal command dispatcher",
            "finding": "Dynamic invoke dispatch is constrained by the proposal action map in the same module.",
            "severity": "amber",
        })
        return

    if "skill" in text or "草稿" in text or "draft" in text:
        item.update({
            "category": "draft",
            "config_path": "skill_review.drafts",
            "runtime_consumer": "cozmio/src-tauri/src/skill_review/",
            "finding": "Skill Review surface is a draft studio, not an installed runtime capability.",
            "severity": "amber",
        })
        return

    if "relay" in text:
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "relay manual execution",
            "runtime_consumer": "relay_bridge / executor adapter commands",
            "finding": "Relay surface is classified as manual execution/status diagnostic.",
            "severity": "amber",
        })
        return

    if "proposal" in text or "shadow" in text or "decision" in text:
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "sessions proposals and decisions",
            "runtime_consumer": "session proposal / decision commands",
            "finding": "Proposal/decision surface is diagnostic or manual review, not autonomous automation.",
            "severity": "amber",
        })
        return

    if any(token in text for token in ("memory", "consolidation", "context", "screenpipe", "source", "hot-context", "事实源", "整理", "稳定指南")):
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "memory / screen source diagnostics",
            "runtime_consumer": "memory inspector and source adapter commands",
            "finding": "Memory/source maintenance surface is internal diagnostic or manual maintenance.",
            "severity": "amber",
        })
        return

    if any(token in text for token in ("recall_", "session", "dispatch", "interrupt", "executor", "adapter")):
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "sessions runtime artifacts",
            "runtime_consumer": "sessions / recall / executor commands",
            "finding": "Session or executor surface is runtime diagnostic.",
            "severity": "info",
        })
        return

    if any(token in text for token in ("update", "restart", "dismiss", "worldbench", "model", "health", "running", "run-guide")):
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "",
            "runtime_consumer": "status or diagnostic command",
            "finding": "Diagnostic action or status surface.",
            "severity": "info",
        })
        return

    if "subagent" in text or "agent team" in text:
        item.update({
            "category": "runtime_diagnostic",
            "config_path": "agents.profiles / agents.teams",
            "runtime_consumer": "recall agent event renderer",
            "finding": "Agent team-related display is diagnostic only until runnable profiles and replay proof exist.",
            "severity": "amber",
        })
        return

    if item.get("disabled"):
        item.update({
            "category": "disabled_missing_consumer",
            "config_path": "",
            "runtime_consumer": "",
            "finding": "Disabled visible control; missing or state-gated consumer needs review.",
            "severity": "red",
        })
        return

    item.update({
        "category": "unknown",
        "config_path": "",
        "runtime_consumer": "",
        "finding": "No heuristic classified this visible surface; review before product claims.",
        "severity": "red",
    })


def is_high_risk_unknown(item: dict[str, Any]) -> bool:
    if item.get("category") != "unknown":
        return False
    return item.get("kind") in {"nav", "button", "input", "select", "checkbox", "textarea", "data_action", "capability_claim"}


def target_files(repo_root: Path) -> list[Path]:
    components = repo_root / "cozmio" / "src-tauri" / "src" / "components"
    files = [components / name for name in TARGET_COMPONENTS]
    sessions = components / "Sessions"
    if sessions.exists():
        files.extend(sorted(sessions.glob("*.js")))
    return [path for path in files if path.exists()]


def build_inventory(repo_root: Path, allow_unknown: bool) -> dict[str, Any]:
    items: list[dict[str, Any]] = []
    files = target_files(repo_root)
    for path in files:
        items.extend(scan_file(path, repo_root))
    items = dedupe_items(items)
    classify_items(items)
    items.sort(key=lambda item: (item["source_path"], item["line"], item["kind"], item.get("action") or item.get("label") or ""))

    by_category = Counter(item["category"] for item in items)
    high_risk = [item for item in items if item.get("high_risk_unknown")]
    red = [item for item in items if item.get("severity") == "red"]
    return {
        "generated_at": dt.datetime.now(dt.timezone.utc).isoformat(),
        "script_version": "rp0-honesty-baseline-2026-06-13",
        "allow_unknown": allow_unknown,
        "source_files": [path.relative_to(repo_root).as_posix() for path in files],
        "summary": {
            "total_items": len(items),
            "by_category": dict(sorted(by_category.items())),
            "unknown_items": by_category.get("unknown", 0),
            "high_risk_unknown_items": len(high_risk),
            "red_items": len(red),
        },
        "items": items,
    }


def write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")


def write_report(path: Path, inventory: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    lines: list[str] = []
    summary = inventory["summary"]
    items = inventory["items"]
    lines.append("# Agent App Honesty Audit")
    lines.append("")
    lines.append(f"Generated: `{inventory['generated_at']}`")
    lines.append(f"Source files scanned: `{len(inventory['source_files'])}`")
    lines.append("")
    lines.append("## Summary")
    lines.append("")
    lines.append(f"- Total items: `{summary['total_items']}`")
    lines.append(f"- Unknown items: `{summary['unknown_items']}`")
    lines.append(f"- High-risk unknown items: `{summary['high_risk_unknown_items']}`")
    lines.append(f"- Red items: `{summary['red_items']}`")
    lines.append("")
    lines.append("### By Category")
    lines.append("")
    for category, count in summary["by_category"].items():
        lines.append(f"- `{category}`: `{count}`")
    lines.append("")
    lines.append("## Highest-Impact Findings")
    lines.append("")
    add_focus_findings(lines, items)
    lines.append("")
    lines.append("## Inventory")
    lines.append("")
    lines.append("| Category | Surface | Label / Action | Source | Config Path | Runtime Consumer | Finding |")
    lines.append("|---|---|---|---|---|---|---|")
    for item in items:
        label_action = item.get("label") or item.get("action") or "-"
        if item.get("action") and item.get("action") != item.get("label"):
            label_action = f"{label_action} / {item['action']}"
        source = f"{item['source_path']}:{item['line']}"
        lines.append(
            "| "
            + " | ".join([
                md(item["category"]),
                md(item["surface_id"]),
                md(label_action),
                md(source),
                md(item.get("config_path") or "-"),
                md(item.get("runtime_consumer") or "-"),
                md(item.get("finding") or "-"),
            ])
            + " |"
        )
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")


def write_settings_honesty(path: Path, inventory: dict[str, Any]) -> None:
    settings_items = [
        item for item in inventory["items"]
        if item["source_path"].endswith("Settings.js")
    ]
    summary = Counter(item["category"] for item in settings_items)
    controls = [
        item for item in settings_items
        if item["kind"] in {"input", "select", "checkbox", "button"}
    ]
    missing_evidence = [
        item for item in controls
        if not item.get("config_path") or not item.get("runtime_consumer")
    ]
    payload = {
        "generated_at": inventory["generated_at"],
        "surface": "Settings.js",
        "summary": {
            "total_settings_items": len(settings_items),
            "control_items": len(controls),
            "by_category": dict(sorted(summary.items())),
            "missing_evidence_items": len(missing_evidence),
            "red_items": sum(1 for item in settings_items if item.get("severity") == "red"),
        },
        "missing_evidence": missing_evidence,
        "items": settings_items,
    }
    write_json(path, payload)


def add_focus_findings(lines: list[str], items: list[dict[str, Any]]) -> None:
    settings_disabled = [i for i in items if i["source_path"].endswith("Settings.js") and i["category"] == "disabled_missing_consumer"]
    skill = [i for i in items if i["category"] == "draft"]
    relay = [i for i in items if "relay" in (i.get("label", "") + i.get("action", "") + i.get("evidence", "")).lower()]
    proposals = [i for i in items if "proposal" in (i.get("label", "") + i.get("action", "") + i.get("evidence", "")).lower()]
    memory = [i for i in items if i["source_path"].endswith("MemoryInspector.js")]
    nav = [i for i in items if i["kind"] == "nav"]
    device = [i for i in nav if (i.get("action") == "device" or "设备" in i.get("label", ""))]
    team = [i for i in items if "subagent" in (i.get("action", "") + i.get("evidence", "")).lower()]
    unknown = [i for i in items if i.get("high_risk_unknown")]

    if settings_disabled:
        lines.append(f"- RED: Settings has `{len(settings_disabled)}` disabled visible controls without proven runtime consumers.")
    if skill:
        lines.append(f"- AMBER: Skill Review appears as draft-only (`{len(skill)}` audited items); it must not be presented as an installed runtime skill.")
    if relay:
        lines.append(f"- AMBER: Relay appears in `{len(relay)}` audited items and is classified as manual execution/status diagnostic.")
    if proposals:
        lines.append(f"- AMBER: Task proposal surfaces appear in `{len(proposals)}` audited items and require manual review semantics.")
    if memory:
        lines.append(f"- AMBER: MemoryInspector exposes internal maintenance actions (`{len(memory)}` audited items); keep these diagnostic until product lifecycle proof is fresh.")
    if nav:
        lines.append(f"- AMBER: App nav has `{len(nav)}` hardcoded panel entries; later config governance should prove visibility ownership.")
    if device:
        lines.append("- INFO: Device surface is present through App nav and should remain diagnostic until hardware runtime artifacts are fresh.")
    if team:
        lines.append("- AMBER: Agent team-related display is limited to event rendering; runnable team product proof is not present in this audit.")
    else:
        lines.append("- AMBER: Agent team product surface was not found as a runnable UI; keep any team claim disabled or diagnostic.")
    if unknown:
        lines.append(f"- RED: `{len(unknown)}` high-risk visible items are unknown. Strict mode fails until classified.")


def md(value: Any) -> str:
    text = str(value)
    text = text.replace("|", "\\|").replace("\n", " ")
    return text


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=repo_root_from_script())
    parser.add_argument("--out", type=Path, default=Path("verification/agent_desktop_experience/honesty_inventory.json"))
    parser.add_argument("--report", type=Path, default=Path("verification/agent_desktop_experience/honesty_report.md"))
    parser.add_argument("--settings-out", type=Path, default=Path("verification/agent_desktop_experience/settings_honesty.json"))
    parser.add_argument("--allow-unknown", action="store_true", help="Do not fail on high-risk unknown items.")
    return parser.parse_args(argv)


def main(argv: list[str]) -> int:
    args = parse_args(argv)
    repo_root = args.root.resolve()
    inventory = build_inventory(repo_root, allow_unknown=args.allow_unknown)
    out_path = args.out if args.out.is_absolute() else repo_root / args.out
    report_path = args.report if args.report.is_absolute() else repo_root / args.report
    settings_path = args.settings_out if args.settings_out.is_absolute() else repo_root / args.settings_out
    write_json(out_path, inventory)
    write_report(report_path, inventory)
    write_settings_honesty(settings_path, inventory)

    high_risk = inventory["summary"]["high_risk_unknown_items"]
    missing_category = sum(1 for item in inventory["items"] if not item.get("category"))
    print(f"honesty_inventory={out_path}")
    print(f"honesty_report={report_path}")
    print(f"settings_honesty={settings_path}")
    print(f"total_items={inventory['summary']['total_items']}")
    print(f"unknown_items={inventory['summary']['unknown_items']}")
    print(f"high_risk_unknown_items={high_risk}")
    if (high_risk or missing_category) and not args.allow_unknown:
        print("error=high-risk unknown or missing category items found; rerun with --allow-unknown for baseline inventory", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
