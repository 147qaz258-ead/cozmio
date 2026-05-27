# 代码不许合成语言修复计划

Date: 2026-05-27
Status: **Drafted**, awaiting user accept
Type: 多文件协议层 + UI + CI 重构（前后端一起改一起测）
Tier: 2（锁定计划）

## Anchor（CI 必过 4 条）

- `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` — 代码不能过滤事实
- `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` — M1/M2/M3 三层证据
- `docs/superpowers/specs/2026-05-26-recall-agent-loop-tool-fault-anchor.md` — 五层异常透传 + ChatResponseStatus 四态
- `docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md` — 代码不能替模型说话

## Design

`docs/superpowers/specs/2026-05-27-no-code-synthesized-language-fix-design.md`（已落盘）

## 真问题

用户截图（2026-05-27 00:34）：6 行屏幕全是代码合成的中文短语 + 一串 `EmptyCompletion: ...` 当 final answer。模型真正输出的 thinking 原文 / 工具 raw response / NDJSON 最后一行（含 `eval_count:0`） **0 像素 UI 显示 + 0 行 cozmio.log 覆盖**。

代码替模型说话 → 用户看不到 root cause → 信任崩塌。

盘点 **62 处违反**：前端 14 / 后端 reactor 15 / provider 17 / 散点 16。完整位置表落在 `verification/synthesized_language_violations.json`（已先于本 plan 落盘）。

## 决策

走 design §2 的 raw-passthrough 4 层管道：

1. **新建 `RawChunk` enum**（design §3） — 6 个变体 + ErrorKind 8 态，是协议层唯一"消息"载体
2. **provider** 删 17 处 `format!()` + 加 `raw_chunk_in:` INFO 日志 + `compute_chat_status` 删 details
3. **reactor** 删 5 处合成串 + `ReactorResult.text: String` → `chunks: Vec<RawChunk>`
4. **memory_curator** USER_TRIGGER 中文人话 → 机械键值对（防 trace 污染）
5. **Chat.js** v3 视觉（`※/●/⎿` chrome）+ 删 14 处合成短语 + 消费 `Vec<RawChunk>`
6. **CI 静态扫描** `scan_no_synthesized_language.ps1` + 白名单
7. **e2e 验证** `passthrough_e2e.ps1` + flywheel 同步

前后端一起改，一起跑 cargo build + e2e。**不拆 plan**。

## Flywheel Bootstrap

- `claude-progress.txt`: 已存在（最新 focus = mainline wiring fixes runtime collection）
- `feature_list.json`: 已存在（current_task_id = MAINLINE-WIRING-FIXES-2026-05-26）
- `verification/last_result.json`: 已存在（status = pass_static_runtime_pending）
- 本 plan 落地后这三件全部更新，新 current_task_id = `NO-CODE-SYNTHESIZED-LANGUAGE-FIX-2026-05-27`

## 范围内 / 范围外

见 design §10。**唯一额外**：plan 第 0 步先把违反点 JSON 落盘（已先做）。


## Current Truth（写 plan 时仓库的真实状态）

| 维度 | 当前值 |
|---|---|
| 前端 Chat 实现唯一文件 | `cozmio/src-tauri/src/components/Chat.js`（web/src/ 下无 Chat 组件） |
| `RecallChatReply` 形状 | `{ text: String, abstained: bool, no_evidence_warning: bool, steps_used: u32 }` — `commands.rs:18-23` |
| `RecallProgressEvent` 形状 | `{ kind: &'static str, step: Option<u32>, ts_ms: i64, data: serde_json::Value }` — `reactor.rs:42-50` |
| `ChatResponseStatus` 形状 | 4 态 enum，其中 `EmptyCompletion { details: String }` 携带合成英文人话 — `provider.rs:108-126` |
| `ChatResponse` 形状 | String 字段堆（`content / finish_reason / thinking / raw_content`） — `provider.rs:128-156` |
| `ChatProvider::chat_with_chunks` 返回 | `Result<ChatResponse, String>` — `String` 错误是 `format!()` 拼好的合成串 |
| provider raw line 入 cozmio.log | **完全没有**。仅 utf8/parse 失败时 `log::warn!` 200 字符截断（grep 证据：`log::(info|debug|trace)!.*line_str` → No matches） |
| reactor `format!()` 合成出口数 | 5 处（`reactor.rs:153 / :204 / :244 / :252 / :256`） |
| memory_curator USER_TRIGGER 中文短语数 | 6 大段（`reactor.rs:529 / :566-575 / :586 / :594-596 / :611-625` + tool whitelist err `:316-319`） |
| 测试反向钉死违规 | `reactor.rs:483-493` `reactor_max_steps_abstain_text_matches_format` 用 assert 把 LANG-B-02 中文短语锁住 |
| 现有 CI scan ps1 | `scan_no_hamming_threshold.ps1` / `scan_curator_provider_trait.ps1` / `scan_recall_agent_forbidden.ps1` / `scan_legacy_triggers.ps1` 等。**无** `scan_no_synthesized_language.ps1` |
| 现有 e2e 框架 | `verification/e2e/`（chat_with_real_ollama 已有；passthrough_e2e 没有） |
| 关联开放分支 | master `6c38ca43` 之后干净；本 plan 改动应直接接在 master 上滚 |

## 数据流追踪（Key Path Tracing）

**当前**（合成串污染路径）：
```
ollama /api/chat NDJSON line
  ↓ provider.chat_with_chunks 解析为 ChatResponse { content, thinking, ... } (String 字段堆)
  ↓ status = EmptyCompletion { details: format!("content empty + ...") }   ← LANG-P-03 合成
  ↓ reactor.run_react match status
  ↓ format!("EmptyCompletion: {}", details) ×3                              ← LANG-B-01 合成
  ↓ TraceEvent::Error { message: <合成串> }                                  ← LANG-X-03 落 trace
  ↓ RecallProgressEvent { kind: "error", data: { message: <合成串> } }      ← 进 progress
  ↓ ReactorResult { text: <合成串>, abstained: true }                        ← 进 RecallChatReply
  ↓ Chat.js handleProgress: "✗ {layer} 出错：{msg}"                          ← LANG-F-04 中文叠加
  ↓ Chat.js appendMessage(messages, 'error', 'Cozmio', reply.text)          ← LANG-F-05 当 final answer
  ↓ Chat.js finalizeProgressTurn: status.textContent = '调用失败'            ← LANG-F-06 红 banner
```

**改造后**（raw-passthrough 路径）：
```
ollama /api/chat NDJSON line  (raw bytes)
  ↓ provider.chat_with_chunks 收 line：
      • log::info! "raw_chunk_in: {}" (clip 8KB)                            ← cozmio.log 事实层
      • sink.on_raw_line(line)                                              ← 透传给 reactor
      • 解析 line 仅为决定 ChatResponseStatus（机械 enum）+ 累积 thinking/content/tool_calls deltas
  ↓ ChatResponseStatus = EmptyCompletion （无 details 字段）
  ↓ ChatProviderError::HttpStatus { status_code, body } 或透传 reqwest::Error
  ↓ reactor 不重新打包，直接转 RawChunk::Error { kind, raw }
  ↓ ReactorResult { chunks: Vec<RawChunk>, abstained, ... }
  ↓ RecallChatReply { chunks: Vec<RawChunk>, ... }
  ↓ Chat.js 按 chunk.kind 分流渲染：
      • ThinkingDelta → ※ Thinking… + 灰色 italic + raw 直接贴
      • ToolCallStarted → ● {name}({args_json})  ← 模型字面
      • ToolCallReturned → ⎿ + response_json 字面（>8KB 折叠）
      • ProviderRawLine → <details> 折叠
      • Error → ● 红色 + raw 字面
  ↓ 屏幕上每个字符要么是 raw bytes 要么是 §2.2 #2 chrome（※/●/⎿/CSS）
```

## RP 列表（实施单元）

13 个 RP，串行依赖图：

```
RP-0  违反点 JSON 已落盘（前置条件，已先于 plan 完成）
  │
RP-1  raw_chunk.rs 新模块（数据契约）
  │
RP-2  ChatProviderError + ChatChunkSink 升级（provider 协议）
  │
  ├──> RP-3  Ollama provider format!() 全删 + raw_chunk_in: log
  ├──> RP-4  OpenAI-compatible provider 同改造
  └──> RP-5  compute_chat_status 删 details
            │
RP-6  reactor 删合成串 + ReactorResult.chunks（recall_agent）
  │
RP-7  RecallChatReply / RecallProgressEvent 形状变形（commands + tauri event）
  │
RP-8  memory_curator USER_TRIGGER 中文 → 机械键值对
  │
RP-9  Chat.js v3 视觉 + 删 14 处合成短语 + 消费 RawChunk
  │
RP-10 测试改写（删合成串 assert，改 RawChunk 形状断言）
  │
RP-11 scan_no_synthesized_language.ps1 + 白名单（CI）
  │
RP-12 passthrough_e2e.ps1 + 跑一次 chat 收 cozmio.log + UI 截图
  │
RP-13 Flywheel 同步（feature_list.json + last_result.json + claude-progress.txt + AGENTS.md anchor 引用）
```

