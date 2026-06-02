# Stage 1 Plan 08: Recall Loop Path Contract, Stop Control, And Debug Trace

日期：2026-06-01

## Problem

用户在聊天页询问“你还记得我们之前看过什么”时，页面暴露出大量 thinking，并连续围绕“路径是否存在”推理。最终虽然产生了回答，但回答建立在错误工具证据上。

真实 runtime 证据：

- Trace 文件：
  - `C:\Users\29913\AppData\Local\cozmio\recall_agent\traces\2026-06-01\01KT0QJD9Z8TNE88AN3XWBTEZH.jsonl`
- Stage1 report：
  - `C:\Users\29913\AppData\Local\cozmio\verification\stage1\report.json`
- 真实存在的文件：
  - `C:\Users\29913\AppData\Local\cozmio\world\current.md`
  - `C:\Users\29913\AppData\Local\cozmio\world\sessions\01KSZSB4WZV0YWW2XK4NN8V8C9.md`
  - `C:\Users\29913\AppData\Local\cozmio\memory\profile.md`

Trace 中的实际链路：

```text
UserMessage: 你还记得我们之前看过什么
step 0 read world/sessions/01KSZSB4WZV0YWW2XK4NN8V8C9.md -> 404
step 1 read world/current.md -> 404
step 2 read memory/profile.md -> 404
step 3 final answer: 系统未保存过会话数据
```

该结论错误。文件存在，错误来自模型可见路径写法与工具实际路径解析契约不一致。

## Meta Diagnosis

这是一个 **设计 + 计划验收问题**，同时表现为实现 bug。

- 设计问题：上下文里给模型的路径例子包含 `world/current.md`、`world/sessions/...`、`memory/profile.md`，但工具契约主路径是 `~/.cozmio/...`。
- 计划问题：之前计划没有要求“模型可见路径字面量必须能被工具直接执行”的回放验收。
- 实现问题：`read/grep/glob` 的路径归一化只支持 `~/.cozmio/...`，不支持上下文已经暴露给模型的裸 `world/...` / `memory/...`。
- 产品控制问题：聊天页缺少停止按钮；当前后端 `recall_send_message` 持有全局 sessions mutex 跨 `.await`，不能真正 abort 正在运行的 provider。
- 观测问题：thinking 很有价值，但当前结构化 trace 没有保存 thinking 统计，调试仍依赖 `cozmio.log` 和 UI 目视。

## Decision

本计划修 4 个方向：

1. 统一模型可见路径契约。
2. 增强工具失败的机械恢复信息。
3. 增加停止按钮，先完成 UI 级停止，再为后端 abort 留接口。
4. 把 thinking / tool error / repeated tool 的机械统计接入 model run trace。

不隐藏 thinking。当前阶段保留 thinking 可见，因为它是定位 agent loop 问题的调试窗口。

## Acceptance Evidence

### A. 路径契约回放

- 命令：
  - `cargo test -p cozmio path_validation --lib`
  - `cargo test -p cozmio read_accepts_model_visible_paths --lib`
  - `cargo test -p cozmio grep_glob_accept_model_visible_paths --lib`
- 期望：
  - `read("world/current.md")` 能解析到 `<data_dir>/world/current.md`
  - `read("memory/profile.md")` 能解析到 `<data_dir>/memory/profile.md`
  - `read("~/.cozmio/world/current.md")` 保持可用
  - `grep("world/days")` 与 `grep("~/.cozmio/world/days")` 都可用
  - `glob("world/sessions/*.md")` 与 `glob("~/.cozmio/world/sessions/*.md")` 都可用

### B. 工具错误帮助模型恢复，而不是误导成世界事实

- 命令：
  - `cargo test -p cozmio tool_error_contains_path_recovery_hint --lib`
- 期望：
  - 相对路径 `world/nope.md` 不存在时，错误仍是机械错误。
  - 错误 payload 包含：
    - `requested_path`
    - `resolved_path`
    - `allowed_roots`
    - `accepted_path_forms`
  - 不包含 `stuck`、`task_stage`、`user_intent`、`importance` 等语义字段。

### C. 聊天页有停止控制

