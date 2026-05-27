# 代码不许合成语言锚点 fix design

Date: 2026-05-27
Type: Design (落地 anchor spec §5 修复契约)
Status: Drafted, awaiting user accept
Anchors（CI 必过 4 条）:
- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` — 代码不能过滤事实
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` — M1/M2/M3 三层证据
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` — 五层异常透传 + ChatResponseStatus 四态
- `docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md` — 代码不能替模型说话

---

## Overview

## 0. 这份 design 是什么

把 anchor §5 修复契约写成可执行的工程形状。本 design 不重写 anchor §0–§3 的硬约束（那是禁律，已锁），只回答**"形状是什么样、改造路径如何走"**。

下游 plan（`2026-05-27-no-code-synthesized-language-fix-plan.md`）是按本 design 拆 task，不是按 anchor 拆 task。

---

## 1. 当前事实快照（fact snapshot）

> 盘点时间 2026-05-27，对照 anchor §4 锚点条目逐条核实。**62 处违反**：

| 区域 | 违反点编号 | 个数 |
|---|---|---|
| 前端 (Chat.js) | F-01 ~ F-07 + 7 处候选 F-08 | **14 处** |
| 后端 reactor (recall_agent + memory_curator) | B-01(×3 出口) + B-02 + B-03 + B-04(前端复活) + B-05 + B-06 + B-07(×6) | **15 处** |
| 后端 provider | P-01(×8) + P-02(×7) + P-03 + P-04(覆盖型) + P-05(契约) | **17 处** |
| 其他散点 (X-01 ~ X-03) | X-01(×7) + X-02(×5) + X-03(×4) | **16 处** |
| **合计** | — | **62 处** |

完整位置已收录到 `verification/synthesized_language_violations.json`（plan 第 0 个 task 落盘）。本 design §5 / §6 / §7 按区域给出修复策略；不再列单条文件:行号。

最关键 7 个违反点（必须由 plan 第 1–4 个 task 优先消除，否则截图里那一幕会重现）：

1. `provider.rs:192-200` `EmptyCompletion { details: String }` — 合成串源头
2. `reactor.rs:244 / :252 / :256` 把上面那串 `format!("EmptyCompletion: {}", details)` 同时灌进 trace + progress + RecallChatReply.text
3. `reactor.rs:153` `format!("MaxStepsExceeded: 已用满 N 步工具调用预算", MAX_STEPS)`
4. `reactor.rs:204` `format!("TransportError: {}", e)`
5. `reactor.rs:483-493` 测试 `reactor_max_steps_abstain_text_matches_format` 用 assert 把违规钉死
6. `Chat.js:104-119` `reply.text` 在 abstain 路径下被当 final answer 气泡 + "Cozmio" label 渲染
7. `Chat.js:421` 顶级 banner 写死 "调用失败" / "已完成"

---

## Architecture

## 2. 总体架构（raw-passthrough pipeline）

四层 pass-through，没有任何"语义合成层"。

```
┌──────────────────────────────────────────────────────────┐
│ 4. Chat.js（前端）                                       │
│    消费 Vec<RawChunk> → 按 kind 路由到独立渲染器           │
│    chrome = ※/●/⎿/monospace/灰色斜体（静态 UI 字符，§2.2）│
│    内容字符 = RawChunk.raw_bytes 原样贴                    │
└────────────────────┬─────────────────────────────────────┘
                     │ Vec<RawChunk> via tauri 事件
┌────────────────────┴─────────────────────────────────────┐
│ 3. RecallChatReply / RecallProgressEvent（contract）     │
│    Vec<RawChunk> 是唯一的"消息"载体                        │
│    RawChunk 是机械 enum，不含合成 String 字段              │
└────────────────────┬─────────────────────────────────────┘
                     │ provider 输出 + reactor 透传