并行可能性：RP-3 / RP-4 / RP-5 在 RP-2 完成后可并行；RP-6 等三者全部完成；RP-7 等 RP-6；RP-9 必须等 RP-7（前端依赖后端 RawChunk 落盘）。RP-8 与 RP-1~7 主线无强耦合，可在 RP-1 完成后任何时刻并行做。

## RP-0：违反点 JSON 落盘

**Status**: ✅ DONE — `verification/synthesized_language_violations.json` 已先于 plan 落盘，包含 62 处违反的精确文件:行号 + 现有代码片段 + 一句话 reason。下游每个 RP 直接消费此 JSON 决定 file:line target。

## RP-1：raw_chunk.rs 新模块

### Goal

新建 `cozmio/src-tauri/src/recall_agent/raw_chunk.rs`，定义 `RawChunk` enum + `ErrorKind` enum + `clip_8kb` helper。本 RP 只新增模块、不改任何现有调用方。

### Files

- 新增：`cozmio/src-tauri/src/recall_agent/raw_chunk.rs`
- 修改：`cozmio/src-tauri/src/recall_agent/mod.rs`（加 `pub mod raw_chunk;`）

### Implementation Shape

```rust
// raw_chunk.rs
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum RawChunk {
    ThinkingDelta { raw: String },
    ContentDelta { raw: String },
    ToolCallStarted { name: String, args_json: String },
    ToolCallReturned { name: String, response_json: String },
    ProviderRawLine { raw: String },
    ProviderEnded { finish_reason: String, completion_tokens: u32, prompt_tokens: u32 },
    Error { kind: ErrorKind, raw: String },
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    HttpStatus,
    HttpTransport,
    StreamHeartbeat,
    StreamReadFailed,
    ParseFailed,
    ToolNotInWhitelist,
    ToolHttp,
    Unknown,
}

/// 截断 UTF-8 字符串到 8KB 字节，超长时在末尾追加机械 marker。
pub const CLIP_LIMIT: usize = 8 * 1024;

pub fn clip_8kb(s: &str) -> String {
    if s.len() <= CLIP_LIMIT {
        return s.to_string();
    }
    // 找一个 UTF-8 边界（不能切断 multi-byte char）
    let mut end = CLIP_LIMIT;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    let total_len = s.len();
    format!("{}…[truncated:{}]", &s[..end], total_len)
}

#[cfg(test)]
mod tests { /* 5 个：empty / under_limit / over_limit / over_limit_at_utf8_boundary / serde_round_trip */ }
```

### Verification

- `cargo check -p cozmio --lib` PASS
- `cargo test -p cozmio --lib raw_chunk` PASS（5 个单测）

### Risk → Detection

| 风险 | 检测 |
|---|---|
| `is_char_boundary` 漏掉边界 → panic | 单测 `over_limit_at_utf8_boundary` 用中文字符跨 8KB 边界 |
| serde tag 名漂移 → 前端解析失败 | 单测 `serde_round_trip` 比对 `serde_json::to_string` 输出固定字符串 |


## RP-2：ChatProviderError + ChatChunkSink 升级

### Goal

引入 `ChatProviderError` enum 替换 provider 层 `Result<_, String>`；扩展 `ChatChunkSink` trait 加 4 个新回调（raw_line / tool_call_started / provider_ended / error）。本 RP 改 trait 定义 + `NoopChatChunkSink` 加空实现，**不改 OllamaChatProvider / OpenAIChatProvider 的现有实现** —— 它们在 RP-3 / RP-4 单独改。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/provider.rs`（仅 trait + Noop 部分）

### Implementation Shape

```rust
// provider.rs

#[derive(Debug)]
pub enum ChatProviderError {
    /// 4xx/5xx HTTP 响应。raw 字段是 body 原文（已 clip_8kb）
    HttpStatus { status_code: u16, body: String },
    /// reqwest 传输层错误（DNS / TCP / TLS / 超时等）。raw = e.to_string()
    Transport { raw: String },
    /// SSE / NDJSON 流断流 / 心跳超时。raw = "<elapsed_secs>"
    StreamHeartbeat { raw: String },
    /// SSE / NDJSON 流读失败。raw = io error 字面
    StreamReadFailed { raw: String },
    /// model_call_coordinator join failed。raw = e.to_string()
    Coordinator { raw: String },
    /// 配置层：未知 provider_type 等。raw = 字面
    Config { raw: String },
}

impl ChatProviderError {
    /// 转 RawChunk::Error（reactor 用）
    pub fn to_raw_chunk(&self) -> RawChunk {
        let (kind, raw) = match self {
            Self::HttpStatus { status_code, body } => {
                (ErrorKind::HttpStatus, format!("{}\n{}", status_code, body))
            }
            Self::Transport { raw } => (ErrorKind::HttpTransport, raw.clone()),
            Self::StreamHeartbeat { raw } => (ErrorKind::StreamHeartbeat, raw.clone()),
            Self::StreamReadFailed { raw } => (ErrorKind::StreamReadFailed, raw.clone()),
            Self::Coordinator { raw } => (ErrorKind::Unknown, raw.clone()),
            Self::Config { raw } => (ErrorKind::Unknown, raw.clone()),
        };
        RawChunk::Error { kind, raw: clip_8kb(&raw) }
    }
}

#[async_trait]
pub trait ChatProvider: Send + Sync {
    async fn health_check(&self) -> Result<(), ChatProviderError>;
    async fn chat_with_chunks(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
        sink: &mut dyn ChatChunkSink,
    ) -> Result<ChatResponse, ChatProviderError>;
}

pub trait ChatChunkSink {
    fn on_raw_line(&mut self, raw: &str);                                   // 新增
    fn on_thinking_delta(&mut self, delta: &str);                           // 已有
    fn on_content_delta(&mut self, delta: &str);                            // 已有
    fn on_tool_call_started(&mut self, name: &str, args_json: &str);        // 新增
    fn on_provider_ended(&mut self, finish_reason: &str, prompt_tokens: u32, completion_tokens: u32);  // 新增
}

pub struct NoopChatChunkSink;

impl ChatChunkSink for NoopChatChunkSink {
    fn on_raw_line(&mut self, _: &str) {}
    fn on_thinking_delta(&mut self, _: &str) {}
    fn on_content_delta(&mut self, _: &str) {}
    fn on_tool_call_started(&mut self, _: &str, _: &str) {}
    fn on_provider_ended(&mut self, _: &str, _: u32, _: u32) {}
}
```

注意：`ChatProvider::chat_with_chunks` 返回签名从 `Result<_, String>` → `Result<_, ChatProviderError>`。**这会让所有调用方报错**（reactor / curator），由 RP-6 / RP-8 在自己的 RP 内修复。本 RP 提交时主线编译会红，**这是计划内的中间态**，必须在 RP-3..RP-8 完成后整段 push 主线（plan §"M1 commit 边界"）。

### Verification

- `cargo check -p cozmio --lib` 这步**会失败**，是预期。verification 在 RP-6 + RP-7 完成后再做。
- 单测 `chat_provider_error_to_raw_chunk_round_trip` PASS（独立测，不依赖 lib 编译）

### Risk → Detection

| 风险 | 检测 |
|---|---|
| trait 改签名 → 第三方 impl 编译失败 | 仓库内只有 OllamaChatProvider / OpenAICompatibleProvider 两实现，由 RP-3/4 一起改 |
| middle commit 主线红 | RP-2 不单独 commit；与 RP-3..RP-7 合成一个 commit `feat(recall_agent): raw passthrough pipeline` |

## RP-3：OllamaChatProvider 改造

### Goal

删 `OllamaChatProvider` 的 8 处 `format!()` 合成（LANG-P-01-1 ~ -8）；每行 NDJSON 进 cozmio.log INFO + 喂给 sink；HTTP 错误透传 status + body。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/provider.rs`（OllamaChatProvider impl 块）

### Current Truth → Target

| 行 | before | after |
|---|---|---|
| `:336` | `Err(format!("unknown provider_type: {}", other))` | `Err(ChatProviderError::Config { raw: format!("provider_type={}", other) })` |
| `:420` | `.map_err(|e| format!("Ollama not reachable: {}", e))?` | `.map_err(|e| ChatProviderError::Transport { raw: e.to_string() })?` |
| `:423` | `Err(format!("Ollama health check returned {}", status))` | `Err(ChatProviderError::HttpStatus { status_code: status.as_u16(), body: clip_8kb(&resp.text().await.unwrap_or_default()) })` |
| `:457` | `format!("model coordinator join failed: {}", e)` | `ChatProviderError::Coordinator { raw: e.to_string() }` |
| `:512` | `format!("ollama chat request failed: {}", e)` | `ChatProviderError::Transport { raw: e.to_string() }` |
| `:523` | `Err(format!("ollama /api/chat error {}: {}", status, txt))` | `Err(ChatProviderError::HttpStatus { status_code: status.as_u16(), body: clip_8kb(&txt) })` |
| `:557-561` | `format!("ollama chat stream stalled: ...")` | `ChatProviderError::StreamHeartbeat { raw: HEARTBEAT_TIMEOUT.as_secs().to_string() }` |
| `:568` | `format!("ollama chat stream read failed: {}", e)` | `ChatProviderError::StreamReadFailed { raw: e.to_string() }` |