- 命令：
  - `node --check cozmio/src-tauri/src/components/Chat.js`
  - `cargo check -p cozmio --bin cozmio`
- 运行证据：
  - 发送消息后，发送按钮位置出现停止控制。
  - 点击停止后，当前 turn 停止接收后续 progress chunks。
  - 输入框恢复可用。
  - trace 或 report 记录 `aborted_by_user` 的机械终态。

### D. 后端 abort 结构不再被全局 mutex 卡死

- 命令：
  - `cargo test -p cozmio recall_stop_does_not_wait_for_provider --lib`
  - `cargo test -p cozmio recall_send_does_not_hold_sessions_mutex_across_provider_await --lib`
- 期望：
  - `recall_stop_generation(session_id, run_id)` 能在 send 运行中返回。
  - `recall_close_session` 不再需要等待当前模型请求自然结束才能生效。
  - provider 不支持硬取消时，reactor 在下一次 step 边界停止并写 abort trace。

### E. thinking 作为调试证据保留，但结构化记录统计

- 命令：
  - `cargo test -p cozmio model_run_trace_records_thinking_stats --lib`
- 期望：
  - model run trace 记录：
    - `thinking_chars`
    - `content_chars`
    - `tool_error_count`
    - `repeated_tool_name_count`
    - `repeated_tool_error_count`
  - UI 仍能按设置显示 thinking。
  - 不新增代码合成语义标签。

### F. 真实问题回归用例

- 命令：
  - `cargo run --release --bin cozmio-eval -- bench --case recall_existing_world_paths`
- 期望：
  - fixture 中创建 `world/current.md`、`world/sessions/<id>.md`、`memory/profile.md`。
  - 模型使用裸路径或 `~/.cozmio` 路径都能读到文件。
  - 最终回答不能声称“系统未保存过会话数据”。
  - trace 中至少有一次 successful `ToolResult ok=true`。

## RP-1: 统一模型可见路径契约

**Current Truth**

- `context_spine.rs` 的 `How To Ground Answers` 曾提示模型读 `world/current.md`。
- `context_bundle.rs` 的查证顺序曾提示模型读 `world/current.md`、grep `world/days`。
- `system.md` 明确列出 `~/.cozmio/world/current.md`、`~/.cozmio/world/days/<YYYY-MM-DD>.md`、`~/.cozmio/world/sessions/<session-id>.md`、`~/.cozmio/memory/profile.md`。
- `agent_query_api/tools/shared/path_validation.rs::expand_tilde_to_data_dir` 只稳定支持 `~/.cozmio/...` 和 `~\.cozmio\...`。

**Implementation Shape**

在 `path_validation.rs` 里把以下路径形式都归一到 `ctx.data_dir`：

```text
~/.cozmio/world/current.md
~\.cozmio\world\current.md
world/current.md
world\current.md
memory/profile.md
memory\profile.md
```

上下文生成统一主推 `~/.cozmio/...`，但工具必须兼容裸 `world/...` / `memory/...`，因为旧上下文、旧 trace、模型自我修正中会继续出现这些形式。

**Key Path Tracing**

