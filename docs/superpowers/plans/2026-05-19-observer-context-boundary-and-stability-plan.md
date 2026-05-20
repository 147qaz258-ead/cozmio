# Observer Context Boundary And Stability Plan

Date: 2026-05-19
Type: Tier 2 locked implementation plan
Purpose: Repair the desktop observer loop so code does not decide semantics, information sources are correctly layered, and the runtime is stable enough to support task-change cards later.

## 0. One-Line Goal

Make Cozmio's desktop loop obey this boundary:

> Code records facts. Agent proposes interpretation. User confirms task state.

This plan does **not** implement a full task evolution system. It creates the required clean substrate: source-layer separation, non-semantic fact packets, observer prompt hygiene, and model-call stability.

## 1. Current Truth

### 1.1 Flywheel State

- `claude-progress.txt` current focus: `BOX-STANDALONE-AUTONOMY` completed; current unresolved desktop issues include model routing, neutral observer fixture, `stay_duration_seconds=231098`, and tool-call JSON round-trip.
- `feature_list.json` current task id: `PROMPT-CONSOLIDATION-MODEL-ROUTING`.
- `verification/last_result.json`: latest result is research-only (`Agent memory practices research`, PASS), not a runtime fix.
- Dirty worktree exists before this plan. Implementation must not revert unrelated changes.

### 1.2 Relevant Code Truth

#### Observer context assembly

File: `cozmio/src-tauri/src/prompt_context.rs`

- `build_popup_context_debug()` opens memory DB and creates FastEmbed provider at lines 121-135.
- `build_popup_context_debug_with_recent_and_store()` builds channels at lines 185-264:
  - `【当前屏幕】`
  - `【长期记忆】`
  - `【记忆召回】`
  - `【系统日志】`
- `format_action_log_tail()` appends recent action log records to observer context at lines 308-336.
- `build_recall_admission()` accepts recent records, hot context, memory store, embedding provider at lines 363-397.
- `admitted_memories()` first recalls `agent_memories`, then additionally pulls multi-source candidates at lines 404-457.
- `collect_recall_candidates()` pulls:
  - `agent_memories` at lines 574-599
  - `experience_sources` at lines 601-620
  - `recovery_records` at lines 622-648
- `candidate_to_memory_admission()` converts non-memory candidates into `MemoryAdmission` at lines 462-478.

Observed bad behavior:

- Raw foreground observations can appear under `【记忆召回】` as `[] Foreground observation`.
- Recovery/system errors can be admitted as memory-like context.
- Observer prompt receives action-log errors and model-call failures through `【系统日志】`.

#### Observer prompt

File: `cozmio/src-tauri/src/model_client.rs`

- `build_prompt_with_context()` at lines 408-476 defines the desktop observer prompt.
- Current wording says the observer may speak when it sees "卡住了、走错方向了、下一步更顺".
- Tool available: `request_user_attention(message)`.
- Current prompt already says "Cozmio only provides facts", but runtime context violates that by mixing raw sources and memory layers.

#### Runtime loop

File: `cozmio/src-tauri/src/main_loop.rs`

- Main loop computes `process_context` at lines 456-461.
- It builds popup context at lines 463-470.
- It calls model with source `"main_loop"` at lines 481-486.
- On model error, it creates recovery decision and logs error at lines 491-530.
- It records model output and then interprets only explicit `request_user_attention` tool calls at lines 569-607.
- It stores `PendingConfirmationInfo` when a tool call is accepted at lines 756-801.
- `ModelHealth` only logs consecutive errors; it does not change scheduling or protect the main observer loop from repeated model-call contention. See lines 21-58.

#### Window context

File: `cozmio/src-tauri/src/window_monitor.rs`

- `ProcessContext` contains `stay_duration_seconds`, `switches_in_last_minute`, `rapid_switch_intervals_under_5s`, `foreground_changed_within_5s`.
- `compute_context()` calculates `stay_duration_seconds` by scanning the full in-memory buffer of same-title entries at lines 83-95.
- A field value of `231098` seconds was observed in desktop prompt output. That value is mechanically possible under current code but not trustworthy as a continuous observation fact.