┌────────────────────┴─────────────────────────────────────┐
│ 2. reactor（recall_agent + memory_curator）              │
│    职责：循环、工具派发、ledger / trace 记录              │
│    禁止：format!() 任何合成串，禁止替 status 编 message    │
└────────────────────┬─────────────────────────────────────┘
                     │ 字面 NDJSON line / SSE line / HTTP body
┌────────────────────┴─────────────────────────────────────┐
│ 1. provider（OllamaChatProvider / OpenAICompatible）     │
│    每条 NDJSON / SSE 原始 line 直接进 cozmio.log INFO     │
│    + 转 RawChunk::ProviderRawLine 上抛                    │
│    错误 = 透传 reqwest::Error 链 + HTTP 状态原文 + body    │
└──────────────────────────────────────────────────────────┘
```

**关键差别**（vs 当前）：
- 当前：provider 把 NDJSON 解析后吐 String 字段堆 → reactor 把字段堆 + 合成短语包成 String → Chat.js 把 String 翻成中文 progress line。
- 改造后：provider 把每行 NDJSON 原始 bytes 直接转 `RawChunk::ProviderRawLine { raw }` 上抛 → reactor 不解析、原样透传到 RecallProgressEvent.chunks → Chat.js 拿到 chunks 就分类型渲染。**模型字段值 = 屏幕字符**，没有任何中间转码。

provider 仍然需要解析 NDJSON 来决定 ChatResponseStatus（spec `2026-05-26-recall-agent-loop-tool-fault-anchor.md` §3 的四态判定不变），但**判定结果不进 String message**——只进 `ChatResponseStatus` enum 自己。message/details 字段被删除。

---

## Data Models

## 3. 数据契约：`RawChunk`

新增 `cozmio/src-tauri/src/recall_agent/raw_chunk.rs`：

```rust
/// 透传管道的唯一消息载体。每条 RawChunk 携带一段"谁写的"被精确锁住的字节。
/// 序列化到 tauri event / cozmio.log 时全部以 #[serde(tag = "kind")] 标记。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RawChunk {
    /// 模型 thinking 字段的一段 raw bytes（来源：NDJSON `message.thinking` / SSE `delta.reasoning_content`）
    ThinkingDelta { raw: String },

    /// 模型 content 字段的一段 raw bytes（来源：NDJSON `message.content` / SSE `delta.content`）
    ContentDelta { raw: String },

    /// 模型字面要求调用的工具。args_json 是模型给的 raw 字符串（不是反序列化后再 to_string 的 round-trip）
    ToolCallStarted {
        name: String,         // 模型字面 function.name
        args_json: String,    // 模型字面 function.arguments（保留原始 JSON 文本）
    },

    /// 工具执行后的字面响应。response_json 是 agent_query_api / curator tool 的 HTTP body 原文
    ToolCallReturned {
        name: String,
        response_json: String, // HTTP body 原始 bytes（已 utf8 校验，>8KB 截断尾部加 marker）
    },

    /// 一行 provider 接收到的原始 NDJSON / SSE line。透传给 UI 是为了 audit；UI 默认折叠（§6 渲染规则）
    ProviderRawLine { raw: String },

    /// provider 流结束。字段值全部来自 NDJSON 最后一行 / SSE 最后 chunk 字面字段
    ProviderEnded {
        finish_reason: String,
        completion_tokens: u32,
        prompt_tokens: u32,
    },

    /// 透传错误。kind 是机械枚举（不携带语义），raw 是 HTTP body / SSE 原始 line / reqwest::Error::to_string()
    Error {
        kind: ErrorKind,
        raw: String,
    },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    HttpStatus,        // raw = "<status_code>\n<body>"
    HttpTransport,     // raw = reqwest::Error::to_string()
    StreamHeartbeat,   // raw = "<elapsed_secs>"
    StreamReadFailed,  // raw = io error 字面
    ParseFailed,       // raw = "<parser>: <err>\n<line>"
    ToolNotInWhitelist,// raw = tool_name
    ToolHttp,          // raw = "<status_code>\n<body>"
    Unknown,           // raw = 上层决定的字面
}
```

### 3.1 不允许出现的字段

下列字段是 anchor §2.1 的禁区，**不存在于 RawChunk**：
- `message: String` / `description: String` / `summary: String` / `status_text: String` / `error_summary: String` / `progress_text: String` / `details: String`
- 任何"翻译表"枚举（中文 enum-to-string 映射器）

### 3.2 字段大小约定

- `ThinkingDelta.raw` / `ContentDelta.raw`：**不限长**（按模型实际 delta 长度）。
- `args_json`：不限长（模型字面）。
- `response_json` / `ProviderRawLine.raw` / `Error.raw`：**8 KB 截断上限**，超长在末尾追加机械 marker：`"…[truncated:<原始长度>]"`。这条是 anchor §5 修复契约 #2 给的硬上限。截断 marker 走 §2.2 边界 #1（机械事实标签）合规。

### 3.3 RawChunk 不携带时间 / step / index

时间 / step / index 都是机械事实，但归属外层 `RecallProgressEvent` 信封。RawChunk 自身只关心"是什么 + 字面是什么"。

```rust
pub struct RecallProgressEvent {
    pub session_id: String,
    pub turn_idx: u32,
    pub step: Option<u32>,
    pub ts_ms: i64,
    pub chunks: Vec<RawChunk>,   // ← 替换原 `data: serde_json::Value`
}

