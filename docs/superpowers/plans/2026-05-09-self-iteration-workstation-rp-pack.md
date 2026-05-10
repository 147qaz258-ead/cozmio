# Self-Iteration Workstation RP Pack

Date: 2026-05-09
Status: executable RP pack + progress tracker
Scope: first build pack for making Cozmio visibly help build Cozmio

## Purpose

This RP pack is the immediate implementation plan after the strategic roadmap. It is narrower than the complete roadmap and should be executed first.

Goal:

> Open Cozmio desktop, see a readable Chinese workstation, create or observe a Cozmio self-iteration session, connect execution evidence, and record verification/handoff.

## Pack Boundary

Included:

- direction freeze;
- desktop UI shell rebuild;
- trace ledger minimum;
- Claude Code hook observability minimum;
- session center minimum;
- self-iteration session proposal minimum.

Excluded:

- full cyber boss autonomy;
- multi-executor marketplace;
- public web relaunch;
- full memory provenance workbench;
- full eval harness beyond seed cases.

## Current Progress

This pack is no longer entirely future work. Current implementation state:

| RP | Status | Evidence | Remaining Work |
|----|--------|----------|----------------|
| RP-0 Freeze Direction | Done | `feature_list.json` and `claude-progress.txt` point at `SELF-ITERATION-WORKSTATION`. | None, except keeping future docs aligned. |
| RP-1 Desktop Shell | Done, screenshot pending | Chinese nav, SVG icons, category Settings, readable typography, Memory/History copy cleanup. | Run live Tauri screenshots and record paths. |
| RP-2 Trace Ledger Minimum | Done, durability pass | `trace_ledger.rs` has factual event validation, JSONL persistence, disk reload/truncation tests, and module-level disk test lock. | Broader source-ref coverage and live UI evidence. |
| RP-3 Claude Code Hook Observer | Done, provider pass | `claude_code_observer.rs` has hook event persistence, hook receiver, local hook installer, transcript import, import-state persistence, session linkage, `auto_link_by_cwd` caller integration, bounded `session-links.jsonl`, and hook `exe_path` validation. | Live desktop verification with real hook/transcript data. |
| RP-4 Session Center Minimum | Done at code level, screenshot pending | `Sessions.js`, normalized executor sessions/events, trace events, observer status, self-iteration action exist. | Live Tauri screenshots with real hook/transcript data. |
| RP-5 Self-Iteration Proposal | Partial | `self_iteration.rs` reads flywheel/git facts and creates pending proposal. | User review-to-dispatch path and relay linkage. |
| RP-6 Verification/Handoff | Done for code-level stack | `verification/last_result.json`, `feature_list.json`, and `claude-progress.txt` record the completed code-level stack and 181 + 3 passing tests. | Add screenshot evidence after live desktop run. |
| RP-E0 Executor Adapter Contract | Done | `executor_adapter.rs`, `list_executor_adapters`, `list_executor_events`, `executor_events`, and Session Center normalized timeline implemented. | Future adapters for Codex/OpenHands/Shell/Browser Agent. |

## Architecture Correction

Before expanding RP-2/RP-3/RP-4, implement the Executor Adapter Contract from:

- `D:/C_Projects/Agent/cozmio/docs/superpowers/specs/2026-05-09-executor-adapter-middle-layer-architecture.md`

Reason:

- Relay dispatch exists, but Relay is not a full multi-executor abstraction.
- Trace Ledger records evidence, but it should reference normalized executor events.
- Claude Code observer exists, but it must become `ClaudeCodeAdapter`.
- Session Center must render Cozmio sessions/events, not Claude Code-specific output.

RP-E0 has now been implemented as the minimum executor-agnostic layer. The Claude Code observability stack has also reached code-level pass: Trace Ledger persistence, ClaudeCodeAdapter mapping, hook event persistence, receiver, local installer, transcript import, session linkage, automatic cwd-based linking, bounded session-link persistence, and hook `exe_path` validation are implemented. The next RP should prove the live desktop UI with real Claude Code hook/transcript data.

## RP-0: Freeze Direction

### Files

