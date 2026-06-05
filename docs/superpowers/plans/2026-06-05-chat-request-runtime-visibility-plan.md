# Chat Request Runtime Visibility Implementation Plan

Status: ready_for_dispatch

Spec input:

- `docs/superpowers/specs/2026-06-05-chat-request-runtime-visibility-design.md`

This plan converts the approved runtime visibility design into implementation work.

The goal is not an animation.

The goal is:

> For every Recall chat turn, the user can inspect mechanical request facts and tell whether the turn is waiting for the model slot, waiting for provider output, running tools, streaming content, empty, truncated, cancelled, complete, or failed.

## 0. Locked Decisions

1. Add a runtime visibility layer to the existing `recall_progress:<session_id>` stream. Do not create a new Tauri channel.
2. Keep RawChunk as the assistant transcript source. Runtime events update only the status pill and timeline.
3. Runtime events are mechanical facts only. Forbidden semantic labels stay forbidden.
4. Do not add `stuck`, `task_stage`, `user_intent`, `urgency`, `importance`, or `is_focused`.
5. Do not send full thinking/content deltas in runtime events. RawChunk already carries verbatim bytes.
6. Runtime `thinking_delta` and `content_delta` events carry counts and char totals only.
7. `provider_ended` is not a final answer. It is a runtime event and optional debug detail.
8. ChatResponseStatus four-state handling remains explicit.
9. Model slot visibility is added by extending provider streaming callbacks with queue/acquire/release hooks. Do not move coordinator ownership out of provider in this plan.
10. Tool elapsed time comes from existing `ToolResponse.duration_ms`.
11. Tool result byte count is computed from serialized `result_val`, matching the existing model run trace path.
12. UI copy is static chrome. The optional weird-copy skin is a frontend registry only, not trace, prompt, or model context.
13. This plan does not change system prompt, tool schemas, memory files, world projection, or Recall evidence rules.
14. No AGENTS.md update is required unless implementation crosses into semantic boundary rules or changes the four-layer contract.

## 1. Current Repository Truth

Read and verified before writing this plan:

- `docs/superpowers/specs/2026-06-05-chat-request-runtime-visibility-design.md`
- `claude-progress.txt`
- `feature_list.json`
- `verification/last_result.json`
- `cozmio/src-tauri/src/recall_agent/commands.rs`
- `cozmio/src-tauri/src/recall_agent/session.rs`
- `cozmio/src-tauri/src/recall_agent/reactor.rs`
- `cozmio/src-tauri/src/recall_agent/provider.rs`
- `cozmio/src-tauri/src/recall_agent/tool_client.rs`
- `cozmio/src-tauri/src/model_call_coordinator.rs`
- `cozmio/src-tauri/src/components/Chat.js`
- `cozmio/src-tauri/src/styles.css`
- `verification/scan_no_synthesized_language.ps1`
- `git log --oneline -5`

Current facts:

- `commands.rs:60` exposes `recall_send_message(app, session_id, text)` and calls `sess.send(&text)` with no request id or turn id.
- `commands.rs:97` returns `RecallChatReply { chunks, abstained, no_evidence_warning, steps_used }`; no runtime event summary is returned.
- `session.rs:85` defines `RecallSession`; it has session id, provider, tool client, trace writer, app handle, model run trace, and cancellation flag.
- `session.rs:115` defines `AppHandleSink` for best-effort progress events on `recall_progress:<session_id>`.
- `reactor.rs:42` defines `RecallProgressEvent { kind, step, ts_ms, data }`; it has no request_id or turn_id fields.
- `reactor.rs:67` defines `ProgressSink::emit` and `emit_chunks`; RawChunk batching already travels through `kind="raw_chunks"`.
- `reactor.rs:132` implements `RecallStreamSink`; it already receives thinking/content chunks, raw provider lines, tool-call started, provider ended, and retry callbacks.
- `reactor.rs:541` explicitly matches ChatResponseStatus.
- `reactor.rs:625` executes tool calls and emits legacy `tool_call` / `tool_result` progress events plus RawChunk tool chunks.
- `provider.rs:120` defines the four ChatResponseStatus variants.
- `provider.rs:278` defines `ChatChunkSink` callbacks; it lacks model slot and provider request lifecycle callbacks.
- `provider.rs:522` `chat_with_chunks` acquires the model coordinator internally before creating the HTTP request.
- `model_call_coordinator.rs:116` `acquire` returns a permit but no ticket id or wait duration.
- `tool_client.rs:26` `ToolResponse` already contains `duration_ms`, `retry_count`, `error`, and JSON body.
- `Chat.js:337` handles only `raw_chunks`; all legacy progress events are dropped.
- `Chat.js:618` creates an assistant turn with only `.chat-progress-stream`.
- `Chat.js:629` finalizes the assistant turn by marking success or failure.
- `styles.css:2419` styles the raw-passthrough stream.
- Worktree is dirty. Do not treat dirty state as completion evidence.