pub struct RecallChatReply {
    pub session_id: String,
    pub turn_idx: u32,
    pub chunks: Vec<RawChunk>,   // ← 替换原 `text: String`
    pub steps_used: u32,
    pub abstained: bool,         // 机械 boolean（不进 UI 文案）
    pub no_evidence_warning: bool,
}
```

---

## Components and Interfaces

## 4. provider 层改造（OllamaChatProvider + OpenAICompatibleProvider）

### 4.1 每行 raw 进 cozmio.log

provider.rs 在 `chat_with_chunks` 内新增 INFO 级日志，覆盖 anchor §5 修复契约 #2：

```rust
log::info!("[recall_agent::provider] raw_chunk_in: {}", clip_8kb(line_str));
```

每条成功的 NDJSON line / SSE data line 必须打一条。8KB 截断同 §3.2。

新增 INFO 级 turn 边界：
- 请求开始：`raw_request_body: {}`（含 messages_len/tools_len/model，HTTP body 头部 8KB）
- 响应头：`raw_response_status: {} headers: {}`
- HTTP 错误：`raw_error_body: {}`（HTTP body 原文 8KB，**不带前缀**）

### 4.2 `format!()` 全删

provider.rs 的 17 处 `format!()` 中英前缀全部删除，改成两种形状之一：

**形状 A（HTTP 错误）**：
```rust
return Err(ChatProviderError::HttpStatus {
    status_code: status.as_u16(),
    body: clip_8kb(&txt),
});
```

**形状 B（reqwest / SSE 异常）**：
```rust
return Err(ChatProviderError::Transport {
    raw: e.to_string(),
});
```

新增 `ChatProviderError` enum 替换原 `Result<_, String>`。reactor 拿到这个 enum 直接转成 `RawChunk::Error { kind, raw }`，不二次合成。

### 4.3 `compute_chat_status` 删除 details 字段

```rust
pub enum ChatResponseStatus {
    Complete,
    ToolCallsRequested,
    LengthLimitReached,
    EmptyCompletion,   // ← 删除 { details: String }
}
```

判定结果是机械 enum；要看上下文事实，去 RawChunk 流里读。**不再生成 "content empty + no tool_calls; thinking=Nch, ..." 这种合成串**。

### 4.4 ChatChunkSink 升级

`ChatChunkSink` trait 现在每条 raw line 都喂一次：

```rust
pub trait ChatChunkSink {
    fn on_raw_line(&mut self, raw: &str);                      // 新增
    fn on_thinking_delta(&mut self, delta: &str);              // 已有
    fn on_content_delta(&mut self, delta: &str);               // 已有
    fn on_tool_call_started(&mut self, name: &str, args_json: &str);   // 新增
    fn on_provider_ended(&mut self, finish_reason: &str, prompt_tokens: u32, completion_tokens: u32);  // 新增
}
```

`NoopChatChunkSink`（curator 用）所有方法都是 no-op，不变。

---

## 5. reactor 层改造（recall_agent + memory_curator）

### 5.1 删合成串

`recall_agent/reactor.rs` 删除：
- `format!("MaxStepsExceeded: 已用满 {} 步工具调用预算", MAX_STEPS)` — `:153`
- `format!("TransportError: {}", e)` — `:204`
- `format!("EmptyCompletion: {}", details)` ×3 — `:244 / :252 / :256`
- 所有合成短语作为 `TraceEvent::Error.message` / `progress.data["message"]` 的来源

### 5.2 新输出契约

`run_react` 不再返回 `ReactorResult { text: String, ... }`；改为：

```rust
pub struct ReactorResult {
    pub chunks: Vec<RawChunk>,   // 完整 turn 的 RawChunk 流（含工具响应、provider raw 行、错误）
    pub abstained: bool,
    pub no_evidence_warning: bool,
    pub steps_used: u32,
}
```

Abstain 时 `chunks` 仍然是这一 turn 真实发生的 RawChunk 流——前端拿到照样渲染原始 thinking + 原始 NDJSON 最后一行（暴露 finish_reason=stop, eval_count=0）+ `RawChunk::Error { kind: HttpStatus, raw: "..." }`。**用户看到的就是 root cause 的字面物证，不是被翻译过的中文短语。**

### 5.3 删除/重写测试

`reactor.rs:483-493` `reactor_max_steps_abstain_text_matches_format` 测试目前用 `assert!(text.contains("MaxStepsExceeded"))` 把违规钉死。改为：
- 断言 `chunks` 里包含 `RawChunk::Error { kind: ErrorKind::Unknown, .. }` 且 `abstained == true`
- **不**断言任何合成串字符串

### 5.4 memory_curator/reactor.rs 改造

USER_TRIGGER prompt body 是 Curator 喂给模型的输入。这部分仍然要由代码组装，但**输入给模型的字符串不属于 anchor §2 禁区**——它走 `ChatMessage.content`，不进入用户视野，不被审计当成模型/工具/agent 输出。

但仍然要做一件事：USER_TRIGGER 里所有 `format!("trace 累计达到 {} tokens", tokens)` 这类**中文人话短语**需要改成机械 JSON-like 表述，原因是 spec §3 第 4 个工程代价：

> "代码合成的人话**让 Curator / 长期记忆吃错事实**——'调用失败'被记进 trace，未来 Recall grep 时把这段假话当历史"

memory_curator USER_TRIGGER 的内容会顺着 trace.jsonl + consumption.jsonl 进 Recall 的 grep_memory，下游 agent 会把这些中文短语当事实读。所以：

```rust
// before
TriggerReason::TraceAccumulated { tokens } => format!("trace 累计达到 {} tokens", tokens)