新增（每行 NDJSON 后立刻打 log + 喂 sink）：
```rust
// drain 出 line_str 之后，parse 之前
log::info!("[recall_agent::provider] raw_chunk_in: {}", clip_8kb(line_str));
sink.on_raw_line(line_str);
```

新增（HTTP 请求开始前）：
```rust
log::info!(
    "[recall_agent::provider] raw_request_body: model={} messages_len={} tools_len={} body={}",
    self.model, messages.len(), tools.len(),
    clip_8kb(&serde_json::to_string(&req).unwrap_or_default())
);
```

新增（HTTP 错误时）：
```rust
log::warn!("[recall_agent::provider] raw_error_body: kind=http_status status={} body={}", status.as_u16(), clip_8kb(&txt));
```

新增（解析到 tool_call delta 时）：
```rust
sink.on_tool_call_started(&name, &args_raw_json);
```
注意：args_raw_json 必须是 NDJSON 中 `tool_calls[i].function.arguments` 字段的**原始字符串**（不是反序列化再 to_string round-trip）。需要在 OllamaChatStreamChunk 解析时保留 raw 文本——见 §Edge Cases。

新增（NDJSON 最后一行 `done=true` 时）：
```rust
sink.on_provider_ended(&finish_reason, prompt_tokens, completion_tokens);
```

### Edge Cases

- **args_json raw 保留**：`OllamaChatStreamChunk` 当前用 `serde_json::Value` 解析 `tool_calls[i].function.arguments`，会丢字段顺序和 raw 文本。改为先用 `serde_json::value::RawValue` 接收，再 `as_ref()` 拿 raw bytes。如果嫌改动大，退化方案：`serde_json::to_string(&args_value)` 接受 round-trip 损失（字段顺序可能变），但 anchor §2.1 #5 要求 raw — 必须用 RawValue 路径。
- **HTTP body utf8 失败**：保留现有 `unwrap_or_default()` 行为，body 字段为空字符串。clip_8kb("") = ""，无副作用。
- **ChatResponse.content 仍是 String**：本 RP **不**改 ChatResponse 形状（design §3.5 说 ChatResponse 是 Provider 内部 aggregate，不是协议层载体）。reactor 不再消费 content/thinking 字段当 final answer，转而消费 chunks 流。

### Verification

- `cargo check -p cozmio --lib` 仍会失败（reactor 端没改），这是预期
- 单测 `ollama_provider_emits_raw_lines_to_sink`：mock HTTP server 返回 3 条 NDJSON，断言 sink 收到 3 次 on_raw_line，内容字面完全相等
- 单测 `ollama_provider_http_500_returns_http_status_error`：mock 返回 500，断言 Err = `HttpStatus { status_code: 500, body: ... }`，body 包含 mock 返回的字面字符串

### Risk → Detection

| 风险 | 检测 |
|---|---|
| RawValue 改造大，可能漏 num_predict 字段 | OllamaChatStreamChunk 全字段编译检查 + serde 测试 round-trip |
| log line 暴露 API key | `raw_request_body` 不写 Authorization header；HTTP body 本身不含 key |
| log line 太大刷爆 cozmio.log | clip_8kb 上限保证每行 ≤ 8 KB |

## RP-4：OpenAICompatibleProvider 改造

### Goal

LANG-P-02-1 ~ -7（7 处 `format!()`）同 RP-3 形状删除 + 加 raw line log + sink 透传。SSE 协议特殊处理：`data: ` 前缀剥掉之后再喂 sink。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/provider.rs`（OpenAICompatibleProvider impl 块）

### Implementation Shape

同 RP-3 表格逐行替换。差别：
- SSE 流的 raw line 是 `data: <json>` 形态，喂 sink 前剥掉 `data: ` 前缀（保留 raw json 部分）
- `[DONE]` sentinel line 不喂 sink，但 log::info! 保留以便审计
- `compute_chat_status` 调用点不变（同一函数被两个 provider 复用）

### Verification

- 单测 `openai_compat_provider_emits_raw_lines_to_sink`：mock SSE server 返回 `data: {...}\n\n`，断言 sink 收到 raw json（无 `data: ` 前缀）
- 单测 `openai_compat_provider_http_429_returns_http_status_error`

## RP-5：compute_chat_status 删 details

### Goal

LANG-P-03。`ChatResponseStatus::EmptyCompletion { details: String }` → `ChatResponseStatus::EmptyCompletion`（unit variant）。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/provider.rs`（lines 108-126 enum 定义 + lines 192-200 compute 函数）
- 修改：所有 match 分支（`reactor.rs:225-260` 一处即可，因为 details 只在 reactor 用）

### Implementation Shape

```rust
// before
pub enum ChatResponseStatus {
    Complete,
    ToolCallsRequested,
    LengthLimitReached,
    EmptyCompletion { details: String },
}

// after
pub enum ChatResponseStatus {
    Complete,
    ToolCallsRequested,
    LengthLimitReached,
    EmptyCompletion,
}

// compute_chat_status 删 4 行 format!
pub(crate) fn compute_chat_status(
    tool_calls: &[ToolCallRequest],
    finish_reason: &str,
    _completion_tokens: u32,  // 参数保留以免改签名，但不用
    content: &str,
    _thinking: &str,
) -> ChatResponseStatus {
    if !tool_calls.is_empty() { return ChatResponseStatus::ToolCallsRequested; }
    if finish_reason == "length" { return ChatResponseStatus::LengthLimitReached; }
    if content.trim().is_empty() { return ChatResponseStatus::EmptyCompletion; }
    ChatResponseStatus::Complete
}
```

reactor.rs match 分支由 RP-6 一并改。

### Verification

- 单测 `compute_chat_status_*`（已有测）：删除断言 `details == "..."` 部分，保留 status 枚举判定


## RP-6：reactor 删合成串 + ReactorResult.chunks

### Goal

删 LANG-B-01 / LANG-B-02 / LANG-B-03（`reactor.rs:153 / :204 / :244 / :252 / :256` 共 5 处 `format!()`）；改 `ReactorResult.text: String` → `chunks: Vec<RawChunk>`；`run_react` 内 emit RawChunk 流到一个新的 turn-scoped buffer。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/reactor.rs`
- 修改：`cozmio/src-tauri/src/recall_agent/session.rs`（`RecallSession::send` 返回类型）

### Implementation Shape

```rust
// reactor.rs

pub struct ReactorResult {
    pub chunks: Vec<RawChunk>,        // 替换 text: String
    pub abstained: bool,
    pub no_evidence_warning: bool,
    pub steps_used: u32,
}

// 新增：reactor 自己的 sink，把 provider 喂的事件累积到 buffer
struct RecallStreamSink<'a> {
    progress: &'a dyn ProgressSink,
    step: u32,
    chunks: &'a mut Vec<RawChunk>,
}

impl<'a> ChatChunkSink for RecallStreamSink<'a> {
    fn on_raw_line(&mut self, raw: &str) {
        self.chunks.push(RawChunk::ProviderRawLine { raw: clip_8kb(raw) });
        self.progress.emit_chunks(&[self.chunks.last().unwrap().clone()]);
    }
    fn on_thinking_delta(&mut self, delta: &str) {
        self.chunks.push(RawChunk::ThinkingDelta { raw: delta.to_string() });
        self.progress.emit_chunks(&[self.chunks.last().unwrap().clone()]);
    }
    fn on_content_delta(&mut self, delta: &str) {
        self.chunks.push(RawChunk::ContentDelta { raw: delta.to_string() });
        self.progress.emit_chunks(&[self.chunks.last().unwrap().clone()]);
    }
    fn on_tool_call_started(&mut self, name: &str, args_json: &str) {
        self.chunks.push(RawChunk::ToolCallStarted {
            name: name.to_string(),
            args_json: args_json.to_string(),
        });
        self.progress.emit_chunks(&[self.chunks.last().unwrap().clone()]);
    }
    fn on_provider_ended(&mut self, finish_reason: &str, prompt_tokens: u32, completion_tokens: u32) {
        self.chunks.push(RawChunk::ProviderEnded {
            finish_reason: finish_reason.to_string(),
            prompt_tokens, completion_tokens,
        });
        self.progress.emit_chunks(&[self.chunks.last().unwrap().clone()]);
    }
}

// run_react 主循环关键节点改造