## 2. Success Picture

### Main path

User opens the Chat panel, sends a Recall question, and sees a compact status pill below the assistant turn. The pill updates through model slot, provider, tool, streaming, and terminal states. Clicking it opens a runtime timeline.

### Tool path

When the model calls `read`, `grep`, `glob`, `write`, or `agent`, the timeline shows `tool_call_started` and `tool_call_returned` with tool name, step, elapsed_ms, ok, retry_count, and response_bytes.

### Empty / silent path

When the provider returns no content and no tool calls, the timeline shows `chat_response_status=EmptyCompletion` and `empty_completion`. The transcript still shows the existing RawChunk error evidence.

### Length path

When the provider hits length limit, the timeline shows `chat_response_status=LengthLimitReached` and `length_limit_reached`.

### Error path

When provider, tool, Tauri, or cancellation error occurs, the timeline shows `error` with mechanical layer and raw/error summary fields. The assistant transcript still uses existing error RawChunk handling.

### Not in scope

- No new agent.
- No new semantic state bus.
- No automatic stuck judgment.
- No automatic retry policy change.
- No prompt/tool schema/world projection change.
- No model-visible context change.

## 3. Acceptance Evidence

### Main path -> evidence

- Command: `cargo check -p cozmio --lib`
- Command: `cargo check -p cozmio --bin cozmio`
- Command: `node --check cozmio/src-tauri/src/components/Chat.js`
- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_no_synthesized_language.ps1`
- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1`
- Command: `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_chat_request_runtime_visibility.ps1`
- Expected: all commands exit 0.
- File evidence: `cozmio/src-tauri/src/components/Chat.js` contains runtime event handling for `kind="runtime_events"`.
- File evidence: `cozmio/src-tauri/src/components/Chat.js` creates `.chat-runtime-pill` and `.chat-runtime-timeline`.
- Runtime evidence: after app restart and one Recall message, `cozmio.log` contains at least one `[recall_runtime]` line with request_id and session_id.

### Tool path -> evidence

- Unit test: a reactor test with fake tool call records runtime events `tool_call_started` and `tool_call_returned`.
- Expected event fields: `tool_name`, `step`, `elapsed_ms`, `ok`, `retry_count`, `response_bytes`.
- Static script evidence: `verify_chat_request_runtime_visibility.ps1` fails if `tool_call_returned` lacks `response_bytes`.

### Empty / silent path -> evidence

- Unit test: existing EmptyCompletion reactor fixture is extended to assert runtime event `empty_completion`.
- Expected transcript: existing RawChunk error path remains present.
- Static script evidence: `verify_chat_request_runtime_visibility.ps1` confirms EmptyCompletion is mapped by name, not through generic error only.

### Length path -> evidence

- Unit test: provider status fixture for `finish_reason="length"` asserts runtime event `length_limit_reached`.
- Static script evidence: `verify_chat_request_runtime_visibility.ps1` confirms `LengthLimitReached` appears in runtime mapping.

### Error path -> evidence