// after
TriggerReason::TraceAccumulated { tokens } => format!("trigger=trace_accumulated tokens={}", tokens)
```

USER_TRIGGER 整段 prompt 改造方向（具体新模板由 plan 给）：
- 中文人话 → 机械键值对
- "5 步飞轮" 那段中文指令属于 anchor §2.2 边界 #2（静态 UI chrome / 系统给模型的指令文本），保留，不动。
- `commit_msg = format!("curator run {}: ...")` 走 git commit message，按 §2.2 边界 #2 算 chrome，保留。

### 5.5 RecallChatReply / RecallProgressEvent 变形

旧 `RecallChatReply.text: String` 字段**删除**。前端现有 `appendMessage(messages, 'assistant', 'Cozmio', reply.text)` 路径全部走 `reply.chunks`。

旧 `RecallProgressEvent.data: serde_json::Value` 字段**删除**。前端现有 `handleProgress` 路径改成消费 `event.chunks: RawChunk[]`。

---

## 6. Chat.js 前端改造（v3 视觉 + RawChunk 消费）

### 6.1 视觉规则（参考 prototype `turn-claudecode-style-v3.html`）

复刻 [Claude Code Ink fork](https://substack.com/redirect/2482e458-68d8-4828-8ec4-16789be62042) 的视觉。每个 RawChunk kind 对应固定 chrome：

| RawChunk kind | chrome（静态 UI 字符，§2.2 #2） | 内容字符（必须来自 raw bytes） |
|---|---|---|
| `ThinkingDelta` | `※ Thinking…` 起头 + 灰色 italic 体 | `raw` 直接贴 |
| `ContentDelta` | 无 chrome（直接黑字 markdown） | `raw` 直接贴（markdown 渲染） |
| `ToolCallStarted` | `● {name}({args_json})` 一行紫色圆点 + 金色 name | name + args_json 字面 |
| `ToolCallReturned` | `  ⎿  ` 缩进 + 灰色（>8KB 折叠） | response_json 字面 |
| `ProviderRawLine` | 默认折叠 `<details>`，summary "raw line" | raw 字面 |
| `ProviderEnded` | 无 chrome（不渲染——这是机械事实，仅入 cozmio.log） | — |
| `Error` | `● {kind}` 红色圆点 + 8KB 折叠 | raw 字面 |

**chrome 字符表**（plan 起 task 时 freeze）：

```
※   reasoning 标记      U+203B
●   tool/action 标记    U+25CF
⎿   tool result 缩进    U+23BF
↳   removed            （旧版用过，禁止再用）
✓ ✗ ⚠️                 （旧版用过，禁止再用——含语义评价）
```

样式规则（CSS 层；plan 起 task 时给具体类名）：
- 字体：`ui-monospace, SFMono-Regular, Menlo, monospace`
- 行高：1.7
- 主体色：`#2a2a2a`（亮主题）/ `#e5e5e5`（暗主题）
- 灰色 secondary：`#9a9a93`
- thinking 块：italic + 灰色
- tool name：`font-weight: 600` + 金色 `#c89c3f`
- tool args / response：`pre-wrap`，>8KB `<details>` 折叠