let mut all_chunks: Vec<RawChunk> = Vec::new();

loop {
    if step >= MAX_STEPS {
        // 不再 format!("MaxStepsExceeded: 已用满 ...")
        all_chunks.push(RawChunk::Error {
            kind: ErrorKind::Unknown,
            raw: format!("max_steps_exceeded budget={}", MAX_STEPS),  // 机械键值对，§2.2 #1 边缘合规；CI 白名单
        });
        // trace 仍写 ASCII enum reason（已合规）
        let _ = trace.append(&TraceEvent::Abstain { ts_ms, reason: "max_steps_exceeded" });
        progress.emit_chunks(&[all_chunks.last().unwrap().clone()]);
        return ReactorResult {
            chunks: all_chunks,
            abstained: true,
            no_evidence_warning: false,
            steps_used: step,
        };
    }

    let mut sink = RecallStreamSink { progress, step, chunks: &mut all_chunks };
    let chat_result = match provider.chat_with_chunks(&messages, &tools, &mut sink).await {
        Ok(r) => r,
        Err(e) => {
            // 不再 format!("TransportError: {}", e)
            let chunk = e.to_raw_chunk();
            all_chunks.push(chunk.clone());
            progress.emit_chunks(&[chunk]);
            // trace 仍写：layer 是机械标签，message 是 raw（不是 format! 包装的）
            let raw_for_trace = match &e {
                ChatProviderError::HttpStatus { status_code, body } => format!("{}\n{}", status_code, body),
                ChatProviderError::Transport { raw } | ChatProviderError::StreamHeartbeat { raw }
                | ChatProviderError::StreamReadFailed { raw } | ChatProviderError::Coordinator { raw }
                | ChatProviderError::Config { raw } => raw.clone(),
            };
            let _ = trace.append(&TraceEvent::Error {
                ts_ms, layer: "model", message: &raw_for_trace,
            });
            return ReactorResult {
                chunks: all_chunks,
                abstained: true,
                no_evidence_warning: false,
                steps_used: step,
            };
        }
    };

    match &chat_result.status {
        ChatResponseStatus::EmptyCompletion => {
            // 不再 format!("EmptyCompletion: {}", details) ×3
            // EmptyCompletion 是机械事实——RawChunk 流里有 ProviderEnded { finish_reason: "stop", completion_tokens: 0, ... }
            // 已经暴露 root cause；这里只追加 abstain 标记
            let _ = trace.append(&TraceEvent::Abstain { ts_ms, reason: "empty_completion" });
            return ReactorResult {
                chunks: all_chunks,
                abstained: true,
                no_evidence_warning: false,
                steps_used: step,
            };
        }
        ChatResponseStatus::LengthLimitReached => {
            // 落 trace 用机械标签；UI 通过 ProviderEnded { finish_reason: "length" } 已经看到
            let _ = trace.append(&TraceEvent::Error {
                ts_ms, layer: "model", message: "finish_reason=length",  // 机械键值对，CI 白名单
            });
            // fall through 到 final answer 路径
        }
        ChatResponseStatus::ToolCallsRequested => { /* 走工具派发 */ }
        ChatResponseStatus::Complete => { /* fall through 到 final answer */ }
    }

    // 工具结果：tool_client 调用后
    let tool_resp = tool_client.call(&tool_name, &args).await;
    let response_json = serde_json::to_string(&tool_resp.body).unwrap_or_default();
    let chunk = RawChunk::ToolCallReturned {
        name: tool_name.clone(),
        response_json: clip_8kb(&response_json),
    };
    all_chunks.push(chunk.clone());
    progress.emit_chunks(&[chunk]);
}

// final answer 路径
return ReactorResult {
    chunks: all_chunks,  // 含 ContentDelta 累积的最终 content + 之前所有事件
    abstained: false,
    no_evidence_warning: !has_evidence_ref(&accumulated_content),
    steps_used: step,
};
```

### Edge Cases

- **`max_steps budget=8` 算合成吗？** §2.2 #1 允许"机械事实标签：列名/字段名/数字/ID/路径"。`max_steps_exceeded` + `budget=N` 是机械键值对，无主语动词，不构成"句子"。CI 扫描白名单显式允许。
- **trace 字段 `message: "finish_reason=length"`**：同上，机械键值对，白名单。
- **`emit_chunks` 是 ProgressSink 新方法**：`ProgressSink` trait 加 `fn emit_chunks(&self, chunks: &[RawChunk])`，旧 `fn emit(&self, ev: &RecallProgressEvent)` 由 RP-7 移除（前端不再消费 kind 字符串）。

### Verification

- `cargo check -p cozmio --lib` 仍会红（commands.rs 没改）
- 单测 `reactor_max_steps_emits_error_chunk_and_abstain`（替换旧 `_text_matches_format`）
- 单测 `reactor_empty_completion_no_text_field` —— 断言 `result.chunks` 不含任何 `Error` chunk 内 raw 含 `EmptyCompletion`

### Risk → Detection

| 风险 | 检测 |
|---|---|
| 旧测试钉死违规字面 | RP-10 集中改测 |
| `emit_chunks` 接口未对齐前端 | RP-7 一起改 + RP-12 e2e 验证 |
| trace JSONL schema 漂移 | TraceEvent 字段不变，只是 message 内容变机械 |

## RP-7：RecallChatReply / RecallProgressEvent 形状变形

### Goal

LANG-B-05 + 协议层。`RecallChatReply.text: String` → `chunks: Vec<RawChunk>`；`RecallProgressEvent.data: serde_json::Value` + `kind: &'static str` → `chunks: Vec<RawChunk>` 单字段。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/commands.rs`
- 修改：`cozmio/src-tauri/src/recall_agent/reactor.rs`（RecallProgressEvent 定义 + emit 路径）
- 修改：`cozmio/src-tauri/src/recall_agent/session.rs`（RecallSession::send 返回串）

### Implementation Shape

```rust
// commands.rs
#[derive(Debug, Clone, Serialize)]
pub struct RecallChatReply {
    pub chunks: Vec<RawChunk>,
    pub abstained: bool,
    pub no_evidence_warning: bool,
    pub steps_used: u32,
}

// reactor.rs
#[derive(Debug, Clone, Serialize)]
pub struct RecallProgressEvent {
    pub session_id: String,
    pub turn_idx: u32,
    pub step: Option<u32>,
    pub ts_ms: i64,
    pub chunks: Vec<RawChunk>,
}

pub trait ProgressSink: Send + Sync {
    fn emit_chunks(&self, chunks: &[RawChunk]);
}

// 之前的 kind=step_start/tool_call/tool_result/error/abstain progress 调用全删 —— 
// 这些是合成的"事件类型"，前端按 chunk.kind 路由就够了
```

`recall_send_message` 返回构造点改为：
```rust
Ok(RecallChatReply {
    chunks: rr.chunks,
    abstained: rr.abstained,
    no_evidence_warning: rr.no_evidence_warning,
    steps_used: rr.steps_used,
})
```

`recall_send_message` 顶部 INFO log 字段也要改，避免合成短语：
```rust
log::info!(
    "[recall_agent::commands] recall_send_message session={} text_len={}",
    session_id, text.chars().count()
);
// 完成后
log::info!(
    "[recall_agent::commands] recall_send_message session={} chunks_len={} abstained={} steps={}",
    session_id, rr.chunks.len(), rr.abstained, rr.steps_used
);
// 失败分支保留 raw e
log::warn!(
    "[recall_agent::commands] recall_send_message session={} err_kind={} err_raw={}",
    session_id, kind_str, clip_8kb(&raw)
);
```

### Verification

- `cargo check -p cozmio --lib` 应该 0 errors（如果还有，是 RP-3/4/5/6 的遗留，回去补）
- `cargo check -p cozmio --bin cozmio` 0 errors
- 单测 `recall_chat_reply_serializes_with_chunks_field`：`serde_json::to_value` 后 assert `.get("chunks").is_some() && .get("text").is_none()`

### Risk → Detection

| 风险 | 检测 |
|---|---|
| 前端依赖旧 `reply.text` 字段 | RP-9 同时改 Chat.js |
| Tauri event channel 序列化失败 | 单测 + RP-12 e2e |
| 旧 `kind: "step_start"` 等 progress event 被 Chat.js 消费过的副作用 | RP-9 删 handleProgress 老分支 |


## RP-8：memory_curator USER_TRIGGER 中文 → 机械键值对

### Goal

LANG-B-07 全部 6 段。USER_TRIGGER prompt body 不进 UI，但会落 trace.jsonl + consumption.jsonl，被未来 Recall 通过 grep_memory 反向命中污染长期记忆。改造目标：所有自然语言短语 → ASCII 机械键值对。

### Files

- 修改：`cozmio/src-tauri/src/memory_curator/reactor.rs`

### Implementation Shape