### 1.3 Existing Design/Audit Truth

- `docs/debug/2026-05-16-design-implementation-gaps-audit.md` marks recall pipeline as `PARTIAL`: errors are logged, but recall remains fixed-cap and lacks quality/adaptive admission.
- The same audit marks model degradation as `UNFIXED`.
- The same audit records `stay_duration_seconds` as mechanically approximate and not redesigned.
- `docs/superpowers/research/2026-05-18-agent-memory-practices-and-cozmio-direction.md` recommends a personal context layer with current-task brief, proposal queue, provenance, and no code-side semantic labels.

## 2. Agent Boundary Contract

### Model Owns

- Interpreting factual packets in natural language.
- Proposing what a fact cluster might mean.
- Suggesting next steps with cited evidence.
- Choosing whether a user-facing proposal deserves attention, but only inside the prompt/tool contract.

### Code Owns

- Capturing mechanical facts: timestamps, source component, window title, process name, raw error text, raw model output, file paths, counts, durations, trace ids, session ids, request source, model name, HTTP status.
- Grouping facts by purely mechanical criteria: same source, same error string, same trace id, same time window.
- Enforcing source-layer admission: what can enter observer context, what stays in diagnostics, what waits for consolidation.
- Enforcing runtime safety: model-call queue behavior, timeouts, repeated-failure cooldown, UI state truth.

### User Owns

- Confirming whether an agent proposal becomes task state.
- Accepting/rejecting/deferring a proposed next step.
- Correcting stable memory and current task brief.

### Executor Owns

- Performing confirmed work.
- Returning concrete result facts: commands run, files changed, tests run, stdout/stderr, failure reason, artifact paths.

### UI Owns

- Showing factual source channels clearly.
- Showing agent proposals as proposals, not truth.
- Showing system health as system health, not observer interpretation.
- Never displaying `running` or `completed` without a real execution source.

## 3. Non-Semantic Naming Rules

Implementation must not introduce code-owned semantic labels.

### Forbidden In Code-Facing Types/Fields

- `user_intent`
- `task_stage`
- `stuck`
- `blocked`
- `important`
- `is_important`
- `should_interrupt`
- `task_meaning`
- `workflow_stage`
- `just_arrived`
- `is_oscillating`
- `last_switch_direction`

### Allowed In Code-Facing Types/Fields

- `source`
- `source_ref`
- `source_table`
- `event_kind`
- `timestamp`
- `age_seconds`
- `window_title`
- `process_name`
- `trace_id`
- `session_id`
- `raw_text`
- `error_text`
- `count`
- `duration_ms`
- `first_seen_at`
- `last_seen_at`
- `same_error_count`
- `request_source`
- `model_name`
- `http_status`
- `transport_error`
- `user_feedback`
- `accepted_at`
- `rejected_at`

### Naming Decision

Do **not** introduce `TaskBlocked`, `ImportantChange`, `UserStuck`, or `TaskStage`.

If a new artifact is needed, name it with factual language:

- `RuntimeSignal`
- `SignalCluster`
- `SignalProposal`
- `SystemHealthFact`

`SignalProposal` is allowed only for agent/user-facing proposal text. Code may store the proposal body and source refs, but code must not validate or derive semantic truth from it.

## 4. Key Path Tracing

### Current Bad Path

```text
window/log/model/error facts
  -> ActionLogger / experience_sources / recovery_records
  -> prompt_context::collect_recall_candidates()
  -> candidate_to_memory_admission()
  -> 【记忆召回】
  -> observer prompt
  -> request_user_attention
```

### Target Path

```text
window/log/model/error facts
  -> factual ledger / system health channel
  -> mechanical signal cluster (optional, factual only)
  -> observer sees only current screen + stable guide + agent memories
  -> agent proposal with evidence
  -> user confirms/rejects
  -> task state / memory writeback only after confirmation or consolidation
```

## 5. Implementation RPs

### RP-0: Freeze Regression Fixtures For The Bad Prompt

#### User-Visible Result