### 6.2 删除合成短语（14 处）

按 §1 盘点逐条删除：
- `EMPTY_STATE_TEXT`：保留（属 §2.2 #2 chrome）
- `INPUT_PLACEHOLDER`：保留
- `panel-title`/`btn-primary` 文字：保留
- `'[reactor 返回非结构化结果，这是上游 bug] ' + ...`：删，改为 `RawChunk::Error { kind: Unknown, raw: JSON.stringify(reply) }` 渲染
- `'[abstain 但 text 为空，这是上游 bug]'`：删
- `'[reactor 返回 abstained=false 但 text 为空，这是上游 bug]'`：删
- `'此回答没有引用屏幕证据帧 / 段...'` evidence-warning 气泡：**删除整个气泡概念**。`no_evidence_warning` 是机械 boolean，不进文案；前端可用一个静态 chrome icon（§2.2 #2）展示，但**不**编中文句子。
- `'recall_start_session 返回空 session_id'` 错误前缀：删，throw 原 reqwest error
- `'思考中...'` placeholder：删
- `'调用工具'` / `'参数'` / `'耗时'` / `'调用失败'` / `'已完成'` / `'弃答'` / `'出错'` / `'错误：'`：全删
- `slice(0, 200) + '…'` 参数截断：删（args_json 全显，但有滚动条）
- `'✓ 思考完成 (step ${step}, ${tok}tok)'` 摘要短语：删