```rust
// before (lines 611-625)
fn format_trigger_reason(reason: &TriggerReason) -> String {
    match reason {
        TriggerReason::TraceAccumulated { tokens } => format!("trace 累计达到 {} tokens", tokens),
        TriggerReason::HighPriorityFeedback { count } => format!("收到 {} 条高优先级负反馈", count),
        TriggerReason::MemoryFileOversized { path, tokens } => format!("memory 文件 {} 超大（约 {} tokens）", path, tokens),
        TriggerReason::TraceAccumulatedAfterIdle { tokens, idle_secs } => format!("trace 累计达到 {} tokens，空闲 {} 秒", tokens, idle_secs),
        TriggerReason::TraceHardLimit { tokens } => format!("trace 累计达到硬上限 {} tokens", tokens),
        TriggerReason::Manual => "用户手动触发".to_string(),
    }
}

// after
fn format_trigger_reason(reason: &TriggerReason) -> String {
    match reason {
        TriggerReason::TraceAccumulated { tokens } => format!("trace_accumulated tokens={}", tokens),
        TriggerReason::HighPriorityFeedback { count } => format!("high_priority_feedback count={}", count),
        TriggerReason::MemoryFileOversized { path, tokens } => format!("memory_file_oversized path={} tokens={}", path, tokens),
        TriggerReason::TraceAccumulatedAfterIdle { tokens, idle_secs } => format!("trace_accumulated_after_idle tokens={} idle_secs={}", tokens, idle_secs),
        TriggerReason::TraceHardLimit { tokens } => format!("trace_hard_limit tokens={}", tokens),
        TriggerReason::Manual => "manual".to_string(),
    }
}
```

USER_TRIGGER 包头 `:529 / :566-575 / :586`：
```rust
// before
out.push_str("你被触发了，原因：");

// after
out.push_str("trigger_reason: ");
```

```rust
// before "本次需要消费的 trace events..."
// after
out.push_str("pending_traces:\n");
// list 每行 ASCII：format!("  - session_id={} from_event_idx={} pending_tokens={}\n", ...)
// 末尾："  remaining={} sessions truncated\n"
```

```rust
// before "\n当前 memory 文件目录..."
// after
out.push_str("\nmemory_dirs:\n");
```

5 步飞轮中文 prompt（`:594-596`）按 design §5.4 最后一段保留——这段是给模型的指令，属 §2.2 #2 chrome / 系统给模型的指令文本。**白名单显式允许**。

工具 whitelist err（`:316-319`）：
```rust
// before
"error": format!("tool '{}' is not in the curator allowed list", tool_name),

// after — 走 RawChunk::Error 路径（curator 自己也用 RawChunk）
"error": "tool_not_in_whitelist",
"tool_name": tool_name,
```

git commit message（`:174-182`）保留——属 §2.2 #2 chrome（git 工具文本，非 agent 输出），白名单。

### Verification

- `cargo check -p cozmio --lib` PASS
- `cargo test -p cozmio --lib memory_curator` 现有测的字面字符串断言要同步改（grep `"trace 累计"`等）
- 跑一次 curator（手动触发）后看 trace.jsonl / consumption.jsonl 是否还含中文 — 用 PowerShell `Select-String '[\u4e00-\u9fff]'` 验证

### Risk → Detection

| 风险 | 检测 |
|---|---|
| 模型对 ASCII 键值对响应变差（5 步飞轮还在中文 OK） | 旧 trace 不删，对照 1 个新触发 vs 1 个旧的 abstain rate |
| 现有 Curator 测试 assert 中文短语 | RP-10 集中改测 |

## RP-9：Chat.js v3 视觉 + 删合成短语 + 消费 RawChunk

### Goal

LANG-F-01 ~ F-08 全部消除。重写 `handleProgress` 路径：消费 `RecallProgressEvent.chunks: RawChunk[]`，按 chunk.kind 路由到独立渲染块，无 status banner，无中文 label，无 200 字符截断。

### Files

- 修改：`cozmio/src-tauri/src/components/Chat.js`
- 修改：`cozmio/src-tauri/src/components/styles.css`（新 CSS 类）

### Implementation Shape

```js
// Chat.js 顶部
const EMPTY_STATE_TEXT = '问我你刚才在屏幕上看过什么。每个回答都会带证据帧引用。';  // 静态 chrome，§2.2 #2 白名单
const INPUT_PLACEHOLDER = '我刚才在哪里看到 ... ？';  // 同上

// progress turn 容器结构
function createProgressTurn() {
    const turn = document.createElement('div');
    turn.className = 'chat-msg chat-msg-assistant chat-progress-turn';
    turn.innerHTML = `
        <div class="chat-msg-label">Cozmio</div>
        <div class="chat-progress-stream"></div>
    `;
    return turn;
}

// handleProgress 重写
function handleProgress(panel, payload) {
    if (!payload || !Array.isArray(payload.chunks)) return;
    const turn = panel.__recall?.activeTurn;
    if (!turn || !turn.isConnected) return;
    const stream = turn.querySelector('.chat-progress-stream');
    if (!stream) return;

    for (const chunk of payload.chunks) {
        renderChunk(stream, chunk, payload.step);
    }
    scrollToBottom(panel);
}

function renderChunk(stream, chunk, step) {
    switch (chunk.kind) {
        case 'thinking_delta':
            appendThinkingDelta(stream, step, chunk.raw);
            break;
        case 'content_delta':
            appendContentDelta(stream, step, chunk.raw);
            break;
        case 'tool_call_started': {
            const node = document.createElement('div');
            node.className = 'rc-tool-call';
            // 静态 chrome：● + monospace + 模型字面 name + 模型字面 args
            node.innerHTML =
                `<span class="rc-glyph">●</span> ` +
                `<span class="rc-tool-name">${escapeHtml(chunk.name)}</span>` +
                `<span class="rc-paren">(</span>` +
                `<span class="rc-args">${escapeHtml(chunk.args_json)}</span>` +
                `<span class="rc-paren">)</span>`;
            stream.appendChild(node);
            break;
        }
        case 'tool_call_returned': {
            const node = document.createElement('details');
            node.className = 'rc-tool-result';
            node.open = chunk.response_json.length < 400;  // 短的默认展开
            node.innerHTML =
                `<summary><span class="rc-glyph-indent">⎿</span></summary>` +
                `<pre class="rc-raw">${escapeHtml(chunk.response_json)}</pre>`;
            stream.appendChild(node);
            break;
        }
        case 'provider_raw_line': {
            const node = document.createElement('details');
            node.className = 'rc-provider-raw';
            node.innerHTML =
                `<summary><span class="rc-glyph-dim">▸</span></summary>` +
                `<pre class="rc-raw rc-dim">${escapeHtml(chunk.raw)}</pre>`;
            stream.appendChild(node);
            break;
        }
        case 'provider_ended':
            // 不渲染（机械事实，仅入 cozmio.log）
            break;
        case 'error': {
            const node = document.createElement('details');
            node.className = 'rc-error';
            node.open = true;
            node.innerHTML =
                `<summary><span class="rc-glyph-error">●</span> <span class="rc-error-kind">${escapeHtml(chunk.kind_label || '')}</span></summary>` +
                `<pre class="rc-raw">${escapeHtml(chunk.raw)}</pre>`;
            // 注意：ErrorKind 序列化为 chunk 内的 .kind，但外层 chunk 也叫 kind，需要在 Rust 侧用 serde 区分
            // 实际实现：RawChunk::Error { kind: ErrorKind, raw } → JSON {"kind":"error","kind_label":"http_status","raw":"..."}
            // 见 raw_chunk.rs 的 serde flatten 处理
            stream.appendChild(node);
            break;
        }
    }
}

function appendThinkingDelta(stream, step, delta) {
    const sel = `.rc-thinking[data-step="${step}"]`;
    let node = stream.querySelector(sel);
    if (!node) {
        node = document.createElement('div');
        node.className = 'rc-thinking';
        node.setAttribute('data-step', String(step));
        node.innerHTML = `<span class="rc-thinking-prefix">※ Thinking…</span><span class="rc-thinking-body"></span>`;
        stream.appendChild(node);
    }
    node.querySelector('.rc-thinking-body').textContent += delta;
}

function appendContentDelta(stream, step, delta) {
    const sel = `.rc-content[data-step="${step}"]`;
    let node = stream.querySelector(sel);
    if (!node) {
        node = document.createElement('div');
        node.className = 'rc-content';
        node.setAttribute('data-step', String(step));
        stream.appendChild(node);
    }
    node.textContent += delta;
}

// sendMessage 完成路径 — 消费 reply.chunks 而非 reply.text
async function sendMessage() {
    // ... 已有的发送 + ensureSession 部分不变
    const reply = await invoke('recall_send_message', { sessionId, text: question });
    // 不再 finalizeProgressTurn 写 '已完成'/'调用失败'
    // 不再 appendMessage(messages, 'error', 'Cozmio', reply.text)
    // reply.chunks 已经在 handleProgress 路径流式渲染过了，这里只做收尾：
    // 1. 把 active turn 标记为 done（CSS class 切换，不写文字）
    // 2. 把 reply.chunks 中可能漏的（race condition）补一次（去重）
    finalizeProgressTurn(panel);
    syncFinalChunks(panel, reply.chunks);
}

function finalizeProgressTurn(panel) {
    const turn = panel.__recall?.activeTurn;
    if (!turn) return;
    turn.classList.remove('chat-msg-loading');
    turn.classList.add('chat-progress-complete');
    panel.__recall.activeTurn = null;
}

// 删除：
// - EMPTY_STATE_TEXT 内容里的 "调用"/"思考" 等中文 — 保留（§2.2 #2 chrome）
// - finalizeProgressTurn 内 status.textContent = '已完成'/'调用失败'
// - '思考完成 (step N, Mtok)' 摘要行
// - '调用工具：{name} 参数：{slice(0,200)}…'
// - '↳ {name} ok=true 耗时 {N}ms'
// - '✗ {layer} 出错：{msg}'
// - '⚠️ 弃答：{reason}'
// - evidence-warning 中文气泡（reply.no_evidence_warning 改用 CSS chrome icon 表示）
// - '[reactor 返回非结构化结果，这是上游 bug]' 等中文 bug tag
// - throw new Error('recall_start_session 返回空 session_id') — 改 throw 原始字符串无前缀
```

