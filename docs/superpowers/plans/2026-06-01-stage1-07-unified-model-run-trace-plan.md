# Stage 1 Plan 07: Unified Model Run Trace

日期：2026-06-01

## 输入依据

- Spec / 方法论：`docs/superpowers/specs/2026-05-31-agent-loop-methodology.md`
- 主线锚点：`docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md`
- 数据边界锚点：`docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`
- 当前进度：`claude-progress.txt`
- 功能状态：`feature_list.json`
- 最近验证：`verification/last_result.json`
- 当前代码事实：
  - `cozmio/src-tauri/src/recall_agent/trace.rs`
  - `cozmio/src-tauri/src/recall_agent/session.rs`
  - `cozmio/src-tauri/src/recall_agent/reactor.rs`
  - `cozmio/src-tauri/src/memory_curator/reactor.rs`
  - `cozmio/src-tauri/src/memory_curator/ledger.rs`
  - `cozmio/src-tauri/src/trace_journal.rs`
  - `cozmio/src-tauri/src/external_task_trace.rs`

## Problem

聊天页已经证明一个现实问题：用户看到的是工具过程和空白终态，但开发侧需要靠多个文件手工拼接才能定位问题。

当前 Recall trace 能解释一次会话内部发生了什么；`cozmio.log` 能解释 provider 原始流；`memory_curator/consumption.jsonl` 能解释 Curator 消费了什么；`trace_journal.rs` 和 `external_task_trace.rs` 已经存在，但没有形成跨模型调用的统一入口。

本计划只解决当前产品排障和闭环验证。训练样本导出不在本计划内。

## Decision

新增统一模型调用轨迹层：`model_run_trace`。

文件布局固定为：

```text
C:\Users\29913\AppData\Local\cozmio\
  traces\
    model_runs\
      YYYY-MM-DD.jsonl
    recall_agent\
      YYYY-MM-DD\
        <session_id>.jsonl
    memory_curator\
      YYYY-MM-DD\
        <run_id>.jsonl
```

职责分工：

- `traces/model_runs/YYYY-MM-DD.jsonl`：跨模块索引账本，一次模型运行写多行机械事件。
- `traces/recall_agent/YYYY-MM-DD/<session_id>.jsonl`：Recall 会话详细过程，保留现有事件。
- `traces/memory_curator/YYYY-MM-DD/<run_id>.jsonl`：Curator ReAct 详细过程，新增。
- `memory_curator/consumption.jsonl`：继续记录 Curator 已消费到哪里和写了什么记忆，不承载模型 step 细节。
- `cozmio.log`：继续记录人类排障日志和 provider raw line，不作为结构化主事实源。

## Trace Contract

统一账本只记录运行事实。

允许字段：

```json
{
  "schema_version": 1,
  "ts_ms": 1790907423123,
  "area": "recall_agent",
  "run_id": "run_01",
  "session_id": "01KSZM1WTDJG61QQ0QT251X5DD",
  "step": 1,
  "event": "model_step_end",
  "provider": "openai_compatible",
  "model": "gemini-3-flash-preview",
  "finish_reason": "stop",
  "prompt_tokens": 4859,
  "completion_tokens": 0,
  "content_chars": 0,
  "thinking_chars": 0,
  "tool_call_count": 0,
  "tool_names": [],
  "tool_result_bytes": 0,
  "status": "empty_completion",
  "error_layer": "model",
  "error_message": "empty_completion",
  "detail_trace_path": "C:\\Users\\29913\\AppData\\Local\\cozmio\\traces\\recall_agent\\2026-06-01\\01KSZM1WTDJG61QQ0QT251X5DD.jsonl"
}
```

禁止字段：

- `is_oscillating`
- `just_arrived`
- `last_switch_direction`
- `stuck`
- `task_stage`
- `user_intent`
- `workspace_hint`
- `urgency`
- `importance`
- `is_focused`
- `auto_remember_model_output`

禁止行为：

- 不把账本内容默认注入模型上下文。
- 不用账本字段路由模型行为。
- 不把 `status` 当用户语义，它只表示机械终态。
- 不让 reactor 伪造最终回答。
- 不把 provider `[DONE]` 当 `final_answer`。

## Acceptance Evidence