### 6.3 progress turn 容器形状

```html
<div class="chat-progress-turn">
  <div class="chat-msg-label">Cozmio</div>
  <div class="chat-progress-stream">
    <!-- RawChunk 按到达顺序追加，每个 kind 一个独立块 -->
  </div>
</div>
```

不再有 `chat-progress-status` 顶部 banner。turn 完成后**不**写"已完成"或"调用失败"——状态由内容自然呈现（最后一个 chunk 是 Error 还是 ContentDelta，用户一眼看得出来）。

### 6.4 streaming：单 RawChunk 多个 delta

ThinkingDelta / ContentDelta 是 token-by-token 流式的，前端按 step + chunk_kind 合并到同一个 `<span>` 增量追加（沿用现 `chat-progress-chunk` 思路），但**chrome 一次画完，内容字符流式追加**。

---

## Error Handling

## 7. cozmio.log 改造

锚点 §5 修复契约 #2：

| log 行 | 触发点 | 大小约束 |
|---|---|---|
| `INFO  raw_request_body: <json>` | provider 发 HTTP 之前 | 8KB 截断 |
| `INFO  raw_response_status: <code> headers: <map>` | provider 收到 HTTP 响应头 | 完整 |
| `INFO  raw_chunk_in: <line>` | provider 每条 NDJSON / SSE line | 8KB 截断（每行单独一条） |
| `INFO  raw_tool_call: name=<name> args=<json>` | reactor 即将派发工具时 | 8KB |
| `INFO  raw_tool_response: name=<name> ok=<bool> body=<json>` | tool_client 拿到响应后 | 8KB |
| `WARN  raw_error_body: kind=<ErrorKind> body=<raw>` | provider / reactor / tool_client 任一层异常 | 8KB |

不允许中文/英文短语作为前缀。所有内容字段是机械 key=value（§2.2 #1）。

---

## Correctness Properties

### Property 1: 屏幕字符可指认

**Validates: Requirements anchor §2.1, §2.3**

任何被 RecallProgressEvent / RecallChatReply 投递到 Chat.js 的字符，要么属于 `RawChunk` 内部的 `raw` 字段（来自模型/工具/HTTP 字面字节），要么属于 anchor §2.2 三类允许 chrome 之一。`scan_no_synthesized_language.ps1` 是这条性质的机器化判定器。

### Property 2: ChatResponseStatus 不携带文本

**Validates: Requirements anchor §2.1 #3, recall-agent-loop-tool-fault-anchor §3**

`ChatResponseStatus` 仅四个机械变体（Complete / ToolCallsRequested / LengthLimitReached / EmptyCompletion），每个变体的负载只能是机械事实字段（u32 计数、enum）。**不允许 String 描述字段**。

### Property 3: 错误透传单调

**Validates: Requirements anchor §2.1 #4, recall-agent-loop-tool-fault-anchor §5（五层异常透传）**

provider 抛 `ChatProviderError::HttpStatus { status_code, body }` → reactor 不重新打包 `format!()`，直接转 `RawChunk::Error { kind: HttpStatus, raw }`。raw 字段从 provider 到 Chat.js **零字节修改**。

### Property 4: cozmio.log 是事实层

**Validates: Requirements anchor §5 修复契约 #2**

每条 `raw_chunk_in:` 日志的 raw 字段必须是 provider 收到的字面 NDJSON / SSE line（utf8 校验后），不允许 `format!()` 包装。审计员只读 cozmio.log 就能复现 UI 上看到的所有内容。

## 8. CI 静态扫描脚本（scan_no_synthesized_language.ps1）

锚点 §5 修复契约 #6。新增 `verification/scan_no_synthesized_language.ps1`：

### 8.1 扫描规则