No UI change. Developers get a regression fixture proving the current bad prompt shape is removed after later RPs.

#### Current Truth

The user provided a prompt containing:

- `stay_duration_seconds=231098`
- `【长期记忆】` with transient language such as "当前可能" and "刚从"
- `【记忆召回】` containing raw foreground observations
- `【系统日志】` containing model-call contention errors

#### Implementation Shape

Create fixtures under:

```text
verification/observer_context_boundary/
  bad_prompt_2026-05-19.txt
  expected_absent_after_fix.txt
```

`bad_prompt_2026-05-19.txt` contains the user-provided prompt excerpt.

`expected_absent_after_fix.txt` contains exact substrings that must not appear in observer prompt after RP-1/RP-2:

```text
[] Foreground observation
action_log_tail:
模型调用繁忙：当前 memory_consolidation
stay_duration_seconds=231098
当前可能在调试
刚从Claude Code切换
```

Add one Rust test in `prompt_context.rs` only if it can be expressed using existing test helpers. Otherwise add a PowerShell verification command in the plan evidence section and defer automated test to RP-1.

#### Verification

- File existence check:
  - `Test-Path verification/observer_context_boundary/bad_prompt_2026-05-19.txt`
  - `Test-Path verification/observer_context_boundary/expected_absent_after_fix.txt`

#### Not Doing

- No runtime behavior change.
- No model prompt rewrite.

### RP-1: Stop Raw Source Tables From Becoming Observer Memories

#### User-Visible Result

The prompt debug panel no longer shows raw `Foreground observation` or raw recovery records under `【记忆召回】`.

#### Files

- `cozmio/src-tauri/src/prompt_context.rs`

#### Implementation Shape

Modify `admitted_memories()`:

Current behavior:

```rust
let additional = collect_recall_candidates(...);
for candidate in additional {
    if candidate.source_table == "agent_memories" { continue; }
    memories.push(candidate_to_memory_admission(candidate));
}
```

Target behavior:

```rust
// Observer recall admission only admits agent_memories.
// experience_sources and recovery_records remain source facts for consolidation/diagnostics,
// not memory-like context for observer.
```

Concrete changes:

1. Delete the `additional` collection block from `admitted_memories()`.
2. Remove `candidate_to_memory_admission()` if no longer used.
3. Keep `collect_recall_candidates()` only if other modules/tests use it. If only tests use it, keep it but do not call it from observer context.
4. `MemoryRecallFacts.result_count` must continue to refer only to `agent_memories` batch results.
5. Add/update tests:
   - A test inserts an `agent_memory` and confirms it appears.
   - A test inserts/replays an `experience_source` that text-matches query and confirms it does **not** appear in `【记忆召回】`.
   - A test creates a `recovery_record` that text-matches query and confirms it does **not** appear in `【记忆召回】`.

#### Verification

Run:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio prompt_context
```

Expected:

- All `prompt_context` tests pass.
- New negative tests fail before the RP-1 change and pass after it.

#### Not Doing

- Do not delete `experience_sources`.
- Do not delete `recovery_records`.
- Do not decide whether any raw fact is "important".
- Do not implement `CognitionCandidate`.

### RP-2: Split Observer Context From System Health Facts

#### User-Visible Result

Model-call failures and consolidation contention are no longer injected into observer prompt. They remain visible as system health / diagnostics.

#### Files

- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`
- Optional if needed: `cozmio/src-tauri/src/ui_state.rs`, `cozmio/src-tauri/src/commands.rs`

#### Implementation Shape

Current behavior:

```rust
if let Some(tail) = format_action_log_tail(recent, remaining_chars) {
    context.push_str("\n\n【系统日志】\n");
    context.push_str(&tail);
    channels.push(("system_log".to_string(), tail));
}
```

Target behavior:

1. Observer prompt no longer appends `【系统日志】`.
2. `PopupContextDebug.channels` may still include diagnostic material only if the UI uses it for debug display and it is not part of `final_context`.
3. If keeping a channel, rename it to `diagnostic_log_not_sent_to_model`.
4. `StatusPanel.js` renders this channel under prompt debug only, labelled "未发送给模型的系统诊断".
5. `format_action_log_tail()` stays available for UI diagnostics if needed, but no call may append it to `final_context`.