- Unit test: provider error fixture asserts runtime event `error` with `layer="model"`.
- Unit test: stop-generation path emits `cancel_requested` from command/UI boundary and `cancel_observed` from reactor boundary.
- Runtime evidence: cancelling a running turn changes the pill terminal state to cancelled.

### M1 / M2 / M3 evidence

- M1: after implementation commit, run `git -C D:\C_Projects\Agent\cozmio log master --since=2026-06-05 -- docs/superpowers/plans/2026-06-05-chat-request-runtime-visibility-plan.md cozmio/src-tauri/src/recall_agent cozmio/src-tauri/src/components/Chat.js cozmio/src-tauri/src/styles.css verification/stage1/verify_chat_request_runtime_visibility.ps1`.
- M2: `Select-String -Path cozmio/src-tauri/src/main.rs -Pattern "recall_send_message"` must show the Tauri command is still registered. `Select-String -Path cozmio/src-tauri/src/recall_agent/session.rs -Pattern "recall_progress:"` must show the existing runtime channel remains wired.
- M3: run cozmio.exe, send one Recall message, then inspect UI timeline and `cozmio.log` for fresh request_id/session_id events within 10 minutes.

### Model-visible literal replay gate

- This plan does not add model-visible prompt text, tool descriptions, tool parameter names, or world/memory paths.
- Verification: `git diff -- cozmio/src-tauri/src/recall_agent/prompts/system.md cozmio/src-tauri/src/agent_query_api/tools` is empty for this implementation, except files intentionally touched by unrelated concurrent work.
- Verification: `verify_chat_request_runtime_visibility.ps1` fails if weird-copy strings appear in Rust files or `system.md`.

## 4. RP-1: Runtime Event Contract And Progress Bridge

**Current Truth**

- `reactor.rs:42` has `RecallProgressEvent { kind, step, ts_ms, data }`.
- `reactor.rs:67` `ProgressSink::emit_chunks` wraps RawChunk into `kind="raw_chunks"`.
- `Chat.js:337` accepts `raw_chunks` and drops every other progress event.
- There is no request_id or turn_id in progress events.

**Implementation Shape**

Add a new runtime event payload type in `reactor.rs`. If `reactor.rs` would exceed 400 lines after the edit, create `recall_agent/runtime_event.rs` in the same RP and re-export it from `recall_agent/mod.rs`.

```rust
#[derive(Debug, Clone, Serialize)]
pub struct RecallRuntimeEvent {
    pub request_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub ts_ms: i64,
    pub kind: RecallRuntimeEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    pub data: serde_json::Value,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecallRuntimeEventKind {
    TurnCreated,
    Queued,
    ModelSlotWaitStarted,
    ModelSlotAcquired,
    ModelSlotReleased,
    ProviderRequestStarted,
    ProviderRawLine,
    ThinkingDelta,
    ContentDelta,
    ProviderEnded,
    ChatResponseStatus,
    ToolCallStarted,
    ToolCallReturned,
    ToolResultInjected,
    FinalAnswerStarted,
    Complete,
    EmptyCompletion,
    LengthLimitReached,
    Error,
    CancelRequested,
    CancelObserved,
}
```

Extend `ProgressSink` with:

```rust
fn emit_runtime_events(&self, events: &[RecallRuntimeEvent]) {
    self.emit(&RecallProgressEvent {
        kind: "runtime_events",
        step: None,
        ts_ms: TraceWriter::now_ms(),
        data: serde_json::json!({ "events": events }),
    });
}
```

Thread `request_id` and `turn_id` through `RecallSession::send` into `run_react`.

Change Tauri command:

```rust
pub async fn recall_send_message(
    app: tauri::AppHandle,
    session_id: String,
    text: String,
    request_id: Option<String>,
    turn_id: Option<String>,
) -> Result<RecallChatReply, String>
```

Use frontend-provided ids when present; generate ULID strings in Rust when absent.

**Key Path Tracing**