### A. 聊天页工具后空白能被结构化定位

- 命令：
  - `cargo check -p cozmio --lib`
  - `cargo check -p cozmio --bin cozmio`
  - `node --check cozmio/src-tauri/src/components/Chat.js`
  - `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1`
  - `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_model_run_trace.ps1`
- 运行证据：
  - 用户重启 `cozmio.exe` 后在聊天页提问一次。
  - `C:\Users\29913\AppData\Local\cozmio\traces\model_runs\<today>.jsonl` 存在。
  - 该文件有 `area="recall_agent"`、`event="model_step_end"`、`step=0` 的行。
  - 如果 provider 返回空 completion，该文件有 `status="empty_completion"` 与 `error_layer="model"` 的行。
  - 该行的 `detail_trace_path` 指向存在的详细 trace 文件。

### B. Recall 详细 trace 与全局索引能互相定位

- 命令：
  - `cargo test -p cozmio model_run_trace --lib`
  - `cargo test -p cozmio recall_model_run_trace --lib`
- 文件证据：
  - 详细 trace 仍包含 `SessionStart`、`UserMessage`、`ModelStreamEnd`、`ToolCall`、`ToolResult`、`AgentResponse` 或 `Error`。
  - 全局索引行中的 `detail_trace_path` 能打开详细 trace。
  - 详细 trace 不再因为 UI 渲染重复产生第二组 `ToolCall` 事实。

### C. Memory Curator 的模型调用进入同一索引

- 命令：
  - `cargo test -p cozmio memory_curator_model_run_trace --lib`
  - `cargo check -p cozmio --lib`
- 运行证据：
  - Curator 触发一次后，`traces/model_runs/<today>.jsonl` 出现 `area="memory_curator"`。
  - `traces/memory_curator/<today>/<run_id>.jsonl` 存在。
  - `memory_curator/consumption.jsonl` 仍增长，且不被替换。

### D. 主线接线

- M1：
  - `git -C D:\C_Projects\Agent\cozmio log master --since="2026-06-01" -- cozmio/src-tauri/src/model_run_trace.rs cozmio/src-tauri/src/recall_agent cozmio/src-tauri/src/memory_curator verification/scan_model_run_trace.ps1`
  - 输出非空。
- M2：
  - `Select-String -LiteralPath cozmio/src-tauri/src/main.rs,cozmio/src-tauri/src/lib.rs -Pattern "model_run_trace"`
  - `lib.rs` 和 `main.rs` 都命中。
- M3：
  - `C:\Users\29913\AppData\Local\cozmio\traces\model_runs\<today>.jsonl` mtime 晚于本次启动时间。
  - `C:\Users\29913\AppData\Local\cozmio\verification\stage1\report.json` 中新增 `model_run_trace_path` 且路径存在。

## RP-1: 新增 model_run_trace 模块

**Current Truth**

- `recall_agent/trace.rs` 是 Recall 专用 writer，路径在 `RecallAgentPaths::session_trace_path()` 下。
- `trace_journal.rs` 只做 transcript link，不记录 provider、token、finish_reason、step、tool result bytes。
- `external_task_trace.rs` 只验证外部任务事件名，不记录模型运行。
- `main.rs` 声明了 `mod trace_journal;` 和 `mod external_task_trace;`，`lib.rs` 没有导出它们。

**Implementation Shape**

新增：

```text
cozmio/src-tauri/src/model_run_trace.rs
```

核心类型：

```rust
pub struct ModelRunTracePaths {
    pub root: PathBuf,
    pub model_runs_dir: PathBuf,
}

pub enum ModelRunEvent<'a> {
    RunStart { ... },
    ModelStepEnd { ... },
    ToolCall { ... },
    ToolResult { ... },
    FinalAnswer { ... },
    Error { ... },
    RunEnd { ... },
}

pub struct ModelRunTraceWriter {
    path: PathBuf,
    file: File,
}
```

固定路径：

```rust
data_dir.join("traces").join("model_runs").join(format!("{date}.jsonl"))
```

事件字段固定为机械事实：