#### Verification

Run:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio prompt_context
node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/StatusPanel.js
```

Expected:

- `final_context` does not contain `action_log_tail:`.
- Prompt debug UI still can show diagnostics if implemented.

#### Not Doing

- Do not hide errors from the user.
- Do not ask the observer model to interpret system health.
- Do not create user-facing task cards yet.

### RP-3: Clamp Or Qualify Untrusted Window Duration Facts

#### User-Visible Result

Observer prompt no longer contains absurd precise durations such as `231098 秒`.

#### Files

- `cozmio/src-tauri/src/window_monitor.rs`
- `cozmio/src-tauri/src/prompt_context.rs`
- `cozmio/src-tauri/src/model_client.rs`

#### Implementation Shape

Add a mechanical trust boundary for stay duration.

Option selected: keep `ProcessContext.stay_duration_seconds` as a numeric field, but add a factual trust note in formatting and clamp model-facing value.

Concrete constants:

```rust
const MAX_TRUSTED_STAY_DURATION_SECS: u32 = 30 * 60;
```

Concrete behavior:

- `compute_context()` may keep calculating the raw value.
- `format_process_context()` must use:
  - `0..=1800`: "当前窗口已停留约 N 秒"
  - `>1800`: "当前窗口已连续可见较久（原始计数超过 1800 秒，可能跨越暂停/重启/长时间断档）"
- `model_client.rs` `process_context_facts` must not print raw values above `1800`; it must print:

```text
process_context_facts: stay_duration_seconds=>1800_untrusted, switches_last_minute=0
```

This is still factual/mechanical. It does not infer stuckness.

Add tests:

- `format_process_context` with 99 seconds prints `99 秒`.
- `format_process_context` with 231098 seconds does not contain `231098`.
- `build_prompt_with_context` with 231098 seconds does not contain `stay_duration_seconds=231098`.

#### Verification

Run:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio window_monitor
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio prompt_context
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio model_client
```

#### Not Doing

- Do not infer user is away.
- Do not infer user is stuck.
- Do not reset buffer based on semantic assumptions.

### RP-4: Make Observer Prompt Proposal-Oriented Without Code Semantics

#### User-Visible Result

Observer wording becomes less eager and more proposal-based. It asks for attention only when the model can cite concrete facts.

#### Files

- `cozmio/src-tauri/src/model_client.rs`
- `cozmio/src-tauri/src/popup_tool.rs` if tests need updated examples

#### Implementation Shape

Rewrite only the instruction block in `build_prompt_with_context()`.

Must preserve:

- Raw model output is preserved.
- Tool call format remains:

```text
<cozmio_tool_call>{"tool":"request_user_attention","message":"..."}</cozmio_tool_call>
```

New prompt requirements:

1. State clearly:

```text
代码只提供事实材料。你可以提出解释，但解释必须作为“可能”而不是事实。
```

2. Replace colleague wording that says "卡住了/走错方向了" with:

```text
你只能根据可见事实提出一个可确认的下一步。看不出就不要猜。
```

3. Tool call condition:

```text
只有在以下条件同时满足时才调用 request_user_attention：
1. 有具体事实证据；
2. 这件事可能需要用户确认或处理；
3. 你能用一句话给出下一步选择。
不满足就只写普通观察，不打断。
```

4. Add evidence requirement:

```text
如果调用工具，message 必须包含“观察到的事实 + 建议用户确认的下一步”，不要写内部字段名。
```

Tests:

- Prompt contains `解释必须作为“可能”`.
- Prompt contains `不满足就只写普通观察，不打断`.
- Prompt still contains exact ASCII JSON tool-call example.

#### Verification