```text
Chat.js sendMessage
  -> request_id + turn_id
  -> invoke recall_send_message
  -> RecallSession::send_with_runtime_ids
  -> run_react
  -> ProgressSink.emit_runtime_events
  -> recall_progress:<session_id>
  -> Chat.js handleProgress
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Tauri invoke shape breaks old callers | Keep Option fields and add command test for missing ids |
| Runtime event payload enters assistant transcript | Chat.js test/static scan: `runtime_events` path never calls `renderChunk` |
| Forbidden fields enter schema | Gate-0 and new verification script scan event struct and JS registry |
| File exceeds 400 lines | Architecture guard or manual line count before completion |

**Acceptance Evidence**

- [ ] `cargo check -p cozmio --lib` exits 0
- [ ] `cargo check -p cozmio --bin cozmio` exits 0
- [ ] Runtime event unit test asserts request_id/session_id/turn_id round trip
- [ ] `verify_chat_request_runtime_visibility.ps1` exits 0

## 5. RP-2: Model Slot And Provider Lifecycle Events

**Current Truth**

- `provider.rs:522` `chat_with_chunks` acquires the model slot internally.
- `provider.rs:541` calls `model_call_coordinator().acquire(...)` inside `spawn_blocking`.
- `model_call_coordinator.rs:116` returns only `ModelCallPermit`.
- `ChatChunkSink` lacks callbacks for model slot wait/acquired/released and provider request started.

**Implementation Shape**

Extend `ChatChunkSink` with default no-op callbacks:

```rust
fn on_model_slot_wait_started(&mut self, _source: &str) {}
fn on_model_slot_acquired(&mut self, _source: &str, _wait_ms: u64) {}
fn on_model_slot_released(&mut self, _source: &str) {}
fn on_provider_request_started(&mut self, _provider: &str, _model: &str) {}
```

In `provider.rs::chat_with_chunks`:

1. Call `sink.on_model_slot_wait_started(request_source)` immediately before `spawn_blocking`.
2. Record `Instant::now()` around acquire.
3. Call `sink.on_model_slot_acquired(request_source, wait_ms)` after permit returns.
4. Call `sink.on_provider_request_started(self.provider_type(), &self.model)` before HTTP send.
5. Wrap permit in a small guard or emit `on_model_slot_released` before function returns on normal and error paths.

Do not expose queue position in RP-2. The coordinator currently does not return it.

**Key Path Tracing**

```text
run_react
  -> provider.chat_with_chunks
  -> sink.on_model_slot_wait_started
  -> coordinator.acquire
  -> sink.on_model_slot_acquired(wait_ms)
  -> HTTP /api/chat request
  -> sink.on_provider_request_started
  -> stream callbacks
  -> sink.on_model_slot_released
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Release event missing on provider error | Provider-error unit test asserts release event |
| Blocking acquire freezes async runtime | Existing spawn_blocking stays in provider; cargo check plus targeted provider test |
| Cloud/noop provider lacks events | Default callbacks are no-op; fake provider tests compile |
| Wait_ms overflows | Use `as_millis().min(u64::MAX as u128) as u64` helper |

**Acceptance Evidence**

- [ ] Provider unit test records wait/acquired/request/released ordering
- [ ] Provider error fixture records release event
- [ ] `cargo check -p cozmio --lib` exits 0

## 6. RP-3: ChatResponseStatus And Tool Runtime Events

**Current Truth**

- `provider.rs:120` has four ChatResponseStatus variants.
- `reactor.rs:541` matches those variants explicitly.
- `reactor.rs:625` executes model tool calls.
- `reactor.rs:700` appends `TraceEvent::ToolResult` with `duration_ms` and `retry_count`.
- `reactor.rs:727` already computes `result_bytes` for model run trace.
- `reactor.rs:747` injects assistant tool call and tool result messages back into model history.

**Implementation Shape**

Add helper functions in `reactor.rs` or `runtime_event.rs`:

```rust
fn emit_status(progress: &dyn ProgressSink, ctx: &RuntimeCtx, step: u32, status: &ChatResponseStatus);
fn emit_tool_started(progress: &dyn ProgressSink, ctx: &RuntimeCtx, step: u32, name: &str);
fn emit_tool_returned(progress: &dyn ProgressSink, ctx: &RuntimeCtx, step: u32, name: &str, resp: &ToolResponse, response_bytes: u64);
```