- `schema_version`
- `ts_ms`
- `area`
- `run_id`
- `session_id`
- `step`
- `event`
- `provider`
- `model`
- `finish_reason`
- `prompt_tokens`
- `completion_tokens`
- `content_chars`
- `thinking_chars`
- `tool_call_count`
- `tool_names`
- `tool_result_bytes`
- `status`
- `error_layer`
- `error_message`
- `detail_trace_path`

实现要求：

- append-only JSONL。
- 每行 `sync_data()`。
- `area` 只允许：
  - `recall_agent`
  - `memory_curator`
  - `subagent`
  - `context_compactor`
  - `daily_dream`
  - `self_iteration`
- `event` 只允许：
  - `run_start`
  - `model_step_end`
  - `tool_call`
  - `tool_result`
  - `final_answer`
  - `error`
  - `run_end`
- `status` 只允许：
  - `running`
  - `tool_calls_requested`
  - `complete`
  - `length_limit`
  - `empty_completion`
  - `provider_error`
  - `tool_error`
  - `max_steps`
  - `aborted`
- `error_layer` 只允许：
  - `http`
  - `provider`
  - `reactor`
  - `tauri`
  - `frontend`
  - `model`
  - `tool`
  - `none`

**Key Path Tracing**

```text
data_dir
  -> ModelRunTracePaths::from_data_dir
  -> ModelRunTraceWriter::open_today
  -> append(ModelRunEvent)
  -> traces/model_runs/YYYY-MM-DD.jsonl
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 新模块只在 `main.rs` 可见，测试无法引用 | M2 命令同时检查 `lib.rs` 和 `main.rs` |
| 新字段混入语义判断 | `scan_model_run_trace.ps1` 扫描禁止字段 |
| JSONL 损坏后无法读 | 单测写入 3 行后逐行 parse |
| 文件路径散到各模块 | 单测断言所有路径由 `ModelRunTracePaths` 生成 |

**Acceptance Evidence**

- `cargo test -p cozmio model_run_trace --lib`
- `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_model_run_trace.ps1`

## RP-2: Recall 接入统一索引账本

**Current Truth**

- `RecallSession::new()` 在 `session.rs` 打开 `TraceWriter`。
- `run_react()` 在 `reactor.rs` 写 `ModelStreamEnd`、`ToolCall`、`ToolResult`、`AgentResponse`、`Error`。
- `stage1_report.rs` 在 `RecallSession::send()` 后写 `verification/stage1/report.json`。
- 当前截图问题的详细 trace 能证明 step 0 工具调用后 step 1 空 completion。

**Implementation Shape**

在 `RecallSession` 中新增字段：

```rust
model_run_trace: ModelRunTraceWriter,
model_run_trace_path: PathBuf,
```

`RecallSession::new()`：

- 生成 `run_id`。
- 打开 `traces/model_runs/<today>.jsonl`。
- 写 `RunStart { area: "recall_agent", session_id, detail_trace_path }`。

`run_react()` 参数新增：

```rust
model_run_trace: &mut ModelRunTraceWriter
```

写入点：

- provider 返回后：写 `ModelStepEnd`。
- tool call 执行前：写 `ToolCall`。
- tool result 返回后：写 `ToolResult`，包含 `tool_result_bytes`。
- final assistant message 产生后：写 `FinalAnswer`。
- EmptyCompletion / provider error / max steps：写 `Error` 和 `RunEnd`。

`stage1_report.rs` 新增字段：

```json
{
  "model_run_trace_path": "...",
  "model_run_trace_events": 7
}
```

**Key Path Tracing**

```text
recall_send_message
  -> RecallSession::send
  -> run_react
  -> provider.complete_chat
  -> TraceEvent::ModelStreamEnd
  -> ModelRunEvent::ModelStepEnd
  -> tool dispatch
  -> TraceEvent::ToolResult
  -> ModelRunEvent::ToolResult
  -> final answer / error
  -> stage1_report includes model_run_trace_path
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 写全局索引失败中断聊天 | 单测使用只读目录模拟写失败，Recall 详细 trace 仍可写，错误进入 `cozmio.log` |
| ToolCall 在 UI 层重复后污染账本 | 单测读取 model run JSONL，`tool_call` 数等于详细 trace `ToolCall` 数 |
| EmptyCompletion 没被索引 | `run_react_empty_completion_returns_error_chunk` 增加断言 `status="empty_completion"` |
| FinalAnswer 没进入账本 | `run_react_appends_final_assistant_message_to_history` 增加断言 `event="final_answer"` |