Run:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio model_client
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio popup_tool
```

#### Not Doing

- Do not add structured model output parsing.
- Do not force the model to emit JSON except the existing optional tool-call block.
- Do not have code parse semantic categories from the model.

### RP-5: Runtime Stability - Model-Call Contention Protection

#### User-Visible Result

When consolidation or other low-priority model work occupies the model too long, the desktop observer does not repeatedly fail and spam errors. The UI shows a system health state instead.

#### Files

- `cozmio/src-tauri/src/model_client.rs`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`
- Optional: `cozmio/src-tauri/src/ui_state.rs`

#### Implementation Shape

Current behavior:

- `classify_request_source("main_loop")` returns `High`, `allow_wait=true`.
- Low-priority `memory_consolidation` can occupy coordinator for long enough that main_loop gets repeated "模型调用繁忙".
- `ModelHealth` logs consecutive errors but does not protect loop cadence.

Target behavior:

1. Preserve priority classification; do not silently switch models.
2. Add a factual cooldown in `main_loop.rs` after repeated model-call busy/transport failures:

```rust
struct ModelHealth {
    consecutive_errors: u32,
    model_name: String,
    cooldown_until: Option<std::time::Instant>,
    last_error_text: Option<String>,
}
```

3. Cooldown rule:
   - If `record_error(error_text)` sees 3 consecutive errors whose text contains either:
     - `模型调用繁忙`
     - `HTTP request failed`
     - `timed out`
   - Set `cooldown_until = now + 60s`.
4. During cooldown:
   - Do not call observer model.
   - Record a factual diagnostic action record once per cooldown window.
   - UI status says: `模型暂时不可用，观察暂停 60 秒`.
5. On success, clear cooldown and error count.
6. No fallback model.
7. No semantic interpretation.

#### Verification

Add unit tests for `ModelHealth` if it remains in `main_loop.rs`, or move it to a testable module.

Run:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio model_health
cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio
node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/StatusPanel.js
```

If no standalone `model_health` test target exists, run:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio main_loop
```

#### Not Doing

- Do not route automatically to a different model.
- Do not decide the user is blocked.
- Do not create a task proposal automatically from model failure.

### RP-6: Factual Signal Card V0 In Workbench Only

#### User-Visible Result

The desktop workbench can show a "事实信号" card for system-visible facts without claiming their meaning. This is not a popup by default.

#### Files

- `cozmio/src-tauri/src/ui_state.rs`
- `cozmio/src-tauri/src/commands.rs`
- `cozmio/src-tauri/src/main_loop.rs`
- `cozmio/src-tauri/src/components/StatusPanel.js`

#### Implementation Shape

Add a UI state object named `runtime_signal`, not `task_change`, not `important_change`.

Shape:

```rust
pub struct RuntimeSignalInfo {
    pub signal_id: String,
    pub source: String,
    pub observed_at: i64,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub facts: Vec<String>,
    pub source_refs: Vec<String>,
    pub raw_excerpt: Option<String>,
}
```

Allowed facts examples:

- `same_error_count=3`
- `request_source=main_loop`
- `error_text=HTTP request failed...`
- `model_name=qwen3-vl:4b`

UI label:

```text
事实信号
```

UI copy:

```text
系统记录到以下事实。它们还不是任务结论。
```

Actions:

- `记录`
- `忽略`

No `修复`, no `派发`, no `这是阻塞`.

This RP exists to create a visible factual surface. Agent-generated proposal cards come later.

#### Verification

Run:

```powershell
cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio
node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/StatusPanel.js
```

Manual verification:

- Trigger three model-call failures.
- Workbench shows `事实信号`.
- Text does not contain `阻塞`, `卡住`, `重要`, or `任务阶段`.

#### Not Doing

- Do not create agent proposal UI yet.
- Do not add executor dispatch from signal card.
- Do not write stable memory from signal card.

### RP-7: Verification And Flywheel Closure

#### User-Visible Result

No new UI. The project records what was fixed and what remains.

#### Files

- `verification/last_result.json`
- `feature_list.json`
- `claude-progress.txt`

#### Implementation Shape

After RP-1 through RP-6:

1. Run all required verification commands.
2. Write `verification/last_result.json` with:
   - task: `Observer context boundary and runtime stability`
   - status: `PASS` or `PARTIAL`
   - commands and outputs
   - evidence files
   - semantic boundary summary