CSS 新增（`styles.css`）：
```css
.chat-progress-stream { font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 13px; line-height: 1.7; color: #2a2a2a; }
.rc-thinking-prefix { color: #9a9a93; font-style: italic; }
.rc-thinking-body { color: #9a9a93; font-style: italic; white-space: pre-wrap; }
.rc-glyph { color: #c89c3f; }
.rc-tool-name { font-weight: 600; color: #c89c3f; }
.rc-paren { color: #5a5a55; }
.rc-args { color: #2a2a2a; }
.rc-glyph-indent { color: #9a9a93; }
.rc-tool-result pre.rc-raw { background: #fafafa; border: 1px solid #eee; padding: 8px 10px; max-height: 240px; overflow: auto; }
.rc-provider-raw summary { cursor: pointer; color: #b8b8b3; }
.rc-provider-raw pre.rc-dim { color: #888; }
.rc-error summary { cursor: pointer; }
.rc-glyph-error { color: #a32020; }
.rc-error-kind { font-family: ui-monospace, monospace; color: #a32020; }
.rc-error pre.rc-raw { background: #fff7f7; border: 1px solid #f4caca; }
```

### Edge Cases

- **RawChunk::Error 的 JSON 形状冲突**：外层 enum 用 `#[serde(tag = "kind")]`，内层 ErrorKind 也叫 kind。需要 Rust 侧改：
  ```rust
  Error { #[serde(rename = "error_kind")] kind: ErrorKind, raw: String }
  ```
  前端读 `chunk.error_kind`。RP-1 的 Implementation Shape 要同步加 `#[serde(rename = ...)]`。
- **markdown 渲染**：`appendContentDelta` 用 `textContent` 累积 → 完成后做一次 markdown 转换。简化版：暂不做 markdown，纯 textContent。后续 plan 加 marked.js。
- **escapeHtml 已存在**：保留，所有 raw 字段都过它防 XSS。

### Verification

- `node --check cozmio/src-tauri/src/components/Chat.js` PASS
- 浏览器载入 Tauri 窗口跑一次 chat（RP-12 e2e 一并）

### Risk → Detection

| 风险 | 检测 |
|---|---|
| RawChunk JSON 形状漂移 | RP-7 单测 round-trip + RP-12 e2e |
| markdown 缺失影响可读性 | 单独 follow-up plan，不阻塞本 plan |
| evidence-warning 静默 | reply.no_evidence_warning + CSS icon（不写中文） |

## RP-10：测试改写

### Goal

把所有反向钉死违规的测试改成断言新形状。**禁止**断言字面字符串内容（比如 "EmptyCompletion"），改为断言 RawChunk 的 enum kind / ErrorKind / abstain bool。

### Files

- 修改：`cozmio/src-tauri/src/recall_agent/reactor.rs`（lines 483-493 + 同文件其他 #[cfg(test)]）
- 修改：`cozmio/src-tauri/src/recall_agent/provider.rs`（compute_chat_status 测）
- 修改：`cozmio/src-tauri/src/recall_agent/commands.rs`（如有 reply.text 断言）
- 修改：`cozmio/src-tauri/src/memory_curator/reactor.rs` tests（trigger_reason 中文断言）

### Implementation Shape

```rust
// reactor.rs - 旧测删
// fn reactor_max_steps_abstain_text_matches_format() {
//     assert!(text.contains("MaxStepsExceeded"));  ← 钉死违规，删
// }

// 新测
#[test]
fn reactor_max_steps_emits_error_chunk_and_abstain() {
    let result = run_react_with_capped_provider(/* always returns ToolCallsRequested */);
    assert_eq!(result.abstained, true);
    assert!(result.chunks.iter().any(|c| matches!(c, RawChunk::Error { kind: ErrorKind::Unknown, raw }
        if raw.starts_with("max_steps_exceeded"))));
    // 不断言任何中文/英文人话
}

#[test]
fn reactor_empty_completion_returns_abstain_with_provider_ended_chunk() {
    let result = run_react_with_provider_returning_empty_completion();
    assert_eq!(result.abstained, true);
    assert!(result.chunks.iter().any(|c| matches!(c, RawChunk::ProviderEnded { completion_tokens: 0, .. })));
    assert!(!result.chunks.iter().any(|c| matches!(c, RawChunk::Error { raw, .. } if raw.contains("EmptyCompletion"))));
}

#[test]
fn reactor_transport_error_returns_raw_kind_error_chunk() {
    let result = run_react_with_provider_returning_transport_error("connection refused");
    assert!(result.abstained);
    assert!(result.chunks.iter().any(|c| matches!(c, RawChunk::Error { kind: ErrorKind::HttpTransport, raw }
        if raw == "connection refused")));
}

#[test]
fn reactor_does_not_synthesize_chinese_phrases() {
    // meta-test：跑一次完整 turn，扫描所有 chunks 内 raw 字段是否含中文短语
    let result = run_react_full_turn_mock();
    let forbidden = ["调用失败", "思考完成", "model 出错", "弃答", "无法得出", "TransportError:", "EmptyCompletion:", "MaxStepsExceeded:"];
    for chunk in &result.chunks {
        let raw = chunk_raw(chunk);
        for f in &forbidden {
            assert!(!raw.contains(f), "chunk contains forbidden synthesized phrase: {}", f);
        }
    }
}
```

### Verification

- `cargo test -p cozmio --lib` 全部 PASS（不含 STATUS_ENTRYPOINT_NOT_FOUND 阻塞）
- 如果 Windows 上 cargo test 仍卡 entry point，跑 `cargo test --no-run` + 用 nextest 或 release build 跑

## RP-11：CI 静态扫描脚本 + 白名单

### Goal

新增 `verification/scan_no_synthesized_language.ps1`。规则按 design §8。生成 `verification/synthesized_language_whitelist.txt` 白名单。

### Files

- 新增：`verification/scan_no_synthesized_language.ps1`
- 新增：`verification/synthesized_language_whitelist.txt`

### Implementation Shape