- `D:/C_Projects/Agent/cozmio/feature_list.json`
- `D:/C_Projects/Agent/cozmio/claude-progress.txt`
- `D:/C_Projects/Agent/cozmio/verification/last_result.json`

### Tasks

1. Add or update feature:

```json
{
  "id": "SELF-ITERATION-WORKSTATION",
  "title": "Cozmio 自我迭代工位",
  "type": "agent_system",
  "status": "in_progress",
  "verification_script": "cargo check -p cozmio && desktop screenshot verification",
  "notes": "主线从弹窗优化转向本地 Agent 工作站：会话、执行端、轨迹、记忆、验证。"
}
```

2. Set `current_task_id` to `SELF-ITERATION-WORKSTATION`.
3. Add `POPUP-TRIGGER` note:

```text
Popup trigger is enabling infrastructure, not product center.
```

4. Put at top of `claude-progress.txt`:

```markdown
Current main task:
- ID: SELF-ITERATION-WORKSTATION
- Title: Cozmio Self-Iteration Workstation
- Status: IN_PROGRESS
- Next RP: RP-1 Desktop Shell Visual And Language Rebuild
```

### Acceptance

- `feature_list.json` current task id is `SELF-ITERATION-WORKSTATION`.
- `claude-progress.txt` first task is workstation, not popup.
- Verification result records this as plan/flywheel update.

## RP-1: Desktop Shell Visual And Language Rebuild

### Files

- `cozmio/src-tauri/src/components/App.js`
- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/components/StatusPanel.js`
- `cozmio/src-tauri/src/components/HistoryList.js`
- `cozmio/src-tauri/src/styles.css`

### Tasks

1. Add icon helper to `App.js`.
2. Replace nav:

```text
STATUS -> 工作台
HISTORY -> 会话
MEMORY -> 记忆
CONFIG -> 设置
```

3. Replace nav glyphs with inline SVG.
4. Change global font to sans.
5. Convert settings strings to Chinese.
6. Rebuild Settings with internal categories.
7. Add `Sessions.js` empty skeleton if needed.

### Acceptance

- Screenshot proves Chinese UI and readable text.
- No default visible English UI labels except technical nouns.
- No emoji/decorative unicode nav icons.
- `cargo check -p cozmio` passes.

## RP-2: Trace Ledger Minimum

### Files

- `cozmio/src-tauri/src/trace_ledger.rs`
- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/relay_bridge.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/tests/semantic_boundary.rs`

### Tasks

1. Add trace event structs.
2. Add append/list storage.
3. Add trace events for:
   - observation;
   - model output;
   - popup tool call;
   - user confirmation;
   - relay dispatch;
   - relay result/error.
4. Add Tauri command `list_trace_events`.

### Acceptance

- Tests prove event whitelist rejects semantic labels.
- Dispatch produces trace events.
- UI/session can retrieve events by trace id.
- After RP-E0, trace events must be able to cite normalized executor events through source refs.

## RP-3: Claude Code Hook Observer Minimum

### Files

- `cozmio/src-tauri/src/claude_code_observer.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/components/Sessions.js`

### Tasks

1. Add hook event structs.
2. Add hook receiver command/helper.
3. Add local hook install preview.
4. Add connection status UI.
5. Capture:
   - `session_id`
   - `transcript_path`
   - `cwd`
   - `permission_mode`
   - `hook_event_name`
   - `last_assistant_message` for Stop if present.

### Acceptance

- Sample hook JSON can be ingested.
- UI says "Claude Code 观测未连接" before installation.
- UI shows session id after sample event.
- Claude Code hook events are exposed to the product through `ClaudeCodeAdapter`, not direct UI-specific Claude Code fields.

## RP-4: Session Center Minimum