3. Add/update feature entry:
   - id: `OBSERVER-CONTEXT-BOUNDARY-STABILITY`
   - status: match verification
4. Update `claude-progress.txt`:
   - completed RPs
   - remaining risks
   - next recommended step: `SignalProposal / task-change card design`, only after factual boundary is stable.

#### Verification

Run:

```powershell
python -m json.tool D:/C_Projects/Agent/cozmio/feature_list.json > $null
python -m json.tool D:/C_Projects/Agent/cozmio/verification/last_result.json > $null
```

#### Not Doing

- Do not claim task-change cards are complete.
- Do not claim product-market validation.

## 6. Risk To Detection

| Risk | Detection |
|---|---|
| Raw `experience_sources` still enter observer prompt | `prompt_context` negative test asserts no `Foreground observation` under `【记忆召回】` |
| Recovery/system errors still enter observer prompt | Test asserts no `recovery_records` body and no `action_log_tail:` in `final_context` |
| Code introduces semantic labels | Grep forbidden terms in changed Rust files |
| Prompt tool-call JSON breaks | `cargo test -p cozmio popup_tool` |
| UI hides system failures | Manual / state test verifies system health shows model cooldown |
| Cooldown suppresses all observation forever | Unit test verifies success clears cooldown |
| Long duration still leaks | Tests assert no `231098` in prompt/context |
| Stable memory still contains transient phrases | Separate memory-cleanup task required; this plan only prevents new prompt pollution unless RP implementer explicitly edits stable guide |

## 7. Mouth-Words Scan Checklist

Before completion, run or manually scan changed code for forbidden code-owned semantic terms:

```powershell
Select-String -Path `
  D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/*.rs,`
  D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/*.js `
  -Pattern 'user_intent|task_stage|stuck|blocked|important|should_interrupt|workflow_stage|just_arrived|is_oscillating|last_switch_direction'
```

Allowed only if:

- Appears in comments explaining a forbidden pattern, or
- Appears in user-facing historical text that is not code-owned state, and the plan documents it.

## 8. Required Verification Bundle

Minimum commands after implementation:

```powershell
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio prompt_context
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio model_client
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio popup_tool
cargo test --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio window_monitor
cargo check --manifest-path D:/C_Projects/Agent/cozmio/cozmio/Cargo.toml -p cozmio
node --check D:/C_Projects/Agent/cozmio/cozmio/src-tauri/src/components/StatusPanel.js
python -m json.tool D:/C_Projects/Agent/cozmio/feature_list.json > $null
python -m json.tool D:/C_Projects/Agent/cozmio/verification/last_result.json > $null
```

If `cozmio.exe` locks test binaries, record the lock as `PARTIAL` and still run `cargo check -p cozmio`.

## 9. Self-Review A-F

### A. Current Truth

Covered actual code paths in `prompt_context.rs`, `model_client.rs`, `main_loop.rs`, and `window_monitor.rs`.

### B. Data Flow

Plan traces the bad path and target path from raw facts to prompt/UI.

### C. Agent Boundary

Explicitly separates Code / Model / User / Executor / UI ownership.

### D. Decision Completeness

Each RP specifies files, concrete behavior, tests, and non-goals.

### E. Semantic Boundary

Plan forbids code-owned semantic labels and keeps interpretation in agent/user proposal layer.

### F. Verification

Each RP has commands or manual checks. RP-7 closes flywheel records.

## 10. Execution Order

Do not reorder unless a compile dependency forces it:

1. RP-0 fixtures
2. RP-1 source admission boundary
3. RP-2 system health split
4. RP-3 duration trust boundary
5. RP-4 prompt wording
6. RP-5 model-call cooldown
7. RP-6 factual signal card
8. RP-7 flywheel closure

Reason: RP-1/RP-2 remove polluted inputs first; RP-3 fixes bad mechanical facts; RP-4 then adjusts model behavior; RP-5 stabilizes runtime; RP-6 exposes factual signals only after boundaries are clean.

