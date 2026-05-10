# Cozmio Self-Iteration Workstation Master Plan

Date: 2026-05-09
Status: locked strategy + implementation roadmap
Product stage: Human-led self-iteration -> agent-session workstation -> cyber boss

Related direction memo:

- `D:/C_Projects/Agent/cozmio/docs/superpowers/research/2026-05-09-agent-workstation-infrastructure-direction.md` — agent workstation infrastructure research and teacher-facing talk track.

Related execution plans:

- `D:/C_Projects/Agent/cozmio/docs/superpowers/plans/2026-05-09-cozmio-complete-execution-roadmap.md` — full phase roadmap from direction freeze to public demo.
- `D:/C_Projects/Agent/cozmio/docs/superpowers/plans/2026-05-09-self-iteration-workstation-rp-pack.md` — first executable RP pack for building the initial trusted workstation.
- `D:/C_Projects/Agent/cozmio/docs/superpowers/plans/2026-05-09-desktop-workstation-ui-implementation-plan.md` — detailed desktop visual/language/settings rebuild plan.
- `D:/C_Projects/Agent/cozmio/docs/superpowers/plans/2026-05-09-claude-code-observability-integration-plan.md` — Claude Code hooks/session/transcript observability plan.
- `D:/C_Projects/Agent/cozmio/docs/superpowers/plans/2026-05-09-agent-infrastructure-implementation-plan.md` — trace/eval/memory/executor/shadow/decision/autonomy/recovery infrastructure plan.
- `D:/C_Projects/Agent/cozmio/docs/superpowers/specs/2026-05-09-executor-adapter-middle-layer-architecture.md` — architecture decision that Claude Code is the first adapter, not the product architecture.

## Current Progress Snapshot

Current repository state after the first implementation pass:

| Area | Status | Notes |
|------|--------|-------|
| Direction freeze | Done | Flywheel points at `SELF-ITERATION-WORKSTATION`; popup is marked enabling infrastructure. |
| Desktop shell | Done, visual verification pending | Chinese nav, SVG icons, category Settings, readable system sans typography, visible Memory/History cleanup. |
| Trace Ledger | Done at code level | Factual JSONL persistence, semantic-label rejection, disk reload/truncation tests, and adapter-aligned events exist. |
| Claude Code observer | Done at code level | Hook fact ingestion/status, persistence, receiver, installer, transcript importer, import-state persistence, linkage, and adapter conversion exist. |
| Session Center | Done at code level, visual verification pending | Sessions page renders normalized `ExecutorEvent`; live UI evidence and richer provider detail remain. |
| Self-iteration proposal | Partial | Pending proposal command exists; review-to-dispatch path pending. |
| Executor Adapter | Done as minimum contract | `executor_adapter.rs`, adapter commands, normalized events, and Session Center common timeline exist. |
| Memory provenance/eval/shadow/autonomy/recovery/demo | Not implemented for this new line | Older memory foundations exist but not the full workstation loop. |

Canonical next RP:

- Run live desktop verification with real Claude Code hook/transcript data. The previous code non-blockers are closed: `auto_link_by_cwd` is wired into hook ingestion, `session-links.jsonl` is bounded, and hook installer `exe_path` is validated before preview/install writes.

## One Sentence

Cozmio must become the local control layer for real agent work: it observes the user's project workspace, creates visible task sessions, dispatches stronger executors when useful, records evidence and results, and feeds high-value natural-language memory back into future agents without moving semantic judgment into system code.

## Product Thesis

The current project should stop optimizing around popups as the main product. Popups are only one notification surface. The core product is a local AI agent workstation that makes agent work visible, controllable, reviewable, and reusable.

The first monetizable wedge is not a general cyber boss. The first wedge is:

> Cozmio helps its builder iterate Cozmio by managing AI coding sessions, long-term memory, project handoff, execution status, and verification.

This is the smallest real "行万里路" loop available now because the repository, git, tests, desktop runtime, relay, execution agent, project memory, and product decisions all exist in one local task space.