On every ChatResponseStatus match branch:

- `Complete`: emit `chat_response_status` and later `final_answer_started` + `complete`.
- `ToolCallsRequested`: emit `chat_response_status`; tool loop emits tool events.
- `LengthLimitReached`: emit `chat_response_status` + `length_limit_reached`.
- `EmptyCompletion`: emit `chat_response_status` + `empty_completion` before returning.

Tool event data:

```json
{
  "tool_name": "read",
  "ok": true,
  "elapsed_ms": 121,
  "retry_count": 0,
  "response_bytes": 8392
}
```

Emit `tool_result_injected` after adding the `role="tool"` message to `messages`.

**Key Path Tracing**

```text
provider ChatResponse
  -> compute ChatResponseStatus
  -> reactor explicit match
  -> runtime chat_response_status event
  -> if tools: tool_call_started -> tool_client.call -> tool_call_returned -> tool_result_injected
  -> if final: final_answer_started -> complete
  -> if empty: empty_completion
  -> if length: length_limit_reached
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| ToolCallsRequested status not visible before tool loop | Reactor fixture asserts event order |
| provider_ended treated as terminal | Static script rejects code path that maps `provider_ended` to complete |
| Tool result bytes mismatch trace | Unit test compares runtime response_bytes to serialized result length |
| EmptyCompletion falls through to complete | Existing explicit match plus new test for empty path |

**Acceptance Evidence**

- [ ] Reactor status mapping tests pass
- [ ] Tool-call reactor test includes started/returned/injected runtime events
- [ ] `verify_chat_request_runtime_visibility.ps1` exits 0

## 7. RP-4: Chat.js Runtime Pill And Timeline

**Current Truth**

- `Chat.js:69` panel state tracks `sessionId`, `activeTurn`, `activeRunId`, and stopped run ids.
- `Chat.js:102` creates assistant turn before sending the message.
- `Chat.js:107` creates a frontend run id for stop control.
- `Chat.js:148` invokes `recall_send_message` with `sessionId` and `text` only.
- `Chat.js:337` drops non-`raw_chunks` progress events.
- `Chat.js:618` assistant turn markup contains only label and `.chat-progress-stream`.
- `styles.css:2419` styles raw transcript content.

**Implementation Shape**

In `sendMessage`:

```js
const requestId = crypto.randomUUID();
const turnId = crypto.randomUUID();
turn.dataset.requestId = requestId;
turn.dataset.turnId = turnId;
```

Invoke:

```js
const reply = await invoke('recall_send_message', {
  sessionId,
  text: question,
  requestId,
  turnId
});
```

Change assistant turn markup:

```html
<div class="chat-msg-label">Cozmio</div>
<div class="chat-runtime-shell">
  <button class="chat-runtime-pill" type="button"></button>
  <details class="chat-runtime-timeline">
    <summary>runtime</summary>
    <ol class="chat-runtime-events"></ol>
  </details>
</div>
<div class="chat-progress-stream"></div>
```

Add:

```js
function renderRuntimeEvents(turn, events) {}
function updateRuntimePill(turn) {}
function appendRuntimeTimelineRow(turn, event) {}
function runtimeLabel(kind) {}
```

Rules:

- `runtime_events` never calls `renderChunk`.
- Runtime timeline stores at most 200 rows per turn; drop oldest visible row after 200.
- Quiet mode shows pill and collapsed timeline.
- Debug mode auto-opens timeline and shows raw JSON rows.
- Weird-copy mode reads `localStorage.getItem('cozmio_chat_runtime_copy_mode') === 'weird'`.
- Weird-copy strings live in `Chat.js` or a new `chat_runtime_registry.js`; they do not appear in Rust files.

Stable UI constraints:

- `.chat-runtime-pill` has fixed max width and `text-overflow: ellipsis`.
- Timeline uses `max-height` and scroll.
- No nested card styling.
- Do not place timeline inside `.chat-progress-stream`.

**Key Path Tracing**

```text
recall_progress runtime_events
  -> handleProgress
  -> renderRuntimeEvents
  -> turn.__runtime.events append
  -> updateRuntimePill
  -> appendRuntimeTimelineRow
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Runtime text appears as assistant answer | Static scan ensures runtime DOM target is `.chat-runtime-*`, not `.chat-progress-stream` |
| Long labels break mobile layout | CSS max-width/overflow rules plus Playwright/manual screenshot after implementation |
| Weird-copy leaks into Rust/prompt | Verification script scans Rust and system.md for weird-copy literals |
| Final reply re-render erases runtime timeline | Existing final reply only clears `.chat-progress-stream`; test confirms runtime shell remains |