**Acceptance Evidence**

- `cargo test -p cozmio recall_model_run_trace --lib`
- 重启桌面端后聊天一次，`traces/model_runs/<today>.jsonl` 出现 `area="recall_agent"`。

## RP-3: Memory Curator 接入详细 trace 和统一索引

**Current Truth**

- `memory_curator/reactor.rs` 已有 ReAct 循环。
- Curator 当前只把运行结果写到 `memory_curator/consumption.jsonl`。
- `ConsumptionLedgerEntry` 已有 `started_at_ms`、`ended_at_ms`、`trigger_reason`、`consumed_traces`、`actions`、`abstain`、`tokens_used`。
- Curator 没有与 Recall 同级的 per-run detailed trace。

**Implementation Shape**

新增路径：

```text
traces/memory_curator/YYYY-MM-DD/<run_id>.jsonl
```

Curator 每次 `run_once()`：

- 打开 detailed trace writer。
- 打开 `ModelRunTraceWriter`。
- 写 `RunStart { area: "memory_curator", run_id, detail_trace_path }`。
- 每次 `provider.complete_chat()` 后写 `ModelStepEnd`。
- 每个工具调用写 `ToolCall` / `ToolResult`。
- 终态写 `RunEnd`：
  - 有 action：`status="complete"`
  - 空 completion：`status="empty_completion"`
  - provider 错误：`status="provider_error"`
  - max steps：`status="max_steps"`
  - already running：只写 `RunEnd { status="aborted" }`

详细 trace 事件使用同一批机械 event 名：

- `RunStart`
- `ModelStepEnd`
- `ToolCall`
- `ToolResult`
- `CuratorAction`
- `Error`
- `RunEnd`

`consumption.jsonl` 不删除、不改成索引账本。

**Key Path Tracing**

```text
memory_curator trigger_monitor
  -> reactor::run_once
  -> model_run_trace RunStart
  -> provider.complete_chat
  -> model_run_trace ModelStepEnd
  -> curator tool dispatch
  -> model_run_trace ToolCall / ToolResult
  -> actions written to memory md
  -> consumption.jsonl append
  -> model_run_trace RunEnd
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| Curator 只有 consumption，没有 step 级 trace | 单测断言 `traces/memory_curator/<date>/<run_id>.jsonl` 存在 |
| `consumption.jsonl` 被替换导致游标丢失 | 单测断言 Curator 完成后 consumption entry 仍写入 |
| Curator 自己的 no-op 语义污染账本 | scan 脚本检查禁止字段 |
| already-running 逃过索引 | 单测触发并发 run，索引出现 `status="aborted"` |

**Acceptance Evidence**

- `cargo test -p cozmio memory_curator_model_run_trace --lib`
- Curator 触发后：
  - `traces/model_runs/<today>.jsonl` 有 `area="memory_curator"`。
  - `memory_curator/consumption.jsonl` mtime 更新。

## RP-4: 验证脚本和 Stage1 报告接线

**Current Truth**

- `verification/scan_stage1_no_field_protocols.ps1` 已做禁止字段扫描。
- `verification/stage1/generate_report.ps1` 和 `verify.ps1` 已生成 Stage1 report。
- `verification/last_result.json` 当前记录 Plan 02 状态。

**Implementation Shape**

新增：

```text
verification/scan_model_run_trace.ps1
verification/stage1/verify_model_run_trace.ps1
```

`scan_model_run_trace.ps1` 检查：

- `model_run_trace.rs` 存在。
- `lib.rs` 和 `main.rs` 声明 `model_run_trace`。
- `recall_agent/session.rs` 引用 `ModelRunTraceWriter`。
- `memory_curator/reactor.rs` 引用 `ModelRunTraceWriter`。
- 仓库新增/修改代码中没有禁止字段。
- `trace_journal.rs` 没有被当成模型运行账本入口。

`verify_model_run_trace.ps1` 检查 runtime：

- `%LOCALAPPDATA%\cozmio\traces\model_runs\<today>.jsonl` 存在。
- 至少一行 `area=recall_agent`。
- 至少一行 `event=model_step_end`。
- 每个有 `detail_trace_path` 的行路径存在。
- 如果 `verification/stage1/report.json` 存在，里面的 `model_run_trace_path` 路径存在。

`stage1_report.rs` 新增：

- `model_run_trace_path`
- `model_run_trace_event_count`
- `last_model_run_status`
- `last_model_error_layer`

**Key Path Tracing**

```text
runtime model run
  -> traces/model_runs/YYYY-MM-DD.jsonl
  -> verification/stage1/generate_report.ps1
  -> verification/stage1/report.json
  -> verification/stage1/verify_model_run_trace.ps1
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 静态通过但 runtime 没产物 | `verify_model_run_trace.ps1` 失败 |
| report 有字段但路径不存在 | `verify_model_run_trace.ps1` 检查 `Test-Path` |
| 新模块未进入 lib 测试 | `scan_model_run_trace.ps1` 检查 `lib.rs` |
| 只修 Recall，Curator 漏接 | `scan_model_run_trace.ps1` 检查 `memory_curator/reactor.rs` |