```powershell
# scan_no_synthesized_language.ps1
$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$whitelistPath = Join-Path $PSScriptRoot 'synthesized_language_whitelist.txt'
$whitelist = if (Test-Path $whitelistPath) { Get-Content $whitelistPath | Where-Object { $_ -and $_ -notmatch '^#' } } else { @() }

# Rule R1: Rust backend
$rustGlobs = @(
    'cozmio/src-tauri/src/recall_agent/**/*.rs',
    'cozmio/src-tauri/src/memory_curator/**/*.rs'
)
$rustForbidden = @(
    '"调用失败"', '"思考完成"', '"model 出错"', '"已完成"', '"弃答"', '"出错"',
    '"已用满"', '"调用工具"', '"参数"', '"耗时"', '"错误："',
    'TransportError:', 'EmptyCompletion:', 'MaxStepsExceeded:', '基于上面的思考', '基于以上思考',
    '无法得出完整结论', '模型调用失败', '缺少屏幕证据引用'
)
# 中文短语 format!（regex）
$rustRegexes = @(
    'format!\("[^"]*[\u4e00-\u9fff]+[^"]*"',
    'format!\("[^"]*\b(failed|reached|exceeded|completion|empty|stalled)\b[^"]*: ?\{?\}?'
)

# Rule R2: JS frontend
$jsGlobs = @('cozmio/src-tauri/src/components/Chat.js')
$jsForbidden = @(
    "'调用失败'", "'已完成'", "'思考完成'", "'弃答'", "'出错'",
    "'调用工具'", "'参数'", "'耗时'", "'错误：'", "'思考中...'", "'(空回答)'"
)

$violations = @()
foreach ($glob in $rustGlobs) {
    Get-ChildItem -Path (Join-Path $repo $glob) -Recurse -ErrorAction SilentlyContinue | ForEach-Object {
        $file = $_.FullName
        $relPath = $file.Substring($repo.Length + 1).Replace('\', '/')
        Get-Content $file | ForEach-Object { $i = 0 } {
            $i++
            $line = $_
            foreach ($f in $rustForbidden) {
                if ($line -match [regex]::Escape($f)) {
                    $key = "${relPath}:${i}"
                    if ($whitelist | Where-Object { $_ -match "^$([regex]::Escape($key))" }) { return }
                    $violations += "$key  forbidden=$f  line=$line"
                }
            }
            foreach ($re in $rustRegexes) {
                if ($line -match $re) {
                    $key = "${relPath}:${i}"
                    if ($whitelist | Where-Object { $_ -match "^$([regex]::Escape($key))" }) { return }
                    $violations += "$key  forbidden_regex=$re  line=$line"
                }
            }
        }
    }
}

foreach ($glob in $jsGlobs) {
    $files = Get-ChildItem -Path (Join-Path $repo $glob) -ErrorAction SilentlyContinue
    foreach ($f in $files) {
        $relPath = $f.FullName.Substring($repo.Length + 1).Replace('\', '/')
        Get-Content $f.FullName | ForEach-Object { $i = 0 } {
            $i++
            $line = $_
            foreach ($p in $jsForbidden) {
                if ($line -match [regex]::Escape($p)) {
                    $key = "${relPath}:${i}"
                    if ($whitelist | Where-Object { $_ -match "^$([regex]::Escape($key))" }) { return }
                    $violations += "$key  forbidden=$p  line=$line"
                }
            }
        }
    }
}

if ($violations.Count -eq 0) {
    Write-Host "scan_no_synthesized_language: PASS (0 violations)" -ForegroundColor Green
    exit 0
} else {
    Write-Host "scan_no_synthesized_language: FAIL ($($violations.Count) violations)" -ForegroundColor Red
    $violations | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    exit 1
}
```

### Whitelist 起步内容

```
# verification/synthesized_language_whitelist.txt
# 格式：<file>:<line>:<reason>
# 新增条目必须有 reason，对应 PR 描述里复述
cozmio/src-tauri/src/recall_agent/session.rs:275:warmup info log, anchor §2.2 #2
cozmio/src-tauri/src/recall_agent/session.rs:278:warmup info log, anchor §2.2 #2
cozmio/src-tauri/src/recall_agent/session.rs:291:warmup warn log, anchor §2.2 #2
cozmio/src-tauri/src/recall_agent/session.rs:308:warmup info log, anchor §2.2 #2
cozmio/src-tauri/src/recall_agent/session.rs:322:warmup warn log, anchor §2.2 #2
cozmio/src-tauri/src/components/Chat.js:19:EMPTY_STATE_TEXT static UI chrome, §2.2 #2
cozmio/src-tauri/src/components/Chat.js:20:INPUT_PLACEHOLDER static UI chrome, §2.2 #2
cozmio/src-tauri/src/memory_curator/reactor.rs:594:5-step flywheel prompt to model, §2.2 #2
cozmio/src-tauri/src/memory_curator/reactor.rs:174:git commit message, §2.2 #2 chrome
cozmio/src-tauri/src/memory_curator/reactor.rs:178:git commit message, §2.2 #2 chrome
```

### Verification

- 在主线改动落地后跑一次 ps1，应 PASS
- 故意往 reactor.rs 加一行 `format!("调用失败: {}", e)` 后跑，应 FAIL，且打印精确文件:行
- `pwsh -ExecutionPolicy Bypass -File verification/scan_no_synthesized_language.ps1` 退码 0 / 1 正确

### Risk → Detection

| 风险 | 检测 |
|---|---|
| 误报：注释里出现禁词 | regex 不区分注释；用白名单豁免（reason 写"comment"） |
| 漏报：模板字符串里嵌入中文 | 测 fixture：写一个 violation.rs 故意加 `format!("调用失败")` 验证捕捉 |
| 漏报：`r#"调用失败"#` raw string | regex 改成 `(?:r#?)?"...\u4e00-\u9fff..."` |


## RP-12：passthrough_e2e + 跑一次真 chat 收证据

### Goal

写 `verification/passthrough_e2e.ps1`：构建 cozmio.exe → 启动 → 发一条问题 → 收 cozmio.log + UI 截图 → 判定 6 条断言。M3 runtime 证据。

### Files

- 新增：`verification/passthrough_e2e/run.ps1`
- 新增：`verification/passthrough_e2e/expected_chunks.json`（参考形状）
- 新增：`verification/passthrough_e2e/screenshot_pre.png`（用户截图存档：spec §1 那张红框图）
- 修改：`verification/last_result.json`（RP-13 一并改）

### Implementation Shape

```powershell
# verification/passthrough_e2e/run.ps1
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$logPath = "$env:LOCALAPPDATA\cozmio\cozmio.log"
$tmpQuestion = "你还记得我们之前看过什么"

# 1. 静态扫描 PASS
& pwsh -ExecutionPolicy Bypass -File "$repo\verification\scan_no_synthesized_language.ps1"
if ($LASTEXITCODE -ne 0) { Write-Error "static scan failed"; exit 1 }

# 2. 编译
Push-Location "$repo\cozmio\src-tauri"
cargo check -p cozmio --lib
if ($LASTEXITCODE -ne 0) { Write-Error "lib check failed"; Pop-Location; exit 1 }
cargo check -p cozmio --bin cozmio
if ($LASTEXITCODE -ne 0) { Write-Error "bin check failed"; Pop-Location; exit 1 }
Pop-Location

# 3. 用户已重启 cozmio.exe + 发了一条问题（脚本不自动 click，由用户操作）
# 等待用户回车确认
Read-Host "请确保 cozmio.exe 已重启 + 已发送一条问题 + UI 截图已保存到 verification/passthrough_e2e/screenshot_post.png. 完成后回车继续"

# 4. 扫描 cozmio.log 最近 10 分钟，断言 6 条
$cutoff = (Get-Date).AddMinutes(-10)
$lines = Get-Content $logPath | Where-Object {
    $_ -match '^(\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2})' -and ([datetime]$matches[1]) -ge $cutoff
}

$assertions = @{
    "raw_request_body" = $false
    "raw_chunk_in" = $false
    "raw_response_status" = $false
    "raw_tool_call" = $false
    "raw_tool_response" = $false
    "recall_send_message.*chunks_len=" = $false
}

foreach ($line in $lines) {
    foreach ($key in @($assertions.Keys)) {
        if ($line -match $key) { $assertions[$key] = $true }
    }
}

$failed = @($assertions.GetEnumerator() | Where-Object { -not $_.Value })
if ($failed.Count -gt 0) {
    Write-Host "passthrough_e2e: FAIL — missing log evidence:" -ForegroundColor Red
    $failed | ForEach-Object { Write-Host "  - $($_.Key)" -ForegroundColor Red }
    exit 1
}

# 5. 断言 cozmio.log 不含合成短语
$forbidden_in_log = $lines | Select-String -Pattern '调用失败|思考完成|model 出错|EmptyCompletion: |TransportError: |MaxStepsExceeded: '
if ($forbidden_in_log) {
    Write-Host "passthrough_e2e: FAIL — synthesized phrases leaked into log:" -ForegroundColor Red
    $forbidden_in_log | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }
    exit 1
}

Write-Host "passthrough_e2e: PASS (6/6 assertions, 0 forbidden phrases)" -ForegroundColor Green
exit 0
```

### Expected M3 Artefacts

跑完后 cozmio.log 应该含（每行一条 INFO）：
- `[recall_agent::provider] raw_request_body: model=qwen3-vl:4b messages_len=N tools_len=4 body={...}`
- `[recall_agent::provider] raw_response_status: 200 ...`
- `[recall_agent::provider] raw_chunk_in: {"model":"qwen3-vl:4b",...}` × N（每条 NDJSON 一行）
- `[recall_agent::reactor] raw_tool_call: name=grep_screen args={"query":"..."}`
- `[recall_agent::reactor] raw_tool_response: name=grep_screen ok=true body={...}`
- `[recall_agent::commands] recall_send_message session=... chunks_len=M abstained=... steps=...`

UI 截图（`screenshot_post.png`）应当展示：
- 如果模型正常回答：thinking ※ 块 + ● 工具调用 + ⎿ 工具响应 + 最终 content
- 如果模型 EmptyCompletion：thinking ※ 块（如有）+ ● ollama.chat → ⎿ NDJSON 最后一行原文（含 `eval_count:0`）+ 红色 ● Error chunk 含 raw 字段
- **不出现**："调用失败"、"思考完成 (step 0, 15tok)"、"model 出错: EmptyCompletion: ..."

### Verification