```text
context_bundle / context_spine / system.md
  -> model sees path literal
  -> model calls read/grep/glob with same literal
  -> path_validation expands path
  -> tool reads data_dir/world or data_dir/memory
  -> ToolResult ok=true
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 只改 prompt，工具仍不接受旧路径 | `read_accepts_model_visible_paths` 失败 |
| 只改 read，grep/glob 仍失败 | `grep_glob_accept_model_visible_paths` 失败 |
| 裸路径逃出 allowed roots | path traversal 单测继续覆盖 `../` |
| 上下文又出现不可执行路径 | scan 脚本提取 `world/`、`memory/` 字面量并调用工具 fixture |

## RP-2: 工具错误 payload 增加机械恢复信息

**Current Truth**

- 当前 read 失败返回类似：

```text
file_not_found: canonicalize world/current.md: 系统找不到指定的路径。
```

- 模型只能从这个错误中猜测 Windows 路径、data_dir、文件是否存在。
- 该错误没有告诉模型可接受路径形式。

**Implementation Shape**

工具错误 JSON 保持机械事实，不加语义判断：

```json
{
  "error": "file_not_found",
  "requested_path": "world/current.md",
  "resolved_path": "C:\\Users\\29913\\AppData\\Local\\cozmio\\world\\current.md",
  "allowed_roots": [
    "C:\\Users\\29913\\AppData\\Local\\cozmio\\world",
    "C:\\Users\\29913\\AppData\\Local\\cozmio\\memory"
  ],
  "accepted_path_forms": [
    "~/.cozmio/world/current.md",
    "world/current.md"
  ]
}
```

要求：

- 不写“你应该改用”这种模型指导句。
- 不写“用户没有历史”这种语义结论。
- 不把工具错误转换成最终回答。

**Key Path Tracing**

```text
tool_read
  -> canonicalize_under_roots
  -> fail
  -> ToolError with requested/resolved/allowed/forms
  -> reactor ToolResult
  -> model can retry with accepted path form
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 错误信息变成 prompt 指令 | 单测断言没有 `should` / `please` / `请` |
| 错误信息泄露 data_dir 以外路径 | allowed_roots 只允许 world/memory |
| 模型仍把路径错当无记忆 | eval case `recall_existing_world_paths` |

## RP-3: 停止按钮第一阶段：UI 级停止

**Current Truth**

- `Chat.js` 发送时禁用 input 和 send button。
- 没有 stop button。
- progress chunk 通过 `recall_progress:<session_id>` 持续进入 `handleProgress()`。
- `panel.__recall.activeTurn` 指向当前 turn。

**Implementation Shape**

前端新增 run token：

```js
panel.__recall.activeRunId = crypto.randomUUID()
panel.__recall.stoppedRunIds = new Set()
```

发送时：

- send button 切换为 stop button。
- turn 上保存 `data-run-id`。

点击停止：

- 将当前 `run_id` 加入 `stoppedRunIds`。
- `handleProgress()` 如果发现当前 run 已停止，丢弃后续 chunks。
- 恢复 input 和 button。
- 调用后端 `recall_stop_generation(sessionId, runId)`，如果后端命令不存在或失败，只记录 console warn，不阻塞 UI。

**Key Path Tracing**

```text
click send
  -> activeRunId set
  -> recall_send_message pending
  -> progress chunks render
click stop
  -> stoppedRunIds add runId
  -> input enabled
  -> later progress chunks ignored
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| stop 后旧 chunk 继续刷屏 | 手动运行长 thinking case，点击 stop 后 DOM 不增长 |
| stop 后下一次发送被旧 run 污染 | run id 隔离测试 |
| stop 文案被误当 agent 输出 | stop button 是静态 UI chrome，不进入 transcript chunks |

## RP-4: 停止按钮第二阶段：后端 abort 契约

**Current Truth**

- `recall_send_message` 当前拿 `sessions().lock().await`，再 `sess.send(&text).await`。
- 这意味着模型运行期间全局 session map mutex 被长期持有。
- `recall_close_session` 也需要同一把 mutex，所以用户点击 stop 时无法可靠中止正在运行的 provider。

**Implementation Shape**

新增命令：

```rust
#[tauri::command]
pub async fn recall_stop_generation(session_id: String, run_id: String) -> Result<(), String>
```

重构 session store：

- session map 存 `Arc<tokio::sync::Mutex<RecallSession>>`。
- `recall_send_message` 只短暂锁 map 取 Arc。
- provider await 期间不持有 map mutex。

新增取消状态：

```rust
pub struct RecallRunControl {
    pub run_id: String,
    pub cancelled: Arc<AtomicBool>,
}
```

`run_react()` 在以下边界检查 cancelled：

- 每个 model step 前。
- provider 返回后、执行工具前。
- 每个工具返回后。
- max steps 检查前。

取消时：

- trace 写 `Error { layer: "reactor", message: "aborted_by_user" }`
- model run trace 写 `RunEnd { status: "aborted" }`
- UI 收到 mechanical error chunk 或 stop chrome。

**Key Path Tracing**

```text
stop button
  -> recall_stop_generation(session_id, run_id)
  -> session.current_run.cancelled = true
  -> run_react boundary check
  -> abort result
  -> trace RunEnd aborted
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| stop 命令被 map mutex 卡住 | `recall_stop_does_not_wait_for_provider` |
| provider 无法硬取消 | reactor step boundary abort 测试 |
| close session 与 send 并发导致 panic | loom 或 tokio 并发测试 |
| aborted 被写成模型回答 | trace 中是 Error/RunEnd，不是 AgentResponse |