**规则 R1（后端 Rust）**：
- 文件 glob：`cozmio/src-tauri/src/recall_agent/**/*.rs`、`cozmio/src-tauri/src/memory_curator/**/*.rs`
- 禁止 pattern（regex）：
  - `format!\("[^"]*[\u4e00-\u9fff]+[^"]*"` — 中文短语 format!
  - `format!\("[^"]*\b(failed|error|out|empty|completion|stuck|reached|exceeded)\b[^"]*: \{\}"` — 英文人话短语 + `: {}`
  - `format!\("[^"]*: \{\}"` 在以下函数体内：`run_react` / `run_loop_inner` / `chat_with_chunks` / `health_check` / `compute_chat_status` / `call`（这些是已知的"消息流出口"路径，整段函数体禁合成）
  - 字面字符串包含：`"调用失败" "思考完成" "model 出错" "TransportError:" "EmptyCompletion:" "MaxStepsExceeded:" "已用满" "已完成" "弃答"`

**规则 R2（前端 JS）**：
- 文件 glob：`cozmio/src-tauri/src/components/Chat.js`
- 禁止 pattern：字面字符串包含上面任一中文短语 + `'调用'` `'思考'` `'失败'` `'出错'` `'完成'` `'弃答'` `'参数'` `'耗时'` `'错误：'`
- 例外：白名单外的命中红色失败

### 8.2 白名单文件

`verification/synthesized_language_whitelist.txt`，每行 `<file>:<line>:<reason>`：

```
cozmio/src-tauri/src/recall_agent/session.rs:275:warmup info log, anchor §2.2 #2
cozmio/src-tauri/src/components/Chat.js:19:EMPTY_STATE_TEXT static chrome, anchor §2.2 #2
cozmio/src-tauri/src/components/Chat.js:20:INPUT_PLACEHOLDER static chrome, anchor §2.2 #2
... （由 plan task #N 落地完整列表）
```

新增条目必须有 `reason`，且对应 PR 在描述里复述 reason。anchor §7 锁了"PR 增加白名单条目必须用户单独 approve"。

### 8.3 集成方式

- 本地：`pwsh verification/scan_no_synthesized_language.ps1` 红了直接退码 1
- CI：在 GitHub Actions `deploy-web.yml` 之外新增一个 lint job（plan 给）
- 与现有 4 条 anchor scan 并列；anchor §6 给的 4-anchor 矩阵从今往后 verification 段必过

---

## Testing Strategy

## 9. 测试与验证

### 9.1 单元测试改写

| 旧测试 | 改后 |
|---|---|
| `reactor_max_steps_abstain_text_matches_format` | `reactor_max_steps_emits_error_chunk_and_abstain_flag` |
| `reactor_empty_completion_text_matches_format` | `reactor_empty_completion_emits_error_chunk` |
| `provider_health_check_returns_friendly_message` | `provider_health_check_returns_raw_error_kind` |

新测试断言形状：`assert!(matches!(chunks.last(), Some(RawChunk::Error { kind: ErrorKind::HttpStatus, .. })))`，**禁止**断言字面字符串内容。

### 9.2 e2e 验证脚本

新增 `verification/passthrough_e2e.ps1`：
1. 启动 cozmio 主进程
2. 通过 tauri command 调 `recall_send_message` 一次问题
3. 收所有 `recall_progress:<sid>` 事件，统计 `chunks` 长度 + kind 分布
4. 断言：至少出现 1 条 `ThinkingDelta`、1 条 `ToolCallStarted`、1 条 `ToolCallReturned`、1 条 `ProviderEnded`
5. 断言：cozmio.log 同 turn 时段含至少 N 条 `raw_chunk_in:` 行
6. 断言：`reply.chunks` 任一元素的 raw 字段不含中文短语 / 不含 "EmptyCompletion:" / 不含 "TransportError:" / 不含 "调用失败"

### 9.3 M1/M2/M3 三层证据（mainline-wiring anchor）