**Acceptance Evidence**

- [ ] `node --check cozmio/src-tauri/src/components/Chat.js` exits 0
- [ ] `verify_chat_request_runtime_visibility.ps1` exits 0
- [ ] UI runtime shell remains after final reply re-render

## 8. RP-5: Static Verification Script And Eval Manifest

**Current Truth**

- `verification/scan_no_synthesized_language.ps1` exists.
- `verification/stage1/verify_context_bundle_entrypoints_only.ps1` exists as a recent Stage 1 static guard pattern.
- `verification/stage1/eval_manifest.json` already tracks active Stage 1 scripts.
- No `verify_chat_request_runtime_visibility.ps1` exists.

**Implementation Shape**

Create:

```text
verification/stage1/verify_chat_request_runtime_visibility.ps1
```

Checks:

1. Runtime event type exists.
2. Runtime event type includes `request_id`, `session_id`, `turn_id`, `ts_ms`, `kind`.
3. Runtime event kind list includes all locked kinds.
4. Forbidden fields scan covers Rust and JS runtime event code.
5. `ChatResponseStatus::Complete`, `ToolCallsRequested`, `LengthLimitReached`, `EmptyCompletion` all appear in runtime mapping.
6. `provider_ended` is absent from complete/final-answer mapping.
7. Chat.js handles `runtime_events`.
8. Chat.js creates `.chat-runtime-pill` and `.chat-runtime-timeline`.
9. Runtime rendering does not append to `.chat-progress-stream`.
10. Weird-copy literals are absent from Rust files and `system.md`.
11. Existing synthesized language scan passes.

Add manifest entry:

```json
{
  "id": "chat_request_runtime_visibility",
  "layer": "entrance_ui",
  "active": true,
  "script": "verification/stage1/verify_chat_request_runtime_visibility.ps1"
}
```

**Key Path Tracing**

```text
implementation files
  -> verify_chat_request_runtime_visibility.ps1
  -> eval_manifest.json active script
  -> run_unified_agent_memory_eval.ps1 can discover the check
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Script only checks file existence | Script checks exact fields, exact event names, and forbidden literals |
| Manifest drift | Script or manifest check confirms entry exists and active=true |
| Weird copy leaks into prompt | Script scans `prompts/system.md` and Rust files |

**Acceptance Evidence**

- [ ] `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_chat_request_runtime_visibility.ps1` exits 0
- [ ] `verification/stage1/eval_manifest.json` contains active entry

## 9. RP-6: Runtime Evidence And Flywheel Sync

**Current Truth**

- `feature_list.json` has `CHAT-REQUEST-RUNTIME-VISIBILITY-2026-06-05` with `design_approved_plan_pending`.
- `claude-progress.txt` has the design handoff.
- `verification/last_result.json` currently records the latest context-bundle result, not this plan.
- Completion claims in this repo require real verification, not static confidence.

**Implementation Shape**

After RP-1 through RP-5:

1. Update `feature_list.json` status to `pass_static_runtime_pending`.
2. Update `claude-progress.txt` with implementation summary and runtime validation steps.
3. Update `verification/last_result.json` with all commands run, pass/fail statuses, touched files, M1/M2/M3.
4. Add runtime validation note:

```text
Restart cozmio.exe.
Open Chat.
Ask: 你记得我刚才和 codex 聊过什么吗？
Expand runtime timeline.
Check request_id/session_id, model_slot/provider events, tool events if used, and terminal status.
```

5. If implementation touches `recall_agent`, `tool_client`, provider, model routing, or system prompt, run the Recall bench workflow required by the recall-agent-bench skill:

```text
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Fast
```

Run full bench when local model endpoint is available:

```text
cargo run --release --bin cozmio-eval -- bench
```

**Key Path Tracing**

```text
implementation complete
  -> static checks
  -> feature_list / claude-progress / last_result
  -> app restart
  -> UI timeline + log evidence
  -> M3 runtime pending or pass
