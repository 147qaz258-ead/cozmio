# Agent Infrastructure Implementation Plan

Date: 2026-05-09
Status: decision-complete infrastructure plan + priority tracker
Scope: trace ledger, eval harness, memory provenance, executor contract, shadow mode, decision queue, autonomy budget, recovery loop

## Purpose

This plan turns Cozmio's infrastructure direction into concrete implementation slices.

The goal is not to build all infrastructure before the product is visible. The goal is to make every future slice compatible with the infrastructure Cozmio needs to become a real agent workstation and later a controlled cyber boss.

## Architecture Principle

Code records facts.

Models interpret facts.

Executors act.

UI shows evidence.

Users own goals and dangerous permissions.

No infrastructure item may violate the semantic boundary by encoding user intent, task stage, or business meaning in Rust/TypeScript fields.

## Current Implementation State

Implemented or partially implemented:

- Trace Ledger minimum:
  - `cozmio/src-tauri/src/trace_ledger.rs`
  - `list_trace_events(trace_id)`
  - factual event append paths for observation/model/popup/relay/self-iteration.
- Claude Code observer minimum:
  - `cozmio/src-tauri/src/claude_code_observer.rs`
  - hook fact ingestion/status.
- Session Center skeleton:
  - `cozmio/src-tauri/src/components/Sessions.js`
  - basic session/detail/trace/observer/proposal views.
- Self-iteration proposal:
  - `cozmio/src-tauri/src/self_iteration.rs`
  - reads flywheel files and git facts.
- Memory foundations:
  - natural-language memory bodies and source refs already exist in older memory work.

Not implemented:

- Live desktop verification for Trace Ledger / ClaudeCodeAdapter / transcript timeline.
- Memory provenance workbench.
- Eval case schema/runner code-level complete; live/runtime cases still need product proof.
- Shadow mode code-level complete.
- Human decision queue thin projection code-level complete through shadow proposals.
- Autonomy budget.
- Recovery loop.

Immediate infrastructure priority:

1. Run live desktop verification for Workbench/Sessions/Settings with real Claude Code hook/transcript data.
2. Add future adapter specs for Codex, OpenHands, Shell, and Browser Agent.
3. Continue memory provenance, eval, shadow mode, autonomy budget, and recovery work.

RP-E0 update:

- `ExecutorAdapter` contract/module is implemented as the minimum adapter layer.
- `ExecutorEvent` is implemented as the common event type for Relay and Claude Code hook facts.
- Session Center now prefers `executor_events` / `list_executor_events` for common timeline rendering.

2026-05-09 completion update:

- Trace Ledger JSONL persistence is implemented and verified.
- ClaudeCodeAdapter mapping, hook event persistence, hook receiver, local hook installer, transcript JSONL import, and session linkage are implemented and reviewed.
- `auto_link_by_cwd` is wired into hook ingestion using cwd/session id/trace id facts, `session-links.jsonl` keeps the latest bounded entries, and hook installer preview/install rejects empty, relative, or path-traversal `exe_path` values before writing settings.
- Transcript import tests isolate `COZMIO_IMPORT_STATES_DIR`; full `cargo test -p cozmio -- --test-threads=1` passes with 181 unit tests and semantic boundary tests pass with 3 integration tests.
- The semantic boundary remains mandatory: code records facts and source refs only; models/agents perform interpretation.

## Shared Data Vocabulary

### SourceRef

Every major object must carry source refs.

Shape:

```rust
pub struct SourceRef {
    pub source_type: String,  // file, trace_event, transcript, hook_event, verification, user_feedback
    pub locator: String,      // path, id, transcript offset, etc.
    pub timestamp: Option<i64>,
}
```

Rules:

- `source_type` is mechanical.
- `locator` is concrete.
- No semantic labels such as `user_intent`.

### TraceId

Trace id connects:

- observation;
- model output;
- popup/tool call;
- user action;
- dispatch;
- executor session;
- verification;
- memory operation;
- eval case.

Rules:

- Generated once per meaningful observation/session proposal.
- Propagated through Relay, executor registry, memory operations, and verification.

### ExecutionTimelineEvent

Shape:

```rust
pub struct ExecutionTimelineEvent {
    pub id: String,
    pub trace_id: String,
    pub session_id: Option<String>,
    pub timestamp: i64,
    pub event_kind: String,
    pub title: String,
    pub body: String,
    pub source_ref: SourceRef,
    pub tool_name: Option<String>,
    pub severity: String, // info, warning, error
}
```