## Current Truth

Files inspected:

- `D:/C_Projects/Agent/cozmio/claude-progress.txt` — current flywheel says the Claude Code observability stack passed code-level verification.
- `D:/C_Projects/Agent/cozmio/feature_list.json` — current task id is now `SELF-ITERATION-WORKSTATION`; many base capabilities are already marked pass.
- `D:/C_Projects/Agent/cozmio/verification/last_result.json` — latest verification records the Claude Code observability stack as `pass_claude_code_observability_stack_visual_verification_pending`; full Rust tests and semantic boundary tests passed.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/main_loop.rs` — runtime observes the active window, records factual observations, builds prompt context, and waits when pending confirmation or active task exists.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/relay_bridge.rs` — confirmed tasks are dispatched through Relay with trace id, source window, process name, task text, and runtime factual context.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/executor_session_registry.rs` — session summaries exist in memory; `ExecutorSessionDetail.turns` currently returns `Vec::new()`.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/commands.rs` — Tauri commands expose current UI state and confirmation flow; `AppState` has `current_task`, `relay_execution`, and `inference_source`, but no persistent session workspace state.
- `D:/C_Projects/Agent/cozmio/cozmio/cozmio_memory/src/agent_memory.rs` — long-term memory already stores natural-language `body`, lifecycle/layer metadata, provenance source refs, and operation history.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/memory_consolidation.rs` — consolidation prompt asks the model to propose memory operations with natural language body and required source refs, but transports operation commands as JSON.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/App.js` — desktop shell now uses Chinese navigation and SVG icons; screenshot verification remains pending.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Settings.js` — desktop settings page now has category navigation and mostly Chinese labels; live save/reset click verification remains pending.
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/styles.css` — desktop UI now uses readable system sans typography and updated shell/settings styles; live visual review remains pending.
- `D:/C_Projects/Agent/cozmio/web/src/components/use/Workspace.tsx` — web workspace is a task submission and agent network surface, not the desktop execution workstation.
- `D:/C_Projects/Agent/cozmio/web/src/components/use/TaskDetail.tsx` — web task detail can show prompt, source, result, error, and timeline, but this is API task history, not local executor session truth.

Existing runtime path:

Window observation -> factual experience record -> model judgment -> explicit `request_user_attention` tool call -> pending confirmation -> user confirm -> Box inference -> Relay dispatch -> execution state update -> verification record and progress files.

Known mismatch:

- The project direction drifted toward making popup behavior better, but the product value is not the popup. The product value is the control plane and visible work session.
- Existing `ExecutorSessionDetail` does not yet show real executor transcript turns.
- The current Session Center exists but must become executor-agnostic.
- Existing web task UI uses task/application API objects, while the desktop product needs local `task session` and `execution run` as the primary user objects.
- Existing desktop UI has been improved, but live screenshot verification and full copy audit remain.
- The memory layer is closer to the right shape than suspected because `AgentMemory.body` is natural language. The risk is not "JSON exists"; the risk is allowing JSON/schema fields to become the source of semantic truth.
- Claude Code observer is useful, but it is not the product architecture. It must become `ClaudeCodeAdapter`.
- Git working tree is very dirty. Future execution must avoid broad refactors and must not revert unrelated user changes.

## Product Stages

### Stage 1: Human-Led Self-Iteration

User is still the product owner. Cozmio organizes the project context, proposes or creates sessions, asks for confirmation on meaningful execution, and sends work to Claude Code/Codex or other executors. Cozmio does not decide company direction.

Success criterion:

- The user can open Cozmio and see a real "Cozmio self-iteration" session with source facts, dispatched executor, progress, result, and next handoff.

### Stage 2: Agent Session Workstation

Cozmio manages multiple execution sessions as a digital workstation. It can show which executor is running, blocked, completed, failed, or waiting for user decision.

Success criterion:

- The user can trust Cozmio as the home screen for agent work instead of checking scattered terminals, chats, files, and logs.

