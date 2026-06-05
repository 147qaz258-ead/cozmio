# Chat Request Runtime Visibility Design

日期：2026-06-05

状态：设计已批准，等待实施计划

类型：入口层 UI + Agent runtime 可观测性

这份文档锁定 Recall 聊天请求的运行时可见性。它不是加载动画设计。目标是让用户在 UI 中看见“这一轮请求现在卡在哪个物理环节”，而不是通过 GPU 占用、空白气泡或后台日志猜测模型是否还活着。

## 1. 产品位置

当前 Stage 1 第一体验是：

```text
用户可以问 Recall 刚才发生了什么，模型能用通用工具找到真实屏幕/世界证据，并带引用回答。
```

本设计改善的是这个体验的入口层反馈：

- 用户发出 Recall 问题后，能看到请求是否已经进入队列、模型、工具、流式输出或错误终态。
- 用户能确认模型是否真的请求了工具，而不是从默认上下文里直接作答。
- 用户能区分“模型还在排队”“provider 没有返回 content”“工具已跑完但最终回答没来”“Tauri 调用失败”。

不改变：

- Recall 的证据来源；
- read / grep / glob / write / agent 等工具语义；
- 模型如何理解用户意图；
- world/current.md 和 world/days/<date>.md 的文件内容契约。

## 2. 设计原则

### 2.1 只展示机械事实

UI 可以展示：

- 时间戳、耗时、队列等待；
- provider / model 名称；
- ReAct step；
- RawChunk kind；
- tool name、args 摘要、结果大小、耗时；
- prompt_tokens / completion_tokens；
- finish_reason；
- L1-L5 错误层；
- trace path / request id / session id。

UI 不展示：

- `stuck`、`task_stage`、`urgency`、`importance`、`user_intent`；
- “用户正在做 X”这类代码合成语义；
- “模型认为这很重要”；
- “已理解你的任务”；
- “正在分析你的意图”。

如果要表达“长时间没有新内容”，用机械事实：

```text
42s 未收到 content_delta
最近事件：tool_result_returned
等待对象：provider final assistant message
```

不要表达：

```text
模型卡住了
模型正在努力思考
任务进入收尾阶段
```

### 2.2 UI 文案是静态 chrome

当前 Chat.js 有 no-code-synthesized-language 约束。新增 runtime HUD 必须沿用这条边界：

- 后端传 RawChunk / runtime event 的事实字段；
- 前端可以用固定 UI chrome 渲染状态标签；
- 前端不得根据模型输出合成 assistant voice；
- 怪话皮肤只能是静态 UI copy，不进入 trace、prompt、tool result 或模型上下文。

### 2.3 Trace canonical，UI best-effort

后端 trace JSONL 是事实源。Tauri event / UI HUD 是镜像。

UI 丢事件不能影响 reactor；reactor 不能因为 UI channel 失败而中断请求。

## 3. 用户可见形状

### 3.1 气泡下方状态 pill

每个 assistant turn 在气泡底部显示一行紧凑状态：

```text
排队 0.4s -> 模型槽 1.8s -> 已发送 -> 工具 read 121ms -> 生成中 37 tokens
```

窄屏或空间不足时压缩为：

```text
工具 read 121ms · 等待最终回答 · 42s
```

状态 pill 不占用主要回答区域，不阻止 RawChunk 正文继续流式渲染。

### 3.2 Runtime timeline 抽屉

点击状态 pill 展开当前 turn 的 timeline：

```text
Request
- request_id: ...
- session_id: ...
- model: qwen3-vl:4b
- provider: ollama

Timeline
- queued                    +0ms
- model_slot_wait_started    +12ms
- model_slot_acquired        +1820ms
- provider_request_started   +1834ms
- thinking_delta             +2510ms  chunks=14
- tool_call_started          +4102ms  read
- tool_call_returned         +4223ms  bytes=8392
- provider_ended             +6110ms  finish=tool_calls
- provider_request_started   +6120ms
- content_delta              +6991ms  chunks=8
- provider_ended             +8211ms  finish=stop
- complete                   +8240ms
```

这个 timeline 只显示 runtime facts。长文本内容继续由 RawChunk renderer 负责。

### 3.3 Debug raw view

在 debug display mode 下，timeline 每个事件可以展开 raw JSON：

```json
{
  "kind": "tool_call_returned",
  "step": 2,
  "name": "read",
  "elapsed_ms": 121,
  "response_bytes": 8392,
  "trace_ref": "..."
}
```

quiet 模式默认不展示 raw JSON。

## 4. Runtime event contract

新增或扩展一个机械事件流，建议命名为：

```text
RecallRuntimeEvent
```

字段：

```text
request_id: string
session_id: string
turn_id: string
ts_ms: i64
kind: enum
step: Option<u32>
data: object
```

`request_id` 是单次用户问题的运行 id。`turn_id` 是 UI assistant turn id。`session_id` 是 Recall session id。

### 4.1 事件 kind

允许 kind：

```text
turn_created
queued
model_slot_wait_started
model_slot_acquired
model_slot_released
provider_request_started
provider_raw_line
thinking_delta
content_delta
provider_ended
chat_response_status
tool_call_started
tool_call_returned
tool_result_injected
final_answer_started
complete
empty_completion
length_limit_reached
error
cancel_requested
cancel_observed
```

`thinking_delta` / `content_delta` 可以只累计 count 和 chars，不要复制完整 delta 到 runtime event；完整字节仍由 RawChunk 管道负责。

### 4.2 ChatResponseStatus 显式映射

四态必须显式映射：