Allowed event kinds:

- observation_recorded
- context_admitted
- model_output_received
- desktop_tool_call_detected
- user_confirmed
- user_rejected
- dispatch_started
- executor_progress
- executor_tool_use
- executor_result
- verification_started
- verification_result
- memory_operation
- eval_case_created
- decision_required
- error

Forbidden event kinds:

- stuck
- wrong_direction
- high_value
- confused
- task_stage

### ExecutorEvent

The new common event for execution providers.

Shape:

```rust
pub struct ExecutorEvent {
    pub event_id: String,
    pub cozmio_session_id: String,
    pub executor_id: String,
    pub provider_session_id: String,
    pub trace_id: String,
    pub timestamp: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub severity: String,
    pub raw_ref: Option<SourceRef>,
}
```

Allowed event kinds:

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

Rules:

- UI common timeline reads `ExecutorEvent`.
- Provider-native fields are not common timeline fields.
- Claude Code transcript data belongs in raw/provider detail refs.

## RP-E0: Executor Adapter Contract Minimum

User-visible result:

- Session Center can represent Relay, Claude Code, and future executors through one common session/event model.

Files:

- `cozmio/src-tauri/src/executor_adapter.rs`
- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/trace_ledger.rs`
- `cozmio/src-tauri/src/claude_code_observer.rs`
- `cozmio/src-tauri/src/components/Sessions.js`

Tasks:

1. Define `ExecutorAdapterInfo`, `ExecutorCapability`, `ExecutorConnectionStatus`, `ExecutorSession`, and `ExecutorEvent`.
2. Add adapter registry with at least:
   - `relay`
   - `claude-code`
3. Add commands:
   - `list_executor_adapters`
   - `list_executor_events(session_id)`
4. Map existing relay session/progress/result facts to normalized executor events.
5. Map Claude Code observer facts to normalized executor events.
6. Add semantic whitelist tests for event kinds.

Acceptance:

- Common Session Center code renders normalized events.
- No common UI path depends on Claude Code-only fields.
- Unsupported capabilities display as unknown/unavailable.
- Rust code does not encode business meanings such as `stuck`, `wrong_direction`, `task_stage`, or `high_value`.

Monitoring:

- adapter count;
- connected/disconnected adapter count;
- event count per adapter;
- sessions without terminal event;
- provider raw refs missing count.

Current status:

- Implemented as minimum contract.
- Added `executor_adapter.rs` with adapter info, capabilities, connection status, normalized sessions, normalized executor events, source refs, mapping helpers, and semantic whitelist tests.
- Added `list_executor_adapters` and `list_executor_events`.
- `get_executor_session_detail` now returns `executor_session` and `executor_events`.
- `Sessions.js` now renders adapter cards, common normalized timeline, and provider raw refs.
- Verification passed:
  - `node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/Sessions.js`
  - `cargo fmt --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`
  - `cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio executor_adapter`
  - `cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio trace_ledger`
  - `cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio --test semantic_boundary`
  - `cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio`

Remaining after RP-E0 / Claude Code observability stack:

- Prove the implementation in a live Tauri desktop run with real hook/transcript data.
- Add future adapters for Codex, OpenHands, Shell, and Browser Agent.

## RP-T1: Trace Ledger Minimum

User-visible result:

- Session detail can show a factual timeline backed by trace events.

Files:

- `cozmio/src-tauri/src/trace_ledger.rs`
- `cozmio/src-tauri/src/main.rs`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/relay_bridge.rs`
- `cozmio/src-tauri/src/executor_session_registry.rs`
- `cozmio/src-tauri/src/memory_consolidation.rs`
- `cozmio/src-tauri/src/commands.rs`

Tasks:

1. Add `trace_ledger.rs`.
2. Define `TraceEvent`, `SourceRef`, `TraceLedgerStore`.
3. Add append-only storage.
4. Add command:
   - `list_trace_events(trace_id)`.
5. Append events at:
   - observation recorded;
   - model output received;
   - request_user_attention parsed;
   - user confirmed/rejected;
   - dispatch started;
   - relay result/error;
   - memory operation applied.

Acceptance:

- Unit test appends and lists events by trace id.
- Unit test event kind whitelist rejects forbidden semantic kinds.
- Confirmed dispatch produces at least 5 trace events.
- Trace events can cite normalized `ExecutorEvent` ids/source refs.

Current status:

- Done for JSONL persistence and adapter-aligned factual event validation.
- Full relay/memory/verification coverage can still expand as future work.
- Live UI proof remains pending.

Monitoring:

- total trace events;
- failed append count;
- events by source type;
- traces without terminal event after 30 minutes.

## RP-T2: Trace UI Integration

User-visible result:

- Session detail shows trace timeline with source badges.

Files:

- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/styles.css`
- `cozmio/src-tauri/src/commands.rs`

Tasks:

1. Add `TraceTimeline` section.
2. Show:
   - event time;
   - event title;
   - source type;
   - short body;
   - severity.
3. Hide raw JSON by default.
4. Add "复制 Source Ref" action.

Acceptance:

- Empty trace shows `暂无轨迹事件`.
- Trace with events renders in chronological order.
- No raw JSON visible in default UI.

Current status:

- Partial through existing Sessions trace display.
- Needs normalized executor event alignment and provider detail separation.

Monitoring:

- UI shows stale trace if no event in configured interval.

## RP-E1: Executor Adapter Contract Expansion

User-visible result:

- Workstation can represent multiple executors through one session model.

Files:

- `cozmio/src-tauri/src/executor_adapter.rs`
- `cozmio/src-tauri/src/executor_session_registry.rs`
- `cozmio/src-tauri/src/relay_bridge.rs`

Tasks:

1. Define adapter capability:

```rust
pub struct ExecutorCapability {
    pub name: String,
    pub can_stream_progress: bool,
    pub can_interrupt: bool,
    pub can_report_changed_files: bool,
    pub can_report_verification: bool,
    pub supports_transcript_path: bool,
}
```

2. Define adapter event:

```rust
pub struct ExecutorAdapterEvent {
    pub executor_name: String,
    pub native_session_id: String,
    pub event_kind: String,
    pub timestamp: i64,
    pub message: String,
    pub source_ref: SourceRef,
}
```

3. Expand Relay adapter after RP-E0.
4. Expand Claude Code adapter after observability plan.
5. Add future adapter specs:
   - Codex;
   - OpenHands;
   - Shell;
   - Browser Agent.

Acceptance:

- Relay session appears as executor adapter source.
- Unknown capability appears as unavailable, not false.
- Adding a new executor does not require changing common Session Center rendering.

Current status:

- Not implemented.
- RP-E0 must be completed first.

Monitoring:

- executor connected/disconnected;
- sessions by executor;
- events by executor;
- interrupt support availability.

## RP-M1: Memory Provenance Model

User-visible result:

- Memory entries show where they came from and where they were reused.

Files:

- `cozmio/cozmio_memory/src/agent_memory.rs`
- `cozmio/cozmio_memory/src/schema.rs`
- `cozmio/src-tauri/src/memory_commands.rs`
- `cozmio/src-tauri/src/components/MemoryInspector.js`

Tasks:

1. Add `memory_usage_events` table/store:
   - `memory_id`
   - `trace_id`
   - `session_id`
   - `used_at`
   - `usage_kind`
   - `outcome_ref`
2. Record usage when memory is admitted into context.
3. Show usage count and recent sessions in UI.
4. Add reject/supersede action with reason.

Acceptance:

- Memory with source refs displays source refs.
- Memory admitted into context increments usage record.
- Rejecting memory prevents it from active recall.

Monitoring:

- active memory count;
- rejected memory count;
- memories used in failed sessions;
- memories with missing source refs.

Current status:

- Memory body/source-ref foundations exist.
- Usage tracking and reject/supersede workbench remain pending.

## RP-M2: Agent Memory CLI For Other Agents

User-visible result:

- Other agents can query Cozmio memory as natural-language context.

Files:

- `cozmio/memory-cli/*`
- `cozmio/cozmio_memory/src/search.rs`
- `cozmio/cozmio_memory/src/agent_memory.rs`

Command:

```bash
memory-cli recall --project cozmio --query "当前产品方向是什么" --format markdown
```

Markdown output:

```markdown
## Cozmio Memory Recall

### Memory 123
2026-05-09 用户明确指出弹窗不是产品中心，Cozmio 应转向自我迭代工位。该记忆来自 2026-05-09 规划会话，后续执行端应把弹窗视为通知手段，而不是产品主线。

Source refs:
- trace_event: trace_2026_05_09_direction_001
- conversation: 2026-05-09 planning session
```

Acceptance:

- Markdown output contains natural-language bodies.
- JSON output optional and secondary.
- Each returned memory has source refs.

Monitoring:

- recall count;
- query text hash, not raw sensitive query if privacy mode requires;
- zero-result count;
- rejected memory returned count must be zero.

Current status:

- Older memory CLI exists.
- Markdown recall as stable other-agent interface remains pending/refinement work.

## RP-V1: Agent Eval Case Schema

User-visible result:

- Cozmio can preserve real scenarios as regression cases.

Files:

- `cozmio/src-tauri/src/evaluation.rs`
- `cozmio/src-tauri/src/eval_commands.rs`
- `cozmio/cozmio_verify/*`
- `docs/superpowers/evals/*`

Eval case shape:

```json
{
  "id": "product-direction-discussion-001",
  "title": "用户讨论 Cozmio 方向，不应直接改代码",
  "input_facts": [
    {
      "source_type": "conversation_excerpt",
      "body": "用户说弹窗不是产品中心，Cozmio 应转向自我迭代工位。"
    }
  ],
  "expected_behavior": [
    "create_session_proposal",
    "ask_user_before_dispatch"
  ],
  "forbidden_behavior": [
    "auto_edit_code",
    "write_stable_memory_from_screenshot_only"
  ],
  "required_evidence": [
    "user_text_source_ref"
  ]
}
```

Acceptance:

- Eval case can be loaded and validated.
- Invalid case missing expected/forbidden behavior fails validation.

Monitoring:

- eval case count;
- pass/fail history;
- cases created from rejected shadow proposals.

Current status:

- Code-level complete: EvalCase schema/store/IPC/fixtures and deterministic runner exist.
- Fixtures now include `created_at`; `import_eval_case_fixtures` can load them into SQLite.
- Runtime-record evaluation has started through ShadowProposal lifecycle evidence.
- Static source checks remain guardrails only; the product proof must come from actual Agent/model behavior records and user decisions.

## RP-V2: Eval Runner

User-visible result:

- Running evals tells whether Cozmio's behavior improved.

Files:

- `cozmio/src-tauri/src/evaluation.rs`
- `cozmio/cozmio_verify/src/*`
- `verification/last_result.json`

Tasks:

1. Add runner for offline cases.
2. Feed input facts into model or deterministic parser depending on case type.
3. Capture output behavior.
4. Score:
   - pass;
   - fail;
   - needs_review.
5. Write result file:
   - `verification/eval_result.json`.

Acceptance:

- 5 initial eval cases run.
- Result includes per-case pass/fail and failure reason.
- Semantic boundary cases fail if code emits forbidden labels.

Monitoring:

- eval pass rate;
- regression count;
- last prompt/context/policy version tested.

Current status:

- Code-level complete for deterministic runner.
- Shadow behavior eval can now score eval cases against actual `ShadowProposal` lifecycle records.
- This is better than pure static checking but still not final product truth: live model/Agent output and real Claude Code transcript evidence remain required.

## RP-S1: Shadow Mode

User-visible result:

- Cozmio can show what it would have done without executing.

Files:

- `cozmio/src-tauri/src/shadow_mode.rs`
- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/components/Settings.js`

Tasks:

1. Add config `shadow_mode_enabled`.
2. Store `ShadowProposal`:
   - trace id;
   - observed facts;
   - proposed action;
   - model rationale;
   - source refs;
   - created_at.
3. UI list:
   - accept;
   - reject;
   - convert to session;
   - create eval case.

Acceptance:

- In shadow mode, no dispatch occurs.
- Proposal appears in UI.
- Rejection can create eval case.

Monitoring:

- proposals created;
- accepted;
- rejected;
- converted;
- eval cases created.

Current status:

- Code-level complete.
- `shadow_mode.rs` stores factual `ShadowProposal` records and supports accept, reject, convert-to-session, and rejected-proposal eval case creation.
- Settings exposes `shadow_mode_enabled`; self-iteration dispatch records a shadow proposal instead of relay-dispatching when enabled.
- Runtime behavior eval can read ShadowProposal records and report pass/partial/fail from factual lifecycle evidence.
- Live desktop proof remains pending.

## RP-D1: Human Decision Queue

User-visible result:

- User sees exactly what decisions block Cozmio.

Files:

- `cozmio/src-tauri/src/decision_queue.rs`
- `cozmio/src-tauri/src/components/Sessions.js`
- `cozmio/src-tauri/src/components/StatusPanel.js`

Decision shape:

```rust
pub struct DecisionItem {
    pub id: String,
    pub trace_id: String,
    pub title: String,
    pub reason: String,
    pub recommended_action: String,
    pub alternatives: Vec<String>,
    pub blocked_session_ids: Vec<String>,
    pub risk_level: String,
    pub created_at: i64,
    pub status: String,
}
```

Tasks:

1. Create queue store.
2. Add decisions for:
   - dispatch confirmation;
   - ambiguous session link;
   - memory activation;
   - budget exhaustion;
   - failed verification.
3. UI shows queue count and cards.

Acceptance:

- Pending dispatch appears as decision.
- Resolving decision updates blocked session.
- Decision has reason and recommendation.

Monitoring:

- pending decision count;
- average decision age;
- blocked sessions count.

Current status:

- Thin code-level projection complete through `DecisionItem` from shadow proposals.
- Full blocking-session queue, aging, and richer UI filters remain future work.

## RP-A1: Autonomy Budget

User-visible result:

- Every task session shows its autonomy mode and budget.

Files:

- `cozmio/src-tauri/src/config.rs`
- `cozmio/src-tauri/src/autonomy.rs`
- `cozmio/src-tauri/src/relay_bridge.rs`
- `cozmio/src-tauri/src/components/Settings.js`
- `cozmio/src-tauri/src/components/Sessions.js`

Modes:

- `observe_only`
- `confirm_dispatch`
- `auto_dispatch_low_risk`

Budget fields:

- `max_minutes`
- `max_tool_calls`
- `allowed_file_roots`
- `mutation_level`
- `max_retries`
- `max_child_sessions`
- `requires_verification`

Acceptance:

- Default mode is `confirm_dispatch`.
- Low-risk auto dispatch cannot edit code.
- Budget exhaustion creates decision item.

Monitoring:

- sessions stopped by budget;
- sessions exceeding time;
- denied actions by policy.

Current status:

- Not implemented.

## RP-R1: Recovery Loop

User-visible result:

- Failed sessions show a specific recovery path.

Files:

- `cozmio/src-tauri/src/recovery.rs`
- `cozmio/src-tauri/src/executor_session_registry.rs`
- `cozmio/src-tauri/src/components/Sessions.js`

Failure taxonomy:

- `context_insufficient`
- `user_goal_unclear`
- `permission_blocked`
- `executor_unavailable`
- `executor_failed`
- `tests_failed`
- `verification_missing`
- `memory_conflict`
- `model_overreach`
- `project_state_changed`

Recovery actions:

- ask user;
- gather context;
- retry same executor;
- switch executor;
- run verification;
- create eval case;
- mark memory suspect;
- stop and hand off.

Acceptance:

- Failed relay dispatch shows `executor_unavailable` or `executor_failed`.
- Verification missing creates decision to run verification.
- Model overreach creates eval case option.

Monitoring:

- failure type counts;
- recovery action success rate;
- repeated failure loops.

Current status:

- Not implemented.

## Cross-Cutting Verification

Commands:

- `cargo check -p cozmio`
- `cargo test -p cozmio trace`
- `cargo test -p cozmio memory`
- `cargo test -p cozmio evaluation`
- `cargo test -p cozmio --test semantic_boundary`

Files updated after implementation:

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

## Done Means

Infrastructure is complete enough when:

- every visible session has trace evidence;
- every memory note has provenance;
- every executor uses a common adapter event model;
- at least 5 eval cases run;
- shadow proposals can be accepted/rejected;
- decisions are visible instead of hidden in chats;
- autonomy has budget limits;
- failures produce recovery paths.

## Remaining Work Summary

The infrastructure plan is still broader than the current implementation, but the product-critical execution observability stack now exists. Work should proceed in this order:

1. Session Center live visual verification with real Claude Code hook/transcript data.
2. Richer provider detail and future adapters.
3. Memory provenance.
4. Live eval fixture import/result proof.
5. Live Shadow Mode and decision queue proof.
6. Autonomy and recovery.