### Stage 3: Cyber Boss

Cozmio schedules and coordinates work from long-term goals, market feedback, execution results, and verification evidence. This stage is not the MVP. It emerges only after Stage 1 and Stage 2 produce reliable execution data.

Success criterion:

- Cozmio can propose resource allocation, stop low-value tasks, and start high-value tasks while preserving user-owned strategic goals and permission gates.

## Agent Boundary

Model owns:

- Interpreting what the current page, project files, recent results, and user text imply.
- Deciding whether a situation deserves a session proposal, memory update, executor dispatch, or abstention.
- Producing natural-language rationale and task text for stronger executors.

Code owns:

- Capturing factual observations: timestamp, window title, process, trace id, source refs, file paths, git status, test results, execution ids, executor process state.
- Enforcing safety gates: file permissions, git destructive operations, command allowlists, user confirmation, local/cloud routing limits.
- Persisting session state and provenance.
- Rendering only states backed by execution truth.

User owns:

- Product goals, budget, dangerous permissions, strategic direction, and final acceptance of major changes.
- Permission to execute high-risk actions such as code edits, dependency changes, commits, pushes, release operations, payment logic, external calls, and deletion.

Executor owns:

- Running Claude Code/Codex/other agents, editing files, running commands, returning logs, diffs, errors, and results.
- Never pretending success without verification output.

UI owns:

- Showing task sessions, execution runs, provenance, transcript snippets, diffs, results, and required user decisions.
- UI does not decide whether the work is semantically important.
- UI never shows `running` without real dispatch/session/process evidence and never shows `completed` without real result evidence.

## Product Experience Contract

Primary user objects:

- `task session`
- `execution run`
- `memory note`
- `handoff`
- `result`

Forbidden primary user objects:

- raw JSON
- parser output
- IPC state
- debug log
- executor registry

User visible flow:

1. User is working in Claude Code/Codex or looking at Cozmio.
2. Cozmio creates or proposes a self-iteration task session with source facts and model rationale.
3. User confirms execution or manually starts it from the workstation.
4. Cozmio shows the executor session: status, transcript/progress, files touched, tests run, and pending decisions.
5. On completion/failure, Cozmio writes verification/handoff artifacts and proposes memory updates.

Required UI states:

- Empty: "No local agent sessions yet. Start a Cozmio self-iteration session."
- Pending: "Cozmio prepared a session from observed project context. Review before dispatch."
- Running: "Executor is running" plus real executor/session id and recent progress.
- Completed: "Execution completed" plus result summary, verification evidence, changed files, and next handoff.
- Failed: "Execution failed" plus error source, last progress event, and retry/inspect actions.
- Unknown/unavailable: "Executor session status unavailable" when truth source is missing.

Desktop visual and language contract:

- Default desktop language for the current product cycle is Simplified Chinese.
- English is allowed only for proper nouns, model names, protocol names, file paths, commands, and executor names such as `Claude Code`, `Codex`, `Relay`, `Ollama`, `git`, and `cargo`.
- Do not mix English section headings with Chinese body copy. If multilingual support is implemented, all user-facing strings must go through one i18n dictionary and language setting.
- Left navigation must use stable icon components or inline SVG symbols, not emoji or decorative unicode glyphs.
- Normal UI text must use a readable system sans font stack. Mono fonts are reserved for commands, IDs, file paths, logs, and code.
- Settings and use surfaces must be separated. Settings is for configuration and permissions; Workstation/Sessions is for doing and reviewing work.
- The desktop shell should follow the Codex-style information architecture: quiet left rail, clear active state, settings categories on the left, content forms on the right, generous spacing, and readable contrast.

## Strategic Roadmap

### RP-INFRA: Agent Workstation Infrastructure Research Track

User-visible result:

- The project has a persistent direction memo explaining why Cozmio should build trace, eval, memory provenance, executor adapters, shadow mode, decision queue, autonomy budget, and recovery loop as infrastructure rather than one-off features.

Files:

- `D:/C_Projects/Agent/cozmio/docs/superpowers/research/2026-05-09-agent-workstation-infrastructure-direction.md`

Implementation:

- Keep this document as strategy input for future RP planning.
- Do not force every infrastructure idea into the immediate MVP.
- Promote items into the implementation roadmap only when they unlock the next visible workstation slice.

Status: done.

### RP-0: Freeze The New Product Direction

User-visible result:

- The repository contains one canonical master plan saying Cozmio is building a self-iteration workstation first, not a popup product.

Files:

- `D:/C_Projects/Agent/cozmio/docs/superpowers/plans/2026-05-09-cozmio-self-iteration-workstation-master-plan.md`
- `D:/C_Projects/Agent/cozmio/claude-progress.txt`
- `D:/C_Projects/Agent/cozmio/feature_list.json`

Implementation:

- Add a new feature id: `SELF-ITERATION-WORKSTATION`.
- Mark old popup work as enabling infrastructure, not current main task.
- Set current task id to `SELF-ITERATION-WORKSTATION`.
- Add next-session handoff stating that future work should be sliced around visible task sessions and execution truth.

Verification:

- Read `feature_list.json` and confirm current task is `SELF-ITERATION-WORKSTATION`.
- Read `claude-progress.txt` and confirm the next session handoff says popup is not the product center.

Status: done.

### RP-1: Desktop Shell Visual And Language Rebuild

User-visible result:

- The desktop app stops looking like a debug/config console and becomes a readable product shell. The left rail uses real icons, all default UI copy is Simplified Chinese, settings and usage surfaces are separated, and the typography is legible.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/App.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Settings.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/StatusPanel.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/HistoryList.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/MemoryInspector.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/styles.css`

Implementation shape:

- Replace sidebar unicode/emoji glyphs with a local icon helper:
  - `createIcon(name)` returns inline SVG for `workstation`, `sessions`, `memory`, `settings`, and later `executors`.
  - No nav item may use emoji or raw unicode decoration.
- Rename primary navigation to Chinese:
  - `工作台`
  - `会话`
  - `记忆`
  - `设置`
- Split settings from usage:
  - Workstation/status page shows active work, pending handoff, relay/executor state, and recent progress.
  - Settings page contains model, observation, execution permission, memory, update, and appearance configuration only.
- Rebuild Settings page as Codex-like settings:
  - left settings category list inside the settings page: `常规`, `模型`, `观察`, `执行`, `记忆`, `更新`, `外观`
  - right content area shows the selected category form
  - default category is `常规`
- Establish language policy:
  - Current release uses Simplified Chinese only for user-facing labels, help text, buttons, empty states, and section titles.
  - Technical nouns remain literal: `Ollama URL`, model ids, `Relay`, `Claude Code`, `Codex`, commands, file paths.
  - Do not add a partial i18n system in this RP. Add an i18n dictionary only if the implementation converts every string in the desktop shell path touched by this RP.
- Establish typography policy:
  - Body font: system sans stack.
  - Mono font only for IDs, command text, code, logs, model names, and file paths.
  - Minimum normal text size: 14px.
  - Main content labels and body copy must meet readable contrast against the warm background.
- Keep the warm paper visual direction only if readability passes. Reduce low-contrast beige-on-cream text where labels are hard to read.

Verification:

- `cargo check -p cozmio`
- Manual desktop run: left rail contains no emoji/unicode decorative icons and default visible labels are Chinese.
- Manual desktop run: Settings has category navigation and no mixed `CONFIG`/`MODEL`/`Refresh`/`SAVE` labels in default Chinese mode.
- Manual screenshot review at 1125x852: body copy and form labels are readable without zoom.

Status: done, visual verification pending.

### RP-2: Desktop Session Center Empty/Pending State

User-visible result:

- The desktop app has a local "Sessions" or "Workstation" page where the user sees real local session state instead of only settings/history/minidot.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/*.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/commands.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/main.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/capabilities/default.json`

Implementation shape:

- Add Tauri commands:
  - `list_executor_sessions(limit) -> Vec<ExecutorSessionSummary>`
  - `get_executor_session_detail(cozmio_trace_id) -> ExecutorSessionDetail`
- Build a desktop component `Sessions.js`.
- Show empty, pending, running, completed, failed, and unknown states.
- Source all visible execution status from `executor_session_registry`, `current_task`, and `relay_execution`.
- Do not show fake demo sessions in desktop runtime.

Verification:

- `cargo test -p cozmio executor_session_registry`
- `cargo check -p cozmio`
- Manual desktop run: open Sessions page and verify empty state appears when no sessions exist.

Status: partial.

### RP-3: Record Real Executor Runs As Task Sessions

User-visible result:

- When a task is confirmed and dispatched, it appears as a session card in the desktop workstation.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/relay_bridge.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/executor_session_registry.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/commands.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/tests/semantic_boundary.rs`

Implementation shape:

- On relay session creation, call `record_dispatched_session` with:
  - `cozmio_trace_id`
  - `relay_session_id`
  - `executor_target`
  - `dispatched_at`
  - `last_activity_at`
  - `task_brief`
  - `status = Dispatched` or `Running`
  - `log_source` if available
- On relay progress/result/error, call `update_session_status`.
- Add tests that prove ordinary model text cannot create a session; only dispatch truth can.

Verification:

- `cargo test -p cozmio executor_session_registry`
- `cargo test -p cozmio --test semantic_boundary`
- `cargo test -p cozmio`

Status: partial.

### RP-4: Session Detail Timeline With Execution Truth

User-visible result:

- A session detail page shows a timeline similar to Claude Code/Codex: dispatch, progress events, tool calls if available, result, error, and verification.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/executor_session_registry.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/relay_bridge.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/ledger.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`

Implementation shape:

- Extend `ExecutorTurn` into an event model with:
  - `timestamp`
  - `event_kind`
  - `title`
  - `body`
  - `source_type`
  - `source_ref`
  - optional `tool_name`
- Populate timeline from relay progress and result events first.
- Add external transcript import later only if the executor exposes a stable transcript path.
- Display `unknown` instead of fabricated transcript entries when event source is missing.

Verification:

- Unit test: detail for a dispatched session with progress contains timeline events in chronological order.
- Unit test: detail for a session without events returns empty timeline and `unknown`/not-connected copy, not placeholder content.
- Manual desktop run: dispatch one task and confirm session detail updates.

Status: partial.

### RP-5: Cozmio Self-Iteration Session Creator

User-visible result:

- The user can start a "Improve Cozmio" session from the desktop workstation. Cozmio reads the local flywheel context and prepares an execution packet for Claude Code/Codex.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/commands.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/relay_bridge.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/prompt_context.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`

Implementation shape:

- Add command `create_self_iteration_session(user_goal: String)`.
- It reads only factual files:
  - `claude-progress.txt`
  - `feature_list.json`
  - `verification/last_result.json`
  - `git status --short`
  - recent commits
- It does not decide the product meaning in Rust.
- It creates a pending session proposal with source refs and a model-generated rationale.
- Dispatch requires user confirmation in Stage 1.

Verification:

- Test missing file behavior: missing verification file creates a packet with `verification_status = unavailable`, not failure.
- Test semantic boundary: Rust packet contains facts and paths, not labels like `stuck`, `wrong_direction`, `good_strategy`, or `cyber_boss_ready`.
- Manual: create self-iteration session and inspect packet text before dispatch.

Status: partial.

### RP-E0: Executor Adapter Contract Minimum

User-visible result:

- The desktop Session Center can represent Relay, Claude Code, Codex, OpenHands, Shell, and Browser Agent through one common Cozmio session/event model instead of a Claude Code-specific page model.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/executor_adapter.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/main.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/commands.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/trace_ledger.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/claude_code_observer.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`

Implementation shape:

- Define:
  - `ExecutorAdapterInfo`
  - `ExecutorCapability`
  - `ExecutorConnectionStatus`
  - `ExecutorSession`
  - `ExecutorEvent`
- Add adapter registry entries:
  - `relay`
  - `claude-code`
- Map Relay session/progress/result facts into normalized executor events.
- Map Claude Code hook facts into normalized executor events.
- Keep Claude Code `transcript_path`, `last_assistant_message`, and raw hook references in provider detail, not the common timeline.
- Add commands:
  - `list_executor_adapters`
  - `list_executor_events(session_id)`

Verification:

- `cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`
- Targeted executor adapter tests.
- `node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`

Status: done as minimum contract.

### RP-6: Memory As Natural-Language Infrastructure For Other Agents

User-visible result:

- Cozmio memory becomes a stable local context source that other agents can query. Memory bodies remain natural language; structured fields only index, filter, and cite provenance.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/cozmio_memory/src/agent_memory.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/cozmio_memory/src/search.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/memory-cli/*`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/memory_commands.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/memory_consolidation.rs`

Implementation shape:

- Define `MemoryNote` output for CLI/API:
  - `body`
  - `source_refs`
  - `layer`
  - `lifecycle`
  - `created_at`
  - `confidence_context` as natural language, not numeric semantic label
- Keep operation transport JSON because tools need structured calls.
- Forbid downstream callers from treating layer/tag as semantic conclusion.
- Add CLI command:
  - `memory-cli recall --project cozmio --query "<natural language>" --format markdown`
- Return markdown first and JSON as optional machine envelope.

Verification:

- Unit test: memory write requires non-empty body and source refs.
- CLI smoke test: recall returns natural-language bodies with provenance.
- Semantic test: exported memory does not expose internal parser output as primary content.

Status: locked.

### RP-7: Permission And Autonomy Ladder

User-visible result:

- The workstation clearly shows whether a task is manual, confirm-before-dispatch, or default-execute.

Files:

- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/config.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/commands.rs`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Settings.js`
- `D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`

Implementation shape:

- Add autonomy modes:
  - `observe_only`
  - `confirm_dispatch`
  - `auto_dispatch_low_risk`
- Stage 1 default is `confirm_dispatch`.
- Low-risk means only:
  - read files
  - create plan docs
  - run non-mutating status commands
  - run tests/checks
- Code edits, dependency changes, git commits, pushes, release operations, file deletion, credential access, and external paid calls always require user confirmation.

Verification:

- Config test: default autonomy mode is `confirm_dispatch`.
- Command test: low-risk mode refuses destructive or mutating actions without explicit confirmation.
- UI test/manual: mode appears in session proposal.

Status: locked.

### RP-8: Public Demo Narrative And Payment Hypothesis

User-visible result:

- The project can be explained and sold as "local AI agent workstation for real work sessions", not as "popup reminder hardware".

Files:

- `D:/C_Projects/Agent/cozmio/web/src/lib/site-config.ts`
- `D:/C_Projects/Agent/cozmio/web/src/components/cozmio/HomePage.tsx`
- `D:/C_Projects/Agent/cozmio/web/src/components/use/Workspace.tsx`
- `D:/C_Projects/Agent/cozmio/docs/*`

Implementation shape:

- Landing narrative:
  - "Cozmio watches real agent work, shows every execution session, remembers what matters, and helps dispatch the next agent."
- First paid user:
  - AI-heavy developers and small teams using Claude Code/Codex/Cursor daily.
- First paid job:
  - reduce wasted agent sessions, preserve project context, expose running work, and build a reusable memory layer.
- Pricing hypothesis:
  - individual pro: monthly subscription for local workstation + memory
  - team: per-seat or per-workspace for shared execution history and memory source
  - service wedge: paid forward-deployed setup for teams trying to build agent workflows

Verification:

- Static web build passes.
- Product copy no longer centers on popup.
- Demo script shows a real self-iteration execution session.

Status: locked.

## Execution Order

Canonical execution order:

1. Read `2026-05-09-cozmio-complete-execution-roadmap.md`.
2. Execute `2026-05-09-self-iteration-workstation-rp-pack.md`.
3. Use `2026-05-09-desktop-workstation-ui-implementation-plan.md` for remaining visual verification and UI refactors.
4. Use `2026-05-09-agent-infrastructure-implementation-plan.md` for RP-E0 Executor Adapter Contract.
5. Use `2026-05-09-claude-code-observability-integration-plan.md` only after Claude Code is being implemented as `ClaudeCodeAdapter`.
6. Use `2026-05-09-executor-adapter-middle-layer-architecture.md` as the architecture guardrail for every executor-related change.
7. Return to this master plan after each RP and update flywheel files.

Roadmap order from the current state:

1. RP-0: freeze direction in project flywheel. Done.
2. RP-1: desktop shell visual and language rebuild. Done, visual verification pending.
3. RP-E0: Executor Adapter Contract Minimum. Done as minimum contract.
4. RP-2: trace ledger JSONL persistence and normalized executor event alignment. Done at code level.
5. RP-3: Claude Code observability as fuller `ClaudeCodeAdapter`. Done at code level.
6. RP-4: desktop session center live evidence and richer provider detail.
7. RP-5: wire `auto_link_by_cwd`, cap session links, and validate hook installer `exe_path`. Done at code level.
8. RP-6: record real executor runs through adapter events.
9. RP-7: session detail timeline with provider detail/raw refs.
10. RP-8: self-iteration session creator review-to-dispatch.
11. RP-9: memory CLI/API and provenance for other agents.
12. RP-10: permission/autonomy ladder.
13. RP-11: eval harness, shadow mode, decision queue, recovery loop.
14. RP-12: public demo and payment hypothesis.

Do not start public demo work before trace, session center, and at least one real executor/Claude Code observability path exist. The public story must be backed by visible execution truth.

## Risk To Verification Mapping

| Risk | Detection | Expected Result |
|------|-----------|-----------------|
| Product drifts back to popup optimization | Read flywheel files | Current task and handoff name workstation/session center as main objective |
| Desktop UI remains untrustworthy | Screenshot review at 1125x852 | Left nav has real icons, Chinese labels, readable typography, and settings/use separation |
| Language remains mixed | Manual scan of desktop shell | Default mode has Chinese UI copy except technical nouns |
| UI shows fake execution | Inspect session page with no relay session | Shows empty/unknown, not running/completed |
| Rust code starts making semantic product judgments | Semantic boundary tests scan packets and fields | No code-produced labels like stuck/wrong_direction/task_stage |
| Memory becomes schema-first semantic truth | Memory export test | Natural-language body is primary, metadata is indexing/provenance only |
| Executor status lies | Session status tests | Running/completed require relay/session/result evidence |
| Self-iteration causes unsafe edits | Permission tests | Mutating actions require confirmation |
| Plan cannot survive dirty worktree | Git status before each RP | Implementation only touches files listed in that RP |

## Non-Goals

- Do not build a generic cyber boss in this cycle.
- Do not optimize popup visual polish as the primary product.
- Do not rewrite memory storage around pure JSON.
- Do not expose raw logs, IPC state, or registries as the main user experience.
- Do not claim multi-executor support until at least one executor session is visible and truthful.
- Do not make system prompts carry business strategy just to land a demo.
- Do not let code infer user intent, task stage, or project direction.

## Completion Standard

For every RP that changes code:

- Run the relevant verification commands.
- Update `D:/C_Projects/Agent/cozmio/verification/last_result.json`.
- Update `D:/C_Projects/Agent/cozmio/feature_list.json`.
- Update `D:/C_Projects/Agent/cozmio/claude-progress.txt`.
- Record remaining risks and next-session handoff.

## Final North Star

Cozmio earns the right to become a cyber boss only by first becoming a trusted workstation for real agent work.

The first proof is not that Cozmio can interrupt the user.

The first proof is that Cozmio can help build Cozmio.