| ChatResponseStatus | Runtime event | UI 表示 |
|---|---|---|
| Complete | `chat_response_status` + `complete` | 完成 |
| ToolCallsRequested | `chat_response_status` + tool events | 请求工具 |
| LengthLimitReached | `length_limit_reached` | 达到输出上限 |
| EmptyCompletion | `empty_completion` | 空响应，显示 provider evidence |

禁止 fall-through。禁止把 provider_ended 或 `[DONE]` 当作用户可见最终回答。

## 5. Hook points

### 5.1 Backend

相关位置：

- `cozmio/src-tauri/src/recall_agent/reactor.rs`
- `cozmio/src-tauri/src/recall_agent/provider.rs`
- `cozmio/src-tauri/src/recall_agent/commands.rs`
- `cozmio/src-tauri/src/model_call_coordinator.rs`
- `cozmio/src-tauri/src/recall_agent/tool_client.rs`

建议：

1. 在 `recall_send_message` 入口创建 request_id / turn_id。
2. 在 model_call_coordinator acquire 前后发 `model_slot_*`。
3. 在 provider.chat_with_chunks 前发 `provider_request_started`。
4. 在 `RecallStreamSink` 中累计 thinking/content count，并镜像 runtime event。
5. 在 tool call dispatch 前后发 `tool_call_started` / `tool_call_returned`，带 elapsed_ms 和 response_bytes。
6. 在 ChatResponseStatus match 分支发明确终态事件。
7. error 事件保留原始错误 payload，并附 mechanical layer。

### 5.2 Frontend

相关位置：

- `cozmio/src-tauri/src/components/Chat.js`
- `cozmio/src-tauri/src/components/tool_registry.js`
- `cozmio/src-tauri/src/components/error_registry.js`
- `cozmio/src-tauri/src/components/styles.css`

建议：

1. `panel.__recall.activeTurn` 挂载 runtime state。
2. `handleProgress` 同时接受 `raw_chunks` 和 `runtime_events`。
3. 新增 `renderRuntimeEvent(turn, event)`，只更新状态 pill / timeline，不写 assistant 正文。
4. timeline 使用 details 抽屉，quiet 模式只开摘要，debug 模式允许 raw JSON。
5. 样式必须稳定尺寸，避免状态文案撑坏聊天布局。

## 6. UI 皮肤

皮肤只改变静态 chrome，不改变 event kind。

### 6.1 默认工程版

```text
queued: 排队
model_slot_wait_started: 等待模型槽
provider_request_started: 请求已发送
thinking_delta: thinking
content_delta: 生成中
tool_call_started: 工具调用
tool_call_returned: 工具返回
empty_completion: 空响应
length_limit_reached: 输出上限
error: 错误
```

### 6.2 怪话模式

用于设置项，不默认开启：

```text
queued: 等炉位
model_slot_wait_started: 排队抢显卡
provider_request_started: 敲模型机房的门
thinking_delta: 脑内施工
content_delta: 把话捋成人话
tool_call_started: 翻证据柜
tool_call_returned: 证据到案
empty_completion: 它沉默了，但日志还在
length_limit_reached: 话说到一半被截胡
error: 程序性事故
```

这套文案不进入 trace，不进入模型上下文，不作为状态判断依据。

## 7. 非目标

本设计不做：

- 新 agent；
- 多 agent 状态总线；
- 任务阶段识别；
- 用户意图识别；
- 自动判断 stuck；
- 自动重试策略变更；
- 自动写入长期记忆；
- 入口层恢复现场卡片。

## 8. 验证标准

### 8.1 静态验证

新增 verification script，建议：

```text
verification/stage1/verify_chat_request_runtime_visibility.ps1
```

检查：

- `RecallRuntimeEvent` 不含 FORBIDDEN_FIELDS；
- ChatResponseStatus 四态都有 runtime event 映射；
- `provider_ended` 不被当作 final assistant answer；
- Chat.js 新增 runtime renderer 不向 `.chat-progress-stream` 注入 code-synthesized assistant prose；
- 怪话 copy 只存在于前端静态 registry，不在 Rust prompt / trace schema / system.md。

### 8.2 运行验证

用户重启 cozmio.exe 后执行：

1. 打开聊天页。
2. 问：“你记得我刚才和 codex 聊过什么吗？”
3. 观察 assistant turn 状态 pill。
4. 展开 runtime timeline。

合格证据：

- timeline 有 request_id / session_id；
- 能看到 model_slot 等待或 provider request；
- 如果模型调用工具，timeline 有 tool_call_started / tool_call_returned；
- 如果模型没有 content，UI 显示 EmptyCompletion + provider evidence；
- 如果正常完成，最终终态是 Complete，并且有 assistant content_delta。

### 8.3 回归验证

运行：

```bash
cd cozmio
cargo check -p cozmio --lib
cargo check -p cozmio --bin cozmio
powershell -NoProfile -ExecutionPolicy Bypass -File verification/scan_stage1_no_field_protocols.ps1
node --check cozmio/src-tauri/src/components/Chat.js
```

如果实施 touches recall_agent / tool_client / system prompt / model routing，还必须运行 Recall bench skill 对应的统一验证。

## 9. 推荐实施切片

RP-1：后端 runtime event schema 和 Tauri progress bridge。

RP-2：model slot / provider / ChatResponseStatus hook。

RP-3：tool call elapsed_ms / response_bytes event。

RP-4：Chat.js 状态 pill + runtime timeline。

RP-5：静态验证脚本 + flywheel 更新。

RP-6：运行验证记录，确认 UI 能区分 waiting / tool / empty / complete。

## 10. 成功定义

成功不是“有动画”。成功是用户在模型沉默时能回答：

```text
这一轮请求现在停在队列、provider、工具、流式输出、空响应，还是错误层？
```

并且这个答案来自可审计 runtime facts，而不是 UI 猜测。