- run.ps1 PASS
- 截图与 spec §1 触发截图对比留底
- 把这两张图存进 `verification/passthrough_e2e/screenshot_pre.png` + `screenshot_post.png`

## RP-13：Flywheel 同步

### Goal

落 mainline-wiring anchor §5 的 M1/M2/M3 三层证据 + 更新三件套。

### Files

- 修改：`verification/last_result.json`
- 修改：`feature_list.json`
- 修改：`claude-progress.txt`
- 修改：`AGENTS.md`（如未加 anchor 引用）

### Implementation Shape

`feature_list.json` 加新 entry：
```json
{
  "id": "NO-CODE-SYNTHESIZED-LANGUAGE-FIX-2026-05-27",
  "title": "代码不许合成语言修复（RawChunk 透传管道 + UI v3 + CI 扫描）",
  "type": "architectural_anchor + protocol + ui",
  "status": "<RP-12 跑完后填 pass / pass_static_runtime_pending>",
  "verification_script": "see verification/last_result.json + verification/passthrough_e2e/run.ps1",
  "last_verification": { "status": "...", "timestamp": "2026-05-27", "summary": "..." },
  "notes": "Plan: docs/superpowers/plans/2026-05-27-no-code-synthesized-language-fix-plan.md. Design: docs/superpowers/specs/2026-05-27-no-code-synthesized-language-fix-design.md. Anchor: docs/superpowers/specs/2026-05-27-no-code-synthesized-language-anchor.md. 62 处违反全消除：前端 14 + 后端 reactor 15 + provider 17 + 散点 16. 新增 RawChunk enum + ChatProviderError + raw_chunk_in cozmio.log + scan_no_synthesized_language.ps1."
}
```

`current_task_id` 切到本任务。

`AGENTS.md` 检查是否已有"### 代码不许合成语言锚点"章节；如无，按 anchor §7 要求加 anchor 引用块（与其他 3 条 anchor 并列）。

`claude-progress.txt` Current focus 头部插入：
```
- No-Code-Synthesized-Language Fix <status> (2026-05-27): RawChunk enum + ChatProviderError + provider raw_chunk_in log + Chat.js v3 视觉. 13 RP 落地 (0~13). 62 处违反消除. CI scan_no_synthesized_language.ps1 PASS. RP-12 e2e ... [详细引用 last_result.json key 字段]
```

`verification/last_result.json` 改 `eval_name` + `commits` + `rp_summary` + `static_scans` + `m3_runtime_pending`。

### Verification

- `git status` 干净
- 4 条 anchor scan 全部 PASS（旧 3 条 + 新 1 条）
- `git log --oneline -10` 显示本次拆分的 commit 序列（见 §"M1 commit 边界"）


## M1 / M2 / M3 三层证据（mainline-wiring anchor）

### M1：master 含 commit

按 RP 拆分预期 5 个 commit：

| Commit | 范围 | 包含 RP |
|---|---|---|
| `feat(recall_agent): RawChunk + ChatProviderError + raw passthrough provider` | 后端协议 + provider 改造 | RP-1 + RP-2 + RP-3 + RP-4 + RP-5 |
| `feat(recall_agent): reactor emits RawChunk + RecallChatReply.chunks` | 后端 reactor + commands | RP-6 + RP-7 |
| `refactor(memory_curator): USER_TRIGGER 中文 → 机械键值对` | curator | RP-8 |
| `feat(chat-ui): v3 visual + RawChunk consumer + 删除 14 处合成短语` | 前端 + CSS | RP-9 |
| `chore(verification): scan_no_synthesized_language + passthrough_e2e + flywheel sync` | CI + e2e + 三件套 | RP-10 + RP-11 + RP-12 + RP-13 |

每个 commit 必须独立 `cargo check` PASS（前 2 个 commit 由于强耦合可能合并成一个）。

### M2：main.rs setup 真 spawn

本 plan 不引入新 spawn 路径。改动落在已 spawn 的 recall_agent + chat_ui 路径上。RecallSession::send / Chat.js handleProgress 是已经在 main.rs 触达过的代码，故 M2 自动满足。

### M3：cozmio.log + UI 截图

跑 `verification/passthrough_e2e/run.ps1` 收：
1. cozmio.log 含 `raw_chunk_in:` × N 条
2. cozmio.log 不含 `调用失败/思考完成/EmptyCompletion: ` 等合成短语
3. UI 截图与 spec §1 触发截图对比，"调用失败"红 banner 消失，取而代之为 ※/●/⎿ chrome + raw bytes

## Risk → Detection 矩阵

| 风险 | 检测方式 | 落点 |
|---|---|---|
| RawChunk JSON 序列化形状漂移导致前端解析失败 | 单测 round_trip + RP-12 e2e | RP-1 / RP-7 / RP-12 |
| `serde tag = "kind"` 与 ErrorKind.kind 字段同名 | 显式 `#[serde(rename = "error_kind")]` | RP-1 |
| Provider 改 trait 后 curator 不编译 | RP-2 + RP-8 同 commit；cargo check 全过 | RP-2 |
| 旧测试反向钉死违规字面 | RP-10 集中改 | RP-10 |
| memory_curator 改键值对后模型响应变差 | 抽样对照 1 旧 vs 1 新 abstain rate；如劣化 → 回滚 trigger_reason 中文，仅改 trace.jsonl 字段 | RP-8 |
| CI scan 误报 / 漏报 | scan_fixture 测：故意写一行 `format!("调用失败")` 验证捕捉 | RP-11 |
| Windows cargo test 被 STATUS_ENTRYPOINT_NOT_FOUND 阻塞 | 退化为 `cargo test --no-run`（编译通过证明 type）+ 把单测跑在 ps1 里用 `cargo run --bin <test_runner>` | RP-10 |
| Chat.js v3 视觉太陡（用户嫌 monospace 难读） | follow-up plan 加主题切换；本 plan 只保 chrome 字符 freeze | RP-9 |
| evidence-warning 静默后用户不知道答案缺证据 | CSS chrome icon（如 ⊘ 灰色徽章）；不写中文文字 | RP-9 |
| markdown 不渲染影响可读性 | follow-up plan 加 marked.js；本 plan 用 textContent | RP-9 |

## 口子词扫描清单（CI 落地后跑过；commit 提交前必过）

每条 = 1 行 grep 结果应当为 0：

- ✅ `调用失败` (Chat.js / .rs)
- ✅ `思考完成` (Chat.js / .rs)
- ✅ `model 出错` (Chat.js / .rs)
- ✅ `已用满` (Chat.js / .rs)
- ✅ `已完成` (Chat.js status banner)
- ✅ `弃答` (Chat.js)
- ✅ `调用工具` / `参数` / `耗时` / `错误：` (Chat.js)
- ✅ `EmptyCompletion: ` (.rs `format!` 包装)
- ✅ `TransportError: ` (.rs `format!` 包装)
- ✅ `MaxStepsExceeded: ` (.rs `format!` 包装)
- ✅ `(空回答)` (Chat.js — 早期遗留，仍要扫)
- ✅ `Ollama not reachable: ` (.rs)
- ✅ `chat HTTP send failed` (.rs)
- ✅ `[reactor 返回非结构化结果]` 类 bug-tag 中文
- ✅ `recall_start_session 返回空 session_id` 中文 throw 前缀
- ✅ `trace 累计达到` / `空闲` / `用户手动触发` / `超大` / `负反馈` (memory_curator)
- ✅ `tool '{}' is not in the curator allowed list` (memory_curator)

白名单豁免：见 `verification/synthesized_language_whitelist.txt`。

## 自我审查清单（A-F）

完成本 plan 撰写后我做的内审：

- **A. Decision-complete?** 每个 RP 给了 file:line + before/after 代码片段；执行者无需自己推理"该改成什么"。
- **B. 数据流追踪闭环?** §"Key Path Tracing" 给了 before/after 完整调用链，从 NDJSON line 到 UI 像素。
- **C. 验证可机器化?** RP-11 CI 脚本 + RP-12 e2e ps1 + 单测断言 RawChunk enum 形状（不断言字面字符串）。
- **D. 范围 freeze?** §"范围内/范围外" 引用 design §10；新增禁忌：markdown 渲染、主题切换、i18n 都明确推后续 plan。
- **E. 三层证据?** M1 commit 边界 + M2 已 spawn 路径 + M3 e2e + cozmio.log + UI 截图。
- **F. Anchor 矩阵?** Anchor §1 头部 4 条引用全列；CI scan 同时跑 4 条；本 plan 任何 RP 失败都会被 anchor 拦下。

## 一句话标准（继承 anchor §10 + design §12）

> 改完跑一次 chat，问 "你还记得我们之前看过什么"。屏幕上 0 个字符是代码合成的人话。如果模型回答失败，用户看到的是 NDJSON 最后一行原文（暴露 `eval_count:0`），不是 "调用失败" 四个字。同时 cozmio.log 含 N 条 `raw_chunk_in:` 行可供审计复现 UI。