| 层 | 证据 |
|---|---|
| M1 | master 含至少 5 个 commit（前端 1 + 后端 provider 1 + reactor 1 + curator 1 + CI 脚本 1） |
| M2 | main.rs 不变（本次不引入新 setup spawn）；改动落在已 spawn 的 recall_agent 路径 |
| M3 | cozmio.log 跑一次 chat 后含 `raw_chunk_in:` × N 条；UI 截图相比触发截图（spec §1）变化明显 |

---

## 10. 范围 & 范围外

### 10.1 In scope

- anchor §4 全部 LANG-F-01 ~ LANG-X-03 锚点条目修复
- 盘点新增的 7 处候选 LANG-F-08 / LANG-P-05 修复
- RawChunk 数据契约 + RecallChatReply / RecallProgressEvent 变形
- provider raw line cozmio.log
- Chat.js v3 视觉
- CI 扫描脚本 + 白名单
- memory_curator USER_TRIGGER 中文 → 机械键值对
- 测试改写 + e2e 脚本

### 10.2 Out of scope

- agent_query_api 服务端响应格式（HTTP body 现状已是 raw JSON，不动）
- 多 turn 历史压缩 / context_editing（不在本 plan）
- 入口层"恢复现场"卡片（AGENTS.md "未来阶段"，不动）
- chat 多 executor 派发（同上）
- desktop UI 暗色 / 亮色主题切换（chrome 字符不变，只 CSS 调色，可放后续 plan）
- mobile 适配
- 国际化（i18n）—— anchor §2.2 #2 chrome 字符目前是中文 / 拉丁混合，i18n 单独 spec
- 已 abstain 的 turn 重试 retry policy（anchor 26-05 禁 retry，不变）

---

## 11. 实施顺序（plan 拆 task 的方向，不是 task 列表）

plan 第 0 个 task：盘点结果落盘到 `verification/synthesized_language_violations.json`，作为后续每个修复 task 的输入清单。

之后**可并行**的两条线（最终一起跑 e2e）：

**线 A（数据契约 + 后端透传）**：
1. 新建 `raw_chunk.rs` + `RawChunk` / `ErrorKind` enum
2. 改 `provider.rs` 的 `ChatProviderError` enum + 删 `format!()` 17 处 + 加 `raw_chunk_in:` log
3. 改 `compute_chat_status` 删 `details` 字段
4. 改 `ChatChunkSink` trait + Ollama / OpenAI 两实现
5. 改 `reactor.rs` 删合成串 5 处 + 改 `ReactorResult` 形状 + emit RawChunk 流
6. 改 `commands.rs` 的 `RecallChatReply` 形状 + 删 `text` 字段
7. 改 `memory_curator/reactor.rs` 中文 → 机械键值对 6 处
8. 改 / 重写测试 ×3

**线 B（前端 UI）**：
1. 写 v3 视觉 CSS + chrome 字符表
2. 改 `Chat.js` 删合成短语 14 处
3. 改 `handleProgress` 消费 RawChunk
4. 改 `appendMessage` final answer 路径消费 `reply.chunks`
5. 删除 `chat-progress-status` 顶部 banner

**线 C（CI + e2e + 文档）**：
1. 写 `scan_no_synthesized_language.ps1`
2. 写白名单 `synthesized_language_whitelist.txt`
3. 写 `passthrough_e2e.ps1`
4. 跑 e2e + 拍 UI 截图与 spec §1 触发截图对比，落 `verification/last_result.json`
5. 更新 `feature_list.json`
6. 更新 `claude-progress.txt`
7. AGENTS.md 加 anchor 引用（如未加）

线 A 完成后线 B 才能消费 RawChunk；线 C 在线 A+B 完成后跑 e2e。

---

## 12. 一句话标准（继承 anchor §10）

> 改完之后跑一次 chat，问"你还记得我们之前看过什么"。屏幕上 0 个字符是代码合成的人话；如果模型回答失败，用户看到的是 NDJSON 最后一行原文（暴露 `eval_count:0`），不是"调用失败"四个字。