**Acceptance Evidence**

- `powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_model_run_trace.ps1`
- `powershell -NoProfile -ExecutionPolicy Bypass -File verification/stage1/verify_model_run_trace.ps1`

## RP-5: Flywheel 同步

**Current Truth**

- `claude-progress.txt` 记录当前 Stage1 多个计划状态。
- `feature_list.json` 当前任务是 `STAGE1-PLAN06-MAIN-LOOP-ANCHOR-AND-PROJECT-MEMORY-2026-06-01`。
- `verification/last_result.json` 当前是 Plan 02 结果。

**Implementation Shape**

实现完成后更新：

- `feature_list.json`
  - 新增 `STAGE1-PLAN07-UNIFIED-MODEL-RUN-TRACE-2026-06-01`
  - 状态初始为 `pass_static_runtime_pending`
  - runtime 验证完成后改为 `pass_static_runtime_verified`
- `claude-progress.txt`
  - 写入 Plan 07 的 RPs、验证结果、M3 待办。
- `verification/last_result.json`
  - 写入本计划的验证命令、结果、产物路径。

**Key Path Tracing**

```text
implementation
  -> cargo / node / scan verification
  -> runtime artifact check
  -> verification/last_result.json
  -> feature_list.json
  -> claude-progress.txt
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 代码实现了但 feature list 没更新 | `Select-String feature_list.json -Pattern "STAGE1-PLAN07"` |
| 验证结果没有记录 | `Test-Path verification/last_result.json` 且内容含 `model_run_trace` |
| Runtime pending 被误写成完成 | M3 证据不存在时状态只能是 `pass_static_runtime_pending` |

**Acceptance Evidence**

- `Select-String -LiteralPath feature_list.json -Pattern "STAGE1-PLAN07-UNIFIED-MODEL-RUN-TRACE-2026-06-01"`
- `Select-String -LiteralPath claude-progress.txt -Pattern "Stage 1 Plan 07"`
- `Select-String -LiteralPath verification/last_result.json -Pattern "model_run_trace"`

## Parallelization

可并行：

- RP-1 与 RP-4 的脚本草稿可并行。
- RP-2 与 RP-3 在 RP-1 类型确定后可并行。
- RP-5 在 RP-2/RP-3/RP-4 验证完成后执行。

顺序锁：

```text
RP-1
  -> RP-2 + RP-3
  -> RP-4
  -> RP-5
```

## Out Of Scope

- 训练样本导出。
- UI 新面板。
- 自动压缩算法修改。
- 新模型路由策略。
- 让日志进入模型上下文。
- 用代码判断用户意图。

## Self Review

- A. Spec 输入完整：已引用 agent loop 方法论和主线锚点。
- B. Current Truth 真实：每个 RP 引用当前仓库已读文件。
- C. 数据流闭环：从模型调用到详细 trace、全局索引、Stage1 report、runtime 验证闭合。
- D. 风险有检测：每个 RP 有 Risk -> Detection。
- E. 语义边界：只记录机械事实，禁止字段显式列出。
- F. 验证可机械执行：每条验收都有命令、文件、mtime 或 JSONL 行证据。
