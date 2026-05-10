# Phase 1 Desktop Product Shell Implementation

Date: 2026-05-09
Status: implementation plan in progress
Scope: make Cozmio desktop feel like a trustworthy local agent workstation before deeper autonomy

## Position

Phase 1 is not a visual polish task.

It is the product trust layer for the whole Cozmio self-iteration workstation. If the desktop app looks like a mixed-language debug panel, users will not trust it to observe work, dispatch executors, or become a cyber boss later.

Phase 1 must establish:

- Simplified Chinese as the default product language.
- A clear separation between usage surfaces and settings surfaces.
- A primary workstation shell instead of popup-first thinking.
- A stable icon system without emoji navigation.
- Readable typography, contrast, spacing, and form layout.

## Non-Goals

- Do not build full i18n in this phase.
- Do not redesign the memory workbench deeply.
- Do not create fake executor sessions or demo-only data.
- Do not move semantic judgment into Rust code.
- Do not optimize popup UX as the center of the product.

## User-Facing Acceptance

At `1125x852` desktop size:

- Left navigation labels are readable without zoom.
- Navigation uses SVG/icon shapes, not emoji/decorative unicode.
- The visible shell defaults to Chinese:
  - `工作台`
  - `会话`
  - `记忆`
  - `设置`
- Settings page is not a long debug form by default.
- Settings has clear categories:
  - `常规`
  - `模型`
  - `观察`
  - `执行`
  - `记忆`
  - `更新`
  - `外观`
- No default visible product labels are:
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
- Technical nouns may stay English when they are product/protocol names:
  - `Cozmio`
  - `Claude Code`
  - `Codex`
  - `Ollama`
  - `Relay`
  - `MCP`
  - `git`
  - `cargo`

## Implementation Tasks

### P1-1 Navigation Shell

Files:

- `cozmio/src-tauri/src/components/App.js`
- `cozmio/src-tauri/src/styles.css`

Tasks:

1. Keep top-level nav as:
   - `工作台`
   - `会话`
   - `记忆`
   - `设置`
2. Use inline SVG icons only.
3. Keep window controls as icon buttons with Chinese tooltips.
4. Preserve existing panel ids so no backend command changes are needed.
5. Refresh Sessions page when entering `会话`.
6. Refresh Memory page when entering `记忆`.

Acceptance:

- No emoji/unicode decorative nav glyphs.
- Active state is visible without relying only on color.
- Nav text is at least 14px.

### P1-2 Settings Architecture

Files:

- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/styles.css`

Tasks:

1. Build settings categories:
   - `常规`
   - `模型`
   - `观察`
   - `执行`
   - `记忆`
   - `更新`
   - `外观`
2. Default category: `常规`.
3. Category clicks switch visible section without reloading settings.
4. Preserve field ids:
   - `ollama-url`
   - `model-name`
   - `discover-models-btn`
   - `poll-interval`
   - `window-change-detection`
   - `execute-auto`
   - `request-native-dialog`
   - `execute-delay`
   - `reset-btn`
   - `save-btn`
5. Keep `get_config`, `save_config`, and `list_models` behavior.
6. Keep future-only categories as honest empty states, not fake controls.

Acceptance:

- Save/reset/refresh model list still work.
- Switching categories does not lose current unsaved form values.
- Default visible page no longer exposes all technical settings at once.

### P1-3 Workbench Copy Cleanup

Files:

- `cozmio/src-tauri/src/components/StatusPanel.js`
- `cozmio/src-tauri/src/components/HistoryList.js`
- `cozmio/src-tauri/src/components/Sessions.js`

Tasks:

1. Convert ordinary UI labels to Chinese.
2. Keep raw status values only as secondary tags when useful for debugging.
3. Replace legacy history empty text with:
   - `暂无历史`
   - `选择一条记录查看详情`
   - `暂无执行会话`
4. Avoid visible keys like `judgment:`, `model_text:`, `status_label:`, `confidence_score:` in normal product UI. Use Chinese labels:
   - `判断`
   - `模型输出`
   - `状态`
   - `置信度`
   - `依据`
   - `动作`

Acceptance:

- User can understand workbench state without reading English debug keys.
- Technical raw values are still available where they carry real evidence.

### P1-4 Typography And Contrast

Files:

- `cozmio/src-tauri/src/styles.css`

Tasks:

1. Body font stack:

```css
font-family: "Inter", "Segoe UI", "Microsoft YaHei UI", "Microsoft YaHei", system-ui, -apple-system, BlinkMacSystemFont, sans-serif;
```

2. Body font size: `14px`.
3. Normal text color: near-black, not low-contrast beige.
4. Secondary text no smaller than `12px`.
5. Form fields use at least `14px`.
6. Mono font only for ids, paths, commands, model ids, trace ids.

Acceptance:

- At 1125x852, settings labels and nav are readable without zoom.
- Important labels do not use low-contrast beige.

## Verification

Run after implementation:

1. `cargo fmt -p cozmio`
2. `cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`
3. Desktop screenshot verification:
   - `工作台`
   - `会话`
   - `设置 / 常规`
   - `设置 / 模型`

Record result in:

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

## Completion Rule

Phase 1 is complete only when:

- UI shell and settings architecture are implemented.
- Verification result is written honestly.
- Handoff names the next phase.
- No future executor needs to infer whether popup polish is still the main direction.