```

**Risk -> Detection**

| Risk | Detection |
|---|---|
| Static pass mistaken for product completion | last_result M3 remains pending until app restart evidence exists |
| Dirty worktree treated as M1 | M1 requires git log master after commit |
| Bench skipped after backend changes | last_result records bench command or explicit endpoint blocker |

**Acceptance Evidence**

- [ ] `feature_list.json` status updated
- [ ] `claude-progress.txt` handoff updated
- [ ] `verification/last_result.json` records command outputs and M1/M2/M3
- [ ] Runtime validation instructions present

## 10. Full Verification Command Set

Run from repository root unless command says otherwise:

```powershell
cd cozmio
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
cd ..
node --check cozmio/src-tauri/src/components/Chat.js
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_no_synthesized_language.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_chat_request_runtime_visibility.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/run_unified_agent_memory_eval.ps1 -Fast
```

Runtime check after rebuild:

```powershell
cd cozmio
cargo build -p cozmio --bin cozmio --release
```

Then launch cozmio.exe, ask one Recall question, expand the timeline, and inspect `cozmio.log` for fresh `[recall_runtime]` request_id/session_id lines.

## 11.口子词扫描

The plan text must not contain these open-ended words outside this section:

```text
通常情况下
按理来说
应该
大概
看起来
如有必要
视情况
if needed
```

Scan command:

```powershell
$p = 'docs/superpowers/plans/2026-06-05-chat-request-runtime-visibility-plan.md'
Select-String -Path $p -Pattern '通常情况下|按理来说|应该|大概|看起来|如有必要|视情况|if needed'
```

Expected: matches only in section 11.

## 12. A-F Self Review

**A. Spec input complete**

- [x] Spec read: `docs/superpowers/specs/2026-06-05-chat-request-runtime-visibility-design.md`
- [x] Main, tool, empty, length, error, and non-scope paths translated into Acceptance Evidence.
- [x] The plan keeps the spec framing: runtime visibility, not semantic state classification.

**B. Current Truth real**

- [x] Current Truth references concrete files and line numbers read from the repository.
- [x] Current Truth records dirty worktree as non-completion evidence.

**C. Data flow closed**

- [x] Every RP has Key Path Tracing from input to output.
- [x] Runtime stream path is closed from Chat.js request ids to Tauri progress events and UI timeline.

**D. Risks mapped to detection**

- [x] Each RP has Risk -> Detection.
- [x] Cozmio M1/M2/M3 evidence is defined.
- [x] Six connection anti-patterns are covered by M1/M2/M3, manifest checks, static scans, and runtime evidence.

**E. Open-ended terms cleared**

- [x] Section 11 provides the scan command.
- [x] Expected result is matches only inside section 11.

**F. Verification mechanical**

- [x] Acceptance Evidence uses commands, file checks, log checks, unit/static checks, and runtime timestamp evidence.
- [x] No acceptance item relies on subjective confidence.

## 13. Dispatch Note

This plan is high-coupling because provider callbacks, reactor events, command arguments, and Chat.js rendering all share a single request id lifecycle. Execute in order RP-1 through RP-6. Do not split RP-1 through RP-4 across isolated agents unless one agent owns the shared event contract and writes the exact schema before UI/backend work begins.
