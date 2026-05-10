# Desktop Workstation UI Implementation Plan

Date: 2026-05-09
Status: decision-complete UI plan + implementation tracker
Scope: rebuild Cozmio desktop from debug-style panels into a trustworthy local agent workstation

## Purpose

The desktop app is currently the product's trust surface. If it looks like a mixed-language debug panel, the user will not believe it can coordinate serious agent work.

This plan defines the desktop UI rebuild before deeper workstation features are added.

## Current Problems

Observed from screenshots and files:

- Left navigation uses unicode/emoji-like glyphs.
- Navigation labels are uppercase English: `STATUS`, `HISTORY`, `MEMORY`, `CONFIG`.
- Settings page mixes English labels with Chinese runtime state.
- Global body font is mono-heavy and too small for product UI.
- Many labels have low contrast on warm cream background.
- Settings and usage are mixed: status/config/history are presented as peer debug panels.
- There is no primary "Sessions/Workstation" place for real executor work.

## Current Implementation State

Implemented:

- Left navigation has been converted to Chinese:
  - `工作台`
  - `会话`
  - `记忆`
  - `设置`
- Navigation uses inline SVG-style icons instead of emoji/decorative unicode.
- Global typography was moved toward readable system sans at 14px.
- Settings page has category navigation:
  - `常规`
  - `模型`
  - `观察`
  - `执行`
  - `记忆`
  - `更新`
  - `外观`
- Visible Memory/History debug labels were partially converted to Chinese product copy.
- Sessions page skeleton exists and can call session/detail/trace/self-iteration commands.

Not complete:

- Live screenshot verification at 1125x852.
- Full StatusPanel copy pass.
- Full desktop-wide string audit.
- Full i18n system, if the product later chooses multilingual support.
- Provider-agnostic Session Center event rendering after Executor Adapter.

## Design Direction

Use a Codex-like information architecture:

- quiet left rail;
- clear active state;
- settings separated from work;
- settings page has its own category sidebar;
- right content is readable, sparse, and form-focused;
- no decorative cards inside cards;
- no emoji navigation;
- normal text uses system sans;
- technical values use mono.

## Language Policy

Default language for this cycle:

- Simplified Chinese.

Allowed English:

- product names: `Cozmio`, `Claude Code`, `Codex`;
- protocol/tool names: `Relay`, `Ollama`, `MCP`, `git`, `cargo`;
- model ids and commands;
- file paths and trace ids.

Forbidden in default UI:

- `CONFIG`
- `MODEL`
- `MONITOR`
- `EXECUTION`
- `STATUS`
- `HISTORY`
- `MEMORY`
- `Refresh`
- `SAVE`
- `RESET`
- `No history available`
- `Select a record to view details`

If i18n is introduced:

- add one desktop dictionary file;
- every touched visible string must go through it;
- language setting must exist in Settings -> Appearance;
- partial i18n is not allowed.

First implementation decision:

- Do not build full i18n.
- Convert touched desktop shell strings to Simplified Chinese.

## Information Architecture

### Top-Level Navigation

Top-level nav:

- `工作台`
- `会话`
- `记忆`
- `设置`

Future optional nav:

- `执行端`
- `评估`

### Workstation Page

Purpose:

- show current state and active work.

Contains:

- running state;
- current observed window;
- pending handoff;
- current task;
- relay/executor status;
- recent progress;
- start/stop observation.

Does not contain:

- model config forms;
- update config;
- raw memory list;
- long history table.

### Sessions Page

Purpose:

- show local task sessions and execution runs.

Contains:

- session list;
- empty/pending/running/completed/failed/unknown states;
- detail timeline;
- source facts;
- executor id;
- verification result.

Architecture note:

- Common session timeline must read normalized `ExecutorEvent`.
- Provider-specific raw views belong below a provider detail section.
- The UI must not become `Claude Code -> transcript -> terminal clone` as the common product model.

### Memory Page

Purpose:

- show memory notes as auditable context assets.

Contains:

- memory body;
- source refs;
- lifecycle;
- used-by sessions;
- reject/supersede actions.

### Settings Page

Purpose:

- configure system behavior.

Internal categories:

- `常规`
- `模型`
- `观察`
- `执行`
- `记忆`
- `更新`
- `外观`

## Visual System

### Font

CSS:

```css
body {
  font-family: "Inter", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
  font-size: 14px;
  line-height: 1.55;
}

code,
.mono,
.trace-id,
.command,
.file-path,
.model-id {
  font-family: "SF Mono", "Cascadia Mono", "Consolas", monospace;
}
```

Rules:

- normal labels and body copy are not mono;
- minimum normal text 14px;
- secondary text no smaller than 12px;
- form values 14px or larger.

### Colors

Keep warm paper, but improve contrast:

- App background: `#faf8f3`
- Sidebar background: `#f3f1ec`
- Main text: `#1f1f1f`
- Secondary text: `#6f6a63`
- Muted text: `#8a8379`
- Border: `#ded8ce`
- Active background: `#e9e6df`
- Primary accent: `#0a84ff`
- Success: `#1f9d55`
- Warning: `#c47a00`
- Error: `#d92d20`

Rule:

- No low-contrast beige text for important labels.

### Icons

Implement local inline SVG helper:

```js
function iconSvg(name) {
  const icons = {
    workstation: "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M4 5h16v10H4z\"/><path d=\"M8 19h8\"/><path d=\"M12 15v4\"/></svg>",
    sessions: "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M6 4h12v4H6z\"/><path d=\"M6 10h12v4H6z\"/><path d=\"M6 16h12v4H6z\"/></svg>",
    memory: "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M7 5h10a3 3 0 0 1 3 3v8a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3z\"/><path d=\"M8 9h8\"/><path d=\"M8 13h5\"/></svg>",
    settings: "<svg viewBox=\"0 0 24 24\" aria-hidden=\"true\"><path d=\"M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8z\"/><path d=\"M4 12h3\"/><path d=\"M17 12h3\"/><path d=\"M12 4v3\"/><path d=\"M12 17v3\"/></svg>",
  };
  return icons[name] || icons.workstation;
}
```

Allowed:

- inline SVG;
- lucide-like paths copied into local helper if dependency is not available.

Forbidden:

- emoji;
- decorative unicode glyphs as nav icons;
- text symbols like `●`, `▣`, `⚙` as primary navigation icons.

## RP Breakdown

### UI-1: Shell Navigation Rebuild

Files:

- `cozmio/src-tauri/src/components/App.js`
- `cozmio/src-tauri/src/styles.css`

Tasks:

- Replace nav labels with Chinese.
- Replace nav glyphs with inline SVG helper.
- Change top nav list to `工作台`, `会话`, `记忆`, `设置`.
- Keep panel ids stable or provide compatibility mapping:
  - `status` -> `workstation`
  - `history` -> `sessions` initially
  - `memory` -> `memory`
  - `settings` -> `settings`

Acceptance:

- Left nav screenshot contains no English uppercase labels.
- Left nav contains no emoji/decorative unicode icons.
- Active state is visible.

Current status:

- Implemented in code.
- Screenshot evidence pending.

### UI-2: Typography And Contrast Pass

Files:

- `cozmio/src-tauri/src/styles.css`

Tasks:

- Replace global mono body font with system sans.
- Add mono utility classes for technical values.
- Increase base font to 14px.
- Adjust label colors for readability.
- Remove letter spacing from normal body text.

Acceptance:

- Settings labels are readable at 1125x852.
- Form inputs and buttons are readable without zoom.
- Technical values still look distinct through mono utility classes.

Current status:

- Implemented in code for main shell/styles.
- Live visual verification pending.

### UI-3: Settings Information Architecture

Files:

- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/styles.css`

Tasks:

- Rebuild settings page with internal category rail:
  - `常规`
  - `模型`
  - `观察`
  - `执行`
  - `记忆`
  - `更新`
  - `外观`
- Default to `常规`.
- Convert labels:
  - `CONFIG` -> `设置`
  - `MODEL` -> `模型`
  - `MONITOR` -> `观察`
  - `EXECUTION` -> `执行`
  - `Model Name` -> `模型名称`
  - `Poll Interval` -> `轮询间隔`
  - `Window change detection` -> `检测窗口变化`
  - `Use native dialog for REQUEST level` -> `使用系统确认对话框`
  - `Refresh` -> `刷新`
  - `SAVE` -> `保存`
  - `RESET` -> `恢复默认`
- Keep `Ollama URL` literal.

Acceptance:

- Default settings page has no mixed English section headings.
- Settings categories switch without reloading page.
- Save/reset still work.

Current status:

- Implemented in code.
- `node --check` passed.
- Live click verification pending.

### UI-4: Workstation Page Copy Pass

Files:

- `cozmio/src-tauri/src/components/StatusPanel.js`

Tasks:

- Rename visible `WORKSTATION` to `工作台`.
- Rename `DETAILS` to `详情`.
- Rename `AGENT STATE` to `运行状态`.
- Rename `LAST JUDGMENT` to `最近判断`.
- Rename `CURRENT TASK` to `当前任务`.
- Rename `RELAY SESSION` to `执行会话`.
- Rename `RECENT PROGRESS` to `最近进度`.
- Buttons:
  - `START` -> `开始观察`
  - `STOP` -> `停止观察`

Acceptance:

- Workstation page visible UI is Chinese except technical nouns.
- Running state remains functional.

Current status:

- Partial.
- Some visible copy was already Chinese before this pass; a complete StatusPanel audit remains.

### UI-5: Sessions Page Skeleton

Files:

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/components/App.js`
- `cozmio/src-tauri/src/styles.css`

Tasks:

- Create Sessions page as separate top-level panel.
- Initially read from existing history/session APIs if new commands not ready.
- Show empty state:
  - title: `还没有执行会话`
  - body: `当 Cozmio 派发执行端后，会话会出现在这里。`
  - action: `创建自我迭代会话` disabled until command exists or opens Workstation.
- Show unknown state when backend command unavailable.

Acceptance:

- User can click `会话` and see a page.
- Page does not show fake sessions.
- Backend unavailable state is explicit.

Current status:

- Implemented as early skeleton with real commands.
- Needs Executor Adapter refactor for normalized event display.

### UI-6: Screenshot Verification

Files:

- `verification/last_result.json`
- `claude-progress.txt`

Tasks:

- Run desktop app.
- Capture screenshots:
  - left nav;
  - workstation page;
  - settings page;
  - sessions page empty state.
- Record screenshot paths in verification result.

Acceptance:

- The screenshot proves Chinese language consistency and readability.
- If screenshot cannot be captured, verification result must say why.

Current status:

- Pending.
- Current `verification/last_result.json` honestly records `pass_with_visual_verification_pending`.

### UI-7: Executor-Agnostic Session Center Refactor

Files:

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/styles.css`
- `cozmio/src-tauri/src/commands.rs`

Tasks:

- Replace common timeline reads with normalized `ExecutorEvent`.
- Add provider header:
  - executor display name;
  - connection status;
  - provider session id;
  - capabilities.
- Add raw/provider detail section:
  - Claude Code transcript path and last assistant message;
  - future Codex/OpenHands/Shell raw refs.
- Keep empty/unknown/unavailable states explicit.

Acceptance:

- Common session timeline does not depend on Claude Code-specific fields.
- A future executor can render through the same Session Center shape.
- Claude Code details remain visible, but only as provider-specific detail.

## Monitoring Requirements

Desktop UI should monitor/display:

- app running state;
- current observation status;
- active executor session;
- Claude Code connection status after integration;
- memory flywheel enabled/disabled;
- last verification time;
- pending user decision count.

Do not display:

- raw JSON;
- parser internals;
- hidden prompt text;
- unredacted secrets;
- fake session progress.

## Verification Commands

Minimum:

- `cargo check -p cozmio`

Manual:

- Run desktop app.
- Navigate all pages.
- Save settings.
- Reset settings.
- Confirm labels are Chinese.
- Confirm no emoji nav icons.

## Done Means

The desktop app looks like a serious local agent workstation:

- readable;
- Chinese by default;
- settings separated from work;
- sessions have a home;
- no fake execution state;
- no debug-first visual language.

Current done state:

- The desktop shell is much closer to this target.
- The remaining UI gap is visual evidence plus normalized executor-session rendering.
