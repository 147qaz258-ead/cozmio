# Stage 1 Plan 05：旧模块机械能力拆分与 Stage 1 Bench

日期：2026-05-31

输入 spec：
- `docs/superpowers/specs/2026-05-31-legacy-module-activation-design.md`
- `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`

Tier：2

## Current Truth

- 旧模块已在 `cozmio/src-tauri/src/archive/**`。
- `main_loop.rs` 仍存在并引用 legacy 模块，但默认主线不该恢复旧主动系统。
- Gate-0 已通过。
- 需要把旧模块中的机械能力拆成新模块，再用 Stage 1 bench 验证主线。

## Acceptance Evidence

- Gate-0 exit 0。
- `cargo check -p cozmio --lib` exit 0。
- `cargo check -p cozmio --bin cozmio` exit 0。
- `cargo run --release --bin cozmio-eval -- stage1` exit 0。
- `verification/stage1/report.json` 存在。

## RP-1：Runtime Mechanical Parts

**Current Truth**
- `main_loop.rs` 中有 ModelHealth、OutputInbox、watchdog 等可复用机械代码。

**Implementation Shape**
- 新建：

```text
runtime/model_health.rs
runtime/output_inbox.rs
runtime/watchdog.rs
```

- 只迁机械逻辑。
- 不迁 popup、decision、proposal、shadow 调用。

**Key Path Tracing**

```text
provider/tool/task runtime
  -> model_health/watchdog/output_inbox
  -> log mechanical state
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| legacy main_loop path reactivated | scan_deprecation_mod_and_ipc |
| popup/proposal references return | Gate-0 + grep legacy names |

**Acceptance Evidence**
- unit tests for model_health/output_inbox。

## RP-2：External Task Trace

**Current Truth**
- `executor_adapter.rs` already rejects forbidden semantic event kinds.

**Implementation Shape**
- 新建 `external_task_trace.rs`。
- Keep event kinds:
  - assistant_message
  - tool_call
  - tool_result
  - stdout
  - stderr
  - file_changed
  - permission_requested
  - error
- No dispatch.

**Key Path Tracing**

```text
subagent/task event
  -> external_task_trace normalize
  -> agents/**/*.jsonl
  -> UI/message stream
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| event kind adds semantic term | existing validator test |
| trace not paired | stage1 bench |

**Acceptance Evidence**
- event kind validator tests pass。

## RP-3：Permission Budget

**Current Truth**
- `autonomy.rs` contains budget/mode mechanics but naming is wrong.

**Implementation Shape**
- New `permission_budget.rs`。
- Modes:
  - readonly
  - supervised
  - full
- Used only before tool execution.
- Does not decide proactive behavior.

**Key Path Tracing**

```text
tool call
  -> permission_budget gate
  -> execute or request approval
  -> transcript event
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| permission budget controls agent initiative | scan no autonomy route |
| full mode bypasses confirmation for write | permission tests |

**Acceptance Evidence**
- write tool requires supervised/full according to config。

## RP-4：Trace Journal

**Current Truth**
- `ledger.rs` has append-only machinery but old semantic naming.

**Implementation Shape**
- New `trace_journal.rs`。
- Store mechanical events only.
- Link to transcript files.

**Key Path Tracing**

```text
chat/tool/subagent/compact/skill/profile event
  -> trace_journal append
  -> eval reads trace
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| journal becomes decision ledger | field scan |
| trace misses events | stage1 bench trace completeness |

**Acceptance Evidence**
- trace completeness dimension PASS。

## RP-5：Stage 1 Eval

**Current Truth**
- Existing bench failed earlier because model endpoint was unavailable.
- Stage 1 needs dedicated cases.

**Implementation Shape**
- Add `cozmio-eval stage1` with cases:
  - `world_session_recall`
  - `context_bundle_no_field_protocols`
  - `compact_resume`
  - `subagent_isolation`
  - `markdown_skill_recall`
  - `profile_recall`
  - `error_visible`

**Key Path Tracing**

```text
eval fixture/runtime case
  -> run chat/task path
  -> inspect transcripts/files/logs
  -> report.json
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| eval passes without real files | report requires file mtimes |
| model endpoint down | status fail_runtime_model_endpoint |

**Acceptance Evidence**
- `verification/stage1/report.json` exists。
- all required dimensions present。

## M1/M2/M3

- M1：master commit contains extracted modules and eval.
- M2：default runtime uses new mechanical modules, archive remains not default active.
- M3：fresh traces, transcripts, compact summaries, skill/profile files in runtime.

## A-F 自审

- A. Inputs complete.
- B. Current Truth from archive/main_loop/bench state.
- C. Data flow closed.
- D. Risk mapped.
- E. No open decision holes.
- F. Mechanical verification specified.