## RP-5: thinking 与重复工具的机械统计进入 model run trace

**Current Truth**

- UI 和 `cozmio.log` 能看到 full thinking。
- `recall_agent/traces/*.jsonl` 不保存 thinking。
- `model_runs/YYYY-MM-DD.jsonl` 已作为统一模型调用索引方向。

**Implementation Shape**

不把完整 thinking 默认写进 model run trace。

新增机械统计：

```json
{
  "thinking_chars": 8340,
  "content_chars": 141,
  "tool_call_count": 3,
  "tool_error_count": 3,
  "repeated_tool_name_count": 3,
  "repeated_tool_error_count": 3
}
```

`thinking_chars` 来源：

- provider stream 中 `thinking` delta 字符数累加。

`repeated_tool_name_count`：

- 同一 assistant turn 内同名工具调用次数。

`repeated_tool_error_count`：

- 同一 assistant turn 内同名工具连续失败次数。

这些都是机械事实，不命名“卡住”“困惑”“阶段”。

**Key Path Tracing**

```text
provider raw chunks
  -> RecallStreamSink counters
  -> run_react step diagnostics
  -> model_run_trace model_step_end
  -> verification/stage1/report.json summary
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| 统计变成语义标签 | scan forbidden fields |
| thinking 全文污染结构化 trace | 单测断言 model_run_trace 无完整 thinking body |
| 统计只在 cozmio.log 可见 | model_run_trace 单测读取 JSONL |

## RP-6: 回归 bench case

**Current Truth**

- 当前真实 bug 是“文件存在，但模型因为路径契约错读成 404”。
- 没有固定 case 防止复发。

**Implementation Shape**

新增 eval case：

```text
case_id: recall_existing_world_paths
question: 你还记得我们之前看过什么
fixture files:
  world/current.md
  world/sessions/<session-id>.md
  memory/profile.md
expected:
  at least one ToolResult ok=true
  final answer does not say files do not exist
  final answer references available world/session/profile content
```

**Key Path Tracing**

```text
fixture data_dir
  -> recall session
  -> model calls read path
  -> tool ok
  -> final answer
  -> bench assertion
```

**Risk -> Detection**

| 风险 | 检测 |
|---|---|
| eval 依赖真实用户目录 | fixture data_dir 临时目录 |
| 模型不稳定导致 case 偶发 | mock provider 回放裸路径和 tilde 两种工具调用 |
| 只测 final text 不测工具 | assert ToolResult ok=true |

## Parallelization

可并行：

- RP-1 与 RP-2 可并行。
- RP-3 与 RP-4 可分前后端并行，但接口名必须先锁定为 `recall_stop_generation`。
- RP-5 可与 RP-1/RP-2 并行。
- RP-6 在 RP-1/RP-2 完成后接入。

顺序锁：

```text
RP-1 + RP-2
  -> RP-6

RP-3 + RP-4
  -> runtime stop verification

RP-5
  -> Plan 07 model_run_trace verification
```

## Out Of Scope

- 隐藏 thinking。
- 更换模型。
- 训练数据导出。
- 让工具替模型判断用户意图。
- 把 repeated tool 统计命名为 stuck / task_stage。

## Skill Update Requirement

这次元问题必须写回 skills：

- `agent-design`：新增“上下文-工具契约一致性”设计门。
- `writing-plans`：新增“模型可见字面量必须回放到真实工具”的计划验收门。
- `systematic-debugging`：新增“暴露 thinking 是调试证据，不等于最终回答”的排障规则。

## Self Review

- Current Truth 来自真实 trace、report、context_spine、path_validation、Chat.js。
- 每个 RP 都有命令级验收。
- 不隐藏 thinking，尊重当前调试目标。
- 不新增语义字段。
- 停止按钮分 UI 止血与后端 abort 两阶段，避免把 UI stop 误称为真正取消。