### Files

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/executor_session_registry.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/styles.css`

### Tasks

1. Add `list_executor_sessions` command if missing.
2. Add `get_executor_session_detail`.
3. Show session list.
4. Show empty, pending, running, completed, failed, unknown.
5. Show trace timeline if available.

### Acceptance

- Empty page works.
- A manually inserted/test session appears.
- No fake completed/running sessions.
- Common timeline reads normalized session/event data. Provider-specific raw output stays behind a provider detail layer.

## RP-5: Self-Iteration Session Proposal

### Files

- `cozmio/src-tauri/src/self_iteration.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/prompt_context.rs`

### Tasks

1. Add command:

```rust
create_self_iteration_session(user_goal: String) -> PendingSessionProposal
```

2. Read factual files:
   - `claude-progress.txt`
   - `feature_list.json`
   - `verification/last_result.json`
   - git status short
   - recent commits
3. Build source refs.
4. Ask model for natural-language proposal.
5. Show pending session.
6. User confirms dispatch.

### Acceptance

- Packet contains source refs.
- Missing files produce unavailable facts, not crash.
- Rust does not infer semantic labels.
- User can inspect before dispatch.

## RP-6: Verification And Handoff

### Files

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

### Tasks

1. Run:
   - `cargo check -p cozmio`
   - targeted tests added in RP-2/RP-3/RP-4/RP-5
2. Capture desktop screenshots.
3. Record:
   - commands;
   - screenshots;
   - changed files;
   - remaining risks;
   - next RP.

### Acceptance

- Verification file exists and says pass/fail honestly.
- Handoff points to next locked RP.

## RP-E0: Executor Adapter Contract Minimum

### Files

- `cozmio/src-tauri/src/executor_adapter.rs`
- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/trace_ledger.rs`
- `cozmio/src-tauri/src/claude_code_observer.rs`
- `cozmio/src-tauri/src/components/Sessions.js`

### Tasks

1. Define normalized executor structs:
   - `ExecutorAdapterInfo`
   - `ExecutorCapability`
   - `ExecutorConnectionStatus`
   - `ExecutorSession`
   - `ExecutorEvent`
2. Add allowed event kinds:
   - `session_started`
   - `session_ended`
   - `assistant_message`
   - `tool_call`
   - `tool_result`
   - `stdout`
   - `stderr`
   - `file_changed`
   - `permission_requested`
   - `permission_denied`
   - `artifact_created`
   - `verification_started`
   - `verification_result`
   - `error`
3. Add Relay adapter mapping for existing relay session/progress/result facts.
4. Add Claude Code adapter mapping for hook events.
5. Add commands:
   - `list_executor_adapters`
   - `list_executor_events(session_id)`
6. Update `Sessions.js` common timeline to read `ExecutorEvent`.
7. Keep raw Claude Code fields in provider detail.

### Acceptance

- The UI can show the same common timeline for a Relay-backed session and a Claude Code hook-backed session.
- No common Session Center component reads `transcript_path` or `last_assistant_message` directly.
- Unknown or unsupported capabilities display as `不可用` or `未知`, not false success.
- Semantic boundary tests reject business/intent labels in executor event kinds.

### Verification

- `cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`
- Targeted executor adapter tests.
- `node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`

### Current Status

- Done as minimum contract.
- Verification passed:
  - `node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`
  - `cargo fmt --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`
  - `cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio executor_adapter`
  - `cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio trace_ledger`
  - `cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio --test semantic_boundary`
  - `cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`

## First Demo Script After Pack

1. Open Cozmio.
2. Left nav is Chinese and readable.
3. Open `会话`.
4. See empty or existing sessions.
5. Click `创建自我迭代会话`.
6. Cozmio reads project flywheel facts.
7. Cozmio shows pending proposal.
8. User confirms.
9. Relay/Claude Code session appears.
10. Trace timeline shows factual events.
11. Completion updates verification/handoff.

## Stop Conditions

Stop and ask user if:

- implementation requires destructive git commands;
- hook install would modify user-level settings;
- transcript path points outside expected Claude Code/project location;
- code changes require changing core semantic boundary;
- UI would need fake demo data to look complete.

## Done Means

The RP pack is complete when the user can say:

> Cozmio now has a readable desktop workstation and the first real path for observing or creating Cozmio self-iteration sessions.

This sentence is now true at the minimum-contract level. The remaining work is making the event sources durable, connecting real Claude Code transcripts, and proving the UI visually in a live desktop run.
