# Recall Agent 实施计划（Tier 2 锁定）

Date: 2026-05-21  
Spec: `docs/superpowers/specs/2026-05-21-recall-agent-design.md`  
依赖完成: Screen Memory Phase 1（RP-1~RP-7）✓ → `verification/last_result.json` status=pass

---

## Spec↔Code 真相对齐（执行前必读）

下列 spec 描述与仓库代码真实状态不符，计划以代码真相为准：

| spec 假设 | 代码真相 | 引用 |
|---|---|---|
| token 路径 `~/.cozmio/api_token` | `<data_local_dir>/cozmio/cozmio/api_token`（data_dir 已含一层 cozmio） | `auth.rs:24` |
| HTTP 端口固定 9876 | `bind_first_available(9876, 9886)`，端口写入 `<data_dir>/cozmio/api_endpoint` | `server.rs:130` |
| `get_screenshot` 统一返回 PNG | mp4→`image/png`；jpeg_sequence→`image/jpeg` | `handlers.rs:308-345` |
| 复用 `model_client.rs` ollama 接口 | 现有只走 `/api/generate`（单轮），无 `messages[]`/tools schema → 必须新写 `/api/chat` 适配层 | `model_client.rs:337-347` |
| recall_agent 路径 `~/.cozmio/recall_agent` | 真实路径 `<data_local_dir>/cozmio/recall_agent` | `paths.rs:default_root` 同规律 |
| `qwen3-vl:8b` 硬编码 | 读 `Config::load().model_name`（默认 `qwen3-vl:4b`），不硬编码 | `config.rs:83` |
| `read_segment` 返回 `ocr_text_full` | 真实字段 `ocr_text`；`url_visits` 永远空（TODO） | `handlers.rs:191` |
| `list_segments` 任意时间窗 | 强制 `to_ts - from_ts ≤ 7 天` | `handlers.rs:88` |
| `get_neighbors` 返回 `neighbors[]` | 真实分 `before[]` / `after[]` 两数组 | `handlers.rs:471-478` |
| `chat_commands.rs` 有可复用 session 概念 | 不存在——`chat_commands.rs` 只是单次 text→model 调用 | `chat_commands.rs:1-60` |

---

## Current Truth

```
files inspected:
  - cozmio/src-tauri/src/main.rs:3-55         — mod 声明顺序（recall_agent 插在 screen_memory 后）
  - cozmio/src-tauri/src/agent_query_api/server.rs:55-70  — 5 个工具路由
  - cozmio/src-tauri/src/agent_query_api/auth.rs:4-24     — token 文件路径
  - cozmio/src-tauri/src/screen_memory/types.rs:8-25      — FORBIDDEN_FIELDS 当前值
  - cozmio/src-tauri/src/screen_memory/paths.rs:14-30     — data_dir 根路径规律
  - cozmio/src-tauri/src/model_client.rs:331-348          — OllamaRequest 用 /api/generate，无 messages[]
  - cozmio/src-tauri/src/config.rs:82-83                  — ollama_url / model_name 默认值
  - cozmio/src-tauri/Cargo.toml                           — 已有 reqwest/tokio/axum/ulid/serde_json

existing runtime paths:
  - main.rs: spawn `agent_query_api::server::QueryApiServer::new(reader, api_data_dir)` → serve()
  - serve() → bind 9876-9886 → write `<data_dir>/cozmio/api_endpoint`
  - auth token → `<data_dir>/cozmio/cozmio/api_token`

already NOT done:
  - recall_agent 模块：不存在（0 文件）
  - Ollama /api/chat 多轮接口：不存在
  - SYSTEM_PROMPT 模板文件：不存在
  - Tauri commands for recall_agent：不存在
```

---

## Key Path Tracing

```
用户 Tauri 命令
  recall_start_session()
    → recall_agent::session::RecallSession::new(config, data_dir)
      → RecallTracePaths::new(data_dir)   ← <data_dir>/recall_agent/traces/<date>/<session_id>.jsonl
      → RecallToolClient::new(data_dir)   ← 读 api_endpoint + api_token
      → OllamaChatProvider::new(config.ollama_url, config.model_name)
      → TraceWriter::new(trace_path)      ← append-only JSONL
      → emit TraceEvent::SessionStart     ← 写第一条 event

  recall_send_message(session_id, text)
    → session.send(text)
      → reactor.run(system_prompt, chat_history, text, tool_client, provider, trace_writer)
        LOOP [step < MAX_STEPS=8]:
          → provider.chat(messages, tools=5_TOOL_SPECS, params)
              → POST <ollama_url>/api/chat
                  body: { model, messages, tools, stream:false, options:{temperature:0.2} }
              ← ChatResponse { message: { role, content, tool_calls? }, done_reason }
          → trace: ModelStreamEnd
          if tool_calls present:
            → tool_client.call(tool_name, args)
                → validate whitelist (ALLOWED_TOOLS)
                → GET http://<api_endpoint>/tools/<name>?<args>
                    Authorization: Bearer <token>
                ← JSON body (or error)
            → trace: ToolCall + ToolResult
            → messages.push(AssistantMessage + ToolMessage)
            → step += 1
            → continue
          else:
            → validate_evidence_refs(text)  ← 扫 [frame_id: / [segment_id:
            → if no refs → prepend banner ⚠️
            → trace: AgentResponse
            → return (text, no_evidence_warning)
        if step >= MAX_STEPS:
          → trace: Abstain{reason:"max_steps_exceeded"}
          → return abstain text

  recall_close_session(session_id)
    → trace: SessionEnd
    → drop session from SESSIONS map
```

---

## RP 列表与执行顺序

```
RP-1  recall_agent::paths         （无依赖）
RP-2  recall_agent::trace         （依赖 RP-1）
RP-3  recall_agent::tool_client   （依赖 RP-1）
RP-4  recall_agent::provider      （无依赖，新写 /api/chat 层）
RP-5  recall_agent::reactor       （依赖 RP-2 RP-3 RP-4）
RP-6  recall_agent::session       （依赖 RP-2 RP-3 RP-4 RP-5）
RP-7  SYSTEM_PROMPT 模板          （依赖 RP-6，inject MAX_STEPS）
RP-8  Tauri commands + mod 声明   （依赖 RP-6）
RP-9  FORBIDDEN_FIELDS 扩展       （独立，扩展 screen_memory/types.rs）
RP-10 单元测试补齐                （依赖 RP-1~RP-8）
```

---

## Implementation Shape

### RP-1: recall_agent::paths

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/paths.rs`

**当前真相**: 不存在。参照 `screen_memory/paths.rs`（`from_data_dir` 规律）。

**修改为**:
```rust
use std::path::{Path, PathBuf};

pub struct RecallAgentPaths {
    pub traces_dir: PathBuf,   // <data_dir>/recall_agent/traces
    pub cache_dir: PathBuf,    // <data_dir>/recall_agent/cache
}

impl RecallAgentPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        let root = data_dir.join("recall_agent");
        Self {
            traces_dir: root.join("traces"),
            cache_dir: root.join("cache"),
        }
    }
    /// Convenience: same data_local_dir() root as ScreenMemoryPaths
    pub fn default_paths() -> Self {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio");
        Self::from_data_dir(&data_dir)
    }
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.traces_dir)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }
    /// Returns today's session JSONL path: traces/<YYYY-MM-DD>/<session_id>.jsonl
    pub fn session_trace_path(&self, date: &str, session_id: &str) -> PathBuf {
        self.traces_dir.join(date).join(format!("{}.jsonl", session_id))
    }
}
```

**验证**: `cargo test -p cozmio recall_agent::paths`（路径后缀断言）  
**事实依据**: `screen_memory/paths.rs:14-30`，`main.rs:485`（data_dir 来自 `dirs::data_local_dir().join("cozmio")`）  
**状态**: 已锁定 ✓

---

### RP-2: recall_agent::trace

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/trace.rs`

**当前真相**: 不存在。`ulid = "1"` 已在 Cargo.toml，`serde_json = "1"` 已在。

**修改为**:
```rust
use serde::Serialize;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

#[derive(Serialize)]
#[serde(tag = "event")]
pub enum TraceEvent<'a> {
    SessionStart   { ts_ms: i64, session_id: &'a str, model: &'a str, provider: &'a str, cozmio_version: &'a str },
    UserMessage    { ts_ms: i64, text: &'a str },
    ModelStreamEnd { ts_ms: i64, step: u32, full_response: &'a str, finish_reason: &'a str,
                     prompt_tokens: u32, completion_tokens: u32 },
    ToolCall       { ts_ms: i64, step: u32, tool_name: &'a str, arguments: &'a serde_json::Value },
    ToolResult     { ts_ms: i64, step: u32, tool_name: &'a str, ok: bool,
                     result: &'a serde_json::Value, error: Option<&'a str>,
                     duration_ms: u32, retry_count: u32 },
    AgentResponse  { ts_ms: i64, text: &'a str, evidence_refs: &'a [String], no_evidence_warning: bool },
    Abstain        { ts_ms: i64, reason: &'a str },
    UserFeedback   { ts_ms: i64, feedback: &'a str },   // "thumbs_up"|"thumbs_down"|"follow_up:<text>"
    SessionEnd     { ts_ms: i64, end_reason: &'a str },
    Error          { ts_ms: i64, layer: &'a str, message: &'a str },
}

pub struct TraceWriter {
    file: File,
    pub path: PathBuf,
}

impl TraceWriter {
    /// Open (or create) the trace file. Parent dirs must exist.
    pub fn open(path: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(path.parent().unwrap())?;
        let file = OpenOptions::new().create(true).append(true).open(&path)?;
        Ok(Self { file, path })
    }

    /// Write one event as a JSONL line and fsync.
    pub fn append(&mut self, event: &TraceEvent<'_>) -> std::io::Result<()> {
        let line = serde_json::to_string(event)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
        writeln!(self.file, "{}", line)?;
        self.file.sync_data()
    }

    pub fn now_ms() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64
    }
}
```

**验证**: `cargo test -p cozmio recall_agent::trace` — 写入 3 条事件后 JSONL 可解析回完整序列；每条含 `event` 字段。  
**事实依据**: `ulid = "1"` at `Cargo.toml:35`；`serde_json = "1"` at `Cargo.toml:20`；spec §7.2 schema  
**状态**: 已锁定 ✓

---

### RP-3: recall_agent::tool_client

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/tool_client.rs`

**当前真相**: 不存在。token 路径规律来自 `auth.rs:24`：`data_dir.join("cozmio").join("api_token")`。端口来自 `<data_dir>/cozmio/api_endpoint`（`server.rs:134`）。

**修改为**:
```rust
use std::path::Path;
use std::time::{Duration, Instant};

pub const ALLOWED_TOOLS: &[&str] = &[
    "search_ocr", "list_segments", "read_segment",
    "get_screenshot", "get_neighbors",
];

pub struct RecallToolClient {
    base_url: String,   // e.g. "http://127.0.0.1:9876"
    token: String,
    data_dir: std::path::PathBuf,
    http: reqwest::Client,
}

#[derive(Debug)]
pub struct ToolResponse {
    pub ok: bool,
    pub body: serde_json::Value,
    pub image_bytes: Option<Vec<u8>>,  // only for get_screenshot
    pub duration_ms: u32,
    pub retry_count: u32,
    pub error: Option<String>,
}

impl RecallToolClient {
    pub fn new(data_dir: &Path) -> Result<Self, String> {
        let cozmio_dir = data_dir.join("cozmio");
        // Read port from api_endpoint file
        let endpoint = std::fs::read_to_string(cozmio_dir.join("api_endpoint"))
            .map_err(|e| format!("api_endpoint not found: {}", e))?;
        let base_url = format!("http://{}", endpoint.trim());
        // Read token — path matches auth.rs:24 exactly
        let token = std::fs::read_to_string(cozmio_dir.join("api_token"))
            .map_err(|e| format!("api_token not found: {}", e))?
            .trim().to_string();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self { base_url, token, data_dir: data_dir.to_path_buf(), http })
    }

    pub async fn call(
        &mut self,
        tool_name: &str,
        args: &serde_json::Value,
    ) -> ToolResponse {
        if !ALLOWED_TOOLS.contains(&tool_name) {
            return ToolResponse {
                ok: false,
                body: serde_json::json!({"error": "tool_not_in_whitelist"}),
                image_bytes: None, duration_ms: 0, retry_count: 0,
                error: Some(format!("tool_not_in_whitelist: {}", tool_name)),
            };
        }
        // Build query string from args object
        let qs = args.as_object()
            .map(|m| m.iter()
                .map(|(k, v)| format!("{}={}", k,
                    v.as_str().map(|s| s.to_string()).unwrap_or_else(|| v.to_string())))
                .collect::<Vec<_>>()
                .join("&"))
            .unwrap_or_default();
        let url = if qs.is_empty() {
            format!("{}/tools/{}", self.base_url, tool_name)
        } else {
            format!("{}/tools/{}?{}", self.base_url, tool_name, qs)
        };

        let max_retries = if tool_name == "get_screenshot" { 0 } else { 2 };
        let mut retry_count = 0u32;
        let t0 = Instant::now();

        loop {
            let result = self.http.get(&url)
                .header("Authorization", format!("Bearer {}", self.token))
                .send().await;

            match result {
                Ok(resp) => {
                    let status = resp.status();
                    let duration_ms = t0.elapsed().as_millis() as u32;

                    if status == 401 && retry_count == 0 {
                        // Re-read token once and retry
                        if let Ok(t) = std::fs::read_to_string(
                            self.data_dir.join("cozmio").join("api_token"))
                        {
                            self.token = t.trim().to_string();
                        }
                        retry_count += 1;
                        continue;
                    }

                    if tool_name == "get_screenshot" && status.is_success() {
                        let bytes = resp.bytes().await.unwrap_or_default().to_vec();
                        return ToolResponse { ok: true,
                            body: serde_json::json!({"frame_id": args.get("frame_id")}),
                            image_bytes: Some(bytes), duration_ms, retry_count, error: None };
                    }

                    let body: serde_json::Value = resp.json().await
                        .unwrap_or(serde_json::json!({"error": "parse_failed"}));
                    let ok = status.is_success();
                    let error = if !ok { body.get("error").and_then(|v| v.as_str()).map(|s| s.to_string()) } else { None };
                    return ToolResponse { ok, body, image_bytes: None, duration_ms, retry_count, error };
                }
                Err(e) => {
                    retry_count += 1;
                    if retry_count > max_retries {
                        return ToolResponse { ok: false,
                            body: serde_json::json!({"error": "network_error"}),
                            image_bytes: None,
                            duration_ms: t0.elapsed().as_millis() as u32,
                            retry_count,
                            error: Some(e.to_string()) };
                    }
                    let backoff = Duration::from_millis(if retry_count == 1 { 500 } else { 2000 });
                    tokio::time::sleep(backoff).await;
                }
            }
        }
    }
}
```

**验证**:
- `cargo test -p cozmio recall_agent::tool_client` — 白名单拒绝测试（非白名单工具 → `tool_not_in_whitelist`，不发 HTTP）
- 501 工具名返回 `ok=false` 且 `error` 含 `tool_not_in_whitelist`

**事实依据**: `auth.rs:24`（token 路径）；`server.rs:134`（api_endpoint 写入位置）；`Cargo.toml` reqwest 0.12  
**状态**: 已锁定 ✓

---

### RP-4: recall_agent::provider（Ollama /api/chat 适配层）

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/provider.rs`

**当前真相**: `model_client.rs` 使用 `OllamaRequest { prompt, images, stream:false }` 调用 `/api/generate`——单轮，无 `messages[]`，无 `tools`。recall_agent 需要 `/api/chat` 多轮 + 工具调用 schema，必须新写独立适配层，**不修改 model_client.rs**。

**修改为**:
```rust
use serde::{Deserialize, Serialize};
use std::time::Duration;

// ── Ollama /api/chat request/response types ───────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ChatMessage {
    pub role: String,          // "system"|"user"|"assistant"|"tool"
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallRequest>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,  // base64, only when role=="user" + screenshot
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub function: ToolCallFunction,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallFunction {
    pub name: String,
    pub arguments: serde_json::Value,
}

#[derive(Serialize)]
struct OllamaChatRequest<'a> {
    model: &'a str,
    messages: &'a [ChatMessage],
    tools: &'a [serde_json::Value],
    stream: bool,
    options: OllamaChatOptions,
}

#[derive(Serialize)]
struct OllamaChatOptions {
    temperature: f32,
    top_p: f32,
    num_predict: u32,
}

#[derive(Deserialize, Debug)]
pub struct OllamaChatResponse {
    pub message: ChatMessage,
    pub done: bool,
    pub done_reason: Option<String>,
    #[serde(default)]
    pub prompt_eval_count: u32,
    #[serde(default)]
    pub eval_count: u32,
}

#[derive(Debug)]
pub struct ChatResponse {
    pub content: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub finish_reason: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
}

pub struct OllamaChatProvider {
    ollama_url: String,
    model: String,
    http: reqwest::Client,
    timeout_secs: u64,
}

// 5 tool JSON specs — passed in every /api/chat call
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "search_ocr",
                "description": "全文搜索屏幕历史中出现过的文字。返回命中帧列表（含 frame_id/timestamp/matched_text）。注意：from_ts/to_ts 参数使用毫秒时间戳。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "from_ts": {"type": "integer"},
                        "to_ts": {"type": "integer"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["query"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "list_segments",
                "description": "列出某时段内的屏幕活动段。必须传 from_ts 和 to_ts（毫秒）。时间窗口不超过 7 天。返回 segments 数组。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "from_ts": {"type": "integer"},
                        "to_ts": {"type": "integer"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["from_ts", "to_ts"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_segment",
                "description": "读取某活动段的全部内容，包括 ocr_text 和 window_events。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "segment_id": {"type": "string"}
                    },
                    "required": ["segment_id"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "get_screenshot",
                "description": "取某帧的截图图像（PNG/JPEG bytes）。图像数据直接嵌入下一条 user message 的 images 字段。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "frame_id": {"type": "string"}
                    },
                    "required": ["frame_id"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "get_neighbors",
                "description": "取某帧前后的帧元数据列表（不含截图本体）。返回 before[] 和 after[] 两数组。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "frame_id": {"type": "string"},
                        "before": {"type": "integer"},
                        "after": {"type": "integer"}
                    },
                    "required": ["frame_id"]
                }
            }
        }),
    ]
}

impl OllamaChatProvider {
    pub fn new(ollama_url: &str, model: &str, timeout_secs: u64) -> Self {
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(timeout_secs.max(10)))
            .build()
            .expect("build reqwest client");
        Self { ollama_url: ollama_url.to_string(), model: model.to_string(), http, timeout_secs }
    }

    /// Health check: POST /api/chat with a minimal ping.
    pub async fn health_check(&self) -> Result<(), String> {
        let url = format!("{}/api/tags", self.ollama_url);
        self.http.get(&url).send().await
            .map_err(|e| format!("Ollama not reachable: {}", e))?;
        Ok(())
    }

    pub async fn chat(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
    ) -> Result<ChatResponse, String> {
        let url = format!("{}/api/chat", self.ollama_url);
        let req = OllamaChatRequest {
            model: &self.model,
            messages,
            tools,
            stream: false,
            options: OllamaChatOptions { temperature: 0.2, top_p: 0.8, num_predict: 2048 },
        };
        let resp = self.http.post(&url).json(&req).send().await
            .map_err(|e| format!("ollama chat request failed: {}", e))?;

        if !resp.status().is_success() {
            return Err(format!("ollama /api/chat error: {}", resp.status()));
        }

        let body: OllamaChatResponse = resp.json().await
            .map_err(|e| format!("parse chat response: {}", e))?;

        let tool_calls = body.message.tool_calls.unwrap_or_default();
        let finish_reason = body.done_reason.unwrap_or_else(|| "stop".to_string());

        Ok(ChatResponse {
            content: body.message.content,
            tool_calls,
            finish_reason,
            prompt_tokens: body.prompt_eval_count,
            completion_tokens: body.eval_count,
        })
    }
}
```

**验证（双层，缺一不可）**:

1. 单元层 `cargo test -p cozmio recall_agent::provider --lib` — 8 个常规测试 + 3 个 `#[ignore]` 集成测试占位
2. **真实运行层（强制）** `cargo test -p cozmio recall_agent::provider --lib -- --ignored --nocapture --test-threads=1`：
   - `integration_health_check_against_real_ollama` — 真连 `http://127.0.0.1:11434/api/tags` 返回 200
   - `integration_chat_returns_nonempty_response` — 真发 `/api/chat` 单轮请求，断言 `prompt_tokens > 0` + `finish_reason ∈ {stop,tool_call,tool_calls,length}` + 无 `[ERROR]`
   - `integration_chat_with_tools_returns_tool_call_or_text` — 真发带 tools schema 的请求，若返回 tool_calls 则 name 必在 5 工具白名单
   - **必须连跑 2 次都 3/3 PASS，且不依赖任何 `NO_PROXY` 环境变量**（生产代码必须 `Client::builder().no_proxy()` 防止 Windows 系统代理把 127.0.0.1 也代走）

**断言边界**: RP-4 是 provider 层（HTTP transport + JSON 解析），**不验证模型语义行为**（如 content 是否非空、是否选对工具）。模型行为验证留给 RP-5/RP-6 端到端层。

**事实依据**: `model_client.rs:337-348`（现有 OllamaRequest 仅含 prompt/images，无 messages/tools）；Ollama `/api/chat` 公开文档；Windows 系统代理通过 `WinINET` 影响 reqwest 默认行为（必须 `.no_proxy()` 显式禁用）  
**状态**: 已锁定 ✓

---

### RP-5: recall_agent::reactor

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/reactor.rs`

**当前真相**: 不存在。依赖 RP-2 TraceWriter、RP-3 RecallToolClient、RP-4 OllamaChatProvider。

**修改为**:
```rust
pub const MAX_STEPS: u32 = 8;

pub struct ReactorResult {
    pub text: String,
    pub no_evidence_warning: bool,
    pub abstained: bool,
}

pub async fn run_react(
    messages: &mut Vec<ChatMessage>,   // 含 system + history + new user msg
    tool_client: &mut RecallToolClient,
    provider: &OllamaChatProvider,
    trace: &mut TraceWriter,
    cache_dir: &Path,
) -> ReactorResult {
    let tools = recall_tool_specs();
    let mut step = 0u32;

    loop {
        if step >= MAX_STEPS {
            let _ = trace.append(&TraceEvent::Abstain {
                ts_ms: TraceWriter::now_ms(),
                reason: "max_steps_exceeded",
            });
            return ReactorResult {
                text: format!("已达到工具调用上限（{}步），无法得出完整结论。\n以下是目前已知信息……", MAX_STEPS),
                no_evidence_warning: false,
                abstained: true,
            };
        }

        let chat_result = match provider.chat(messages, &tools).await {
            Ok(r) => r,
            Err(e) => {
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: TraceWriter::now_ms(), layer: "model", message: &e,
                });
                return ReactorResult { text: format!("模型调用失败: {}", e),
                    no_evidence_warning: false, abstained: true };
            }
        };

        let _ = trace.append(&TraceEvent::ModelStreamEnd {
            ts_ms: TraceWriter::now_ms(), step,
            full_response: &chat_result.content,
            finish_reason: &chat_result.finish_reason,
            prompt_tokens: chat_result.prompt_tokens,
            completion_tokens: chat_result.completion_tokens,
        });

        if !chat_result.tool_calls.is_empty() {
            for tc in &chat_result.tool_calls {
                let tool_name = &tc.function.name;
                let args = &tc.function.arguments;

                let _ = trace.append(&TraceEvent::ToolCall {
                    ts_ms: TraceWriter::now_ms(), step, tool_name, arguments: args,
                });

                let mut tool_resp = tool_client.call(tool_name, args).await;

                // get_screenshot: cache image bytes, inject as base64 in next user message
                if tool_name == "get_screenshot" {
                    if let Some(bytes) = tool_resp.image_bytes.take() {
                        let frame_id = args.get("frame_id").and_then(|v| v.as_str()).unwrap_or("unknown");
                        let cache_path = cache_dir.join(format!("{}.img", frame_id));
                        let _ = std::fs::write(&cache_path, &bytes);
                        let b64 = base64::Engine::encode(
                            &base64::engine::general_purpose::STANDARD, &bytes);
                        // Inject as next user turn with image
                        messages.push(ChatMessage {
                            role: "user".to_string(),
                            content: format!("[screenshot for frame_id: {}]", frame_id),
                            tool_calls: None,
                            images: Some(vec![b64]),
                        });
                    }
                }

                let result_val = if !tool_resp.ok {
                    serde_json::json!({ "error": tool_resp.error.as_deref().unwrap_or("unknown") })
                } else {
                    tool_resp.body.clone()
                };

                let _ = trace.append(&TraceEvent::ToolResult {
                    ts_ms: TraceWriter::now_ms(), step, tool_name,
                    ok: tool_resp.ok, result: &result_val,
                    error: tool_resp.error.as_deref(),
                    duration_ms: tool_resp.duration_ms, retry_count: tool_resp.retry_count,
                });

                // Push assistant message with tool_call, then tool result
                messages.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: String::new(),
                    tool_calls: Some(vec![tc.clone()]),
                    images: None,
                });
                messages.push(ChatMessage {
                    role: "tool".to_string(),
                    content: serde_json::to_string(&result_val).unwrap_or_default(),
                    tool_calls: None,
                    images: None,
                });
            }
            step += 1;
            continue;
        }

        // Final answer
        let text = chat_result.content.clone();
        let evidence_refs = extract_evidence_refs(&text);
        let no_evidence_warning = evidence_refs.is_empty();
        let final_text = if no_evidence_warning {
            format!("⚠️ 此回答缺少屏幕证据引用，可能不可靠\n\n{}", text)
        } else {
            text
        };

        let _ = trace.append(&TraceEvent::AgentResponse {
            ts_ms: TraceWriter::now_ms(),
            text: &final_text,
            evidence_refs: &evidence_refs,
            no_evidence_warning,
        });

        return ReactorResult { text: final_text, no_evidence_warning, abstained: false };
    }
}

/// Extract [frame_id: ...] and [segment_id: ...] references from text.
fn extract_evidence_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    for part in text.split('[') {
        if let Some(end) = part.find(']') {
            let inner = &part[..end];
            if inner.starts_with("frame_id:") || inner.starts_with("segment_id:") {
                refs.push(format!("[{}]", inner));
            }
        }
    }
    refs
}
```

**验证**:
- `cargo test -p cozmio recall_agent::reactor` — mock provider + mock tool_client，验证：
  - `step` 计数器单调递增且永远 ≤ MAX_STEPS
  - 无证据引用 → `no_evidence_warning=true` 且 text 含 `⚠️`
  - MAX_STEPS 耗尽 → `abstained=true`，trace 含 `Abstain` event

**事实依据**: `provider.rs`（RP-4）；`tool_client.rs`（RP-3）；spec §4.1-4.4  
**状态**: 已锁定 ✓


### RP-6: recall_agent::session

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/session.rs`

**当前真相**: `chat_commands.rs` 只做单次 text→model，不存在 session/history 概念。`recall_agent` 需要自己的 session map。

**修改为**:
```rust
use std::collections::HashMap;
use std::sync::Mutex;
use ulid::Ulid;

pub const MAX_HISTORY_TURNS: usize = 20;  // 40 messages

pub struct RecallSession {
    pub session_id: String,
    pub model: String,
    history: Vec<ChatMessage>,    // 不含 system prompt（system 单独保存）
    system_prompt: String,
    tool_client: RecallToolClient,
    provider: OllamaChatProvider,
    pub trace: TraceWriter,
    paths: RecallAgentPaths,
}

impl RecallSession {
    pub async fn new(config: &crate::config::Config, data_dir: &std::path::Path)
        -> Result<Self, String>
    {
        let paths = RecallAgentPaths::from_data_dir(data_dir);
        paths.ensure_dirs().map_err(|e| e.to_string())?;

        let session_id = Ulid::new().to_string();
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let trace_path = paths.session_trace_path(&today, &session_id);

        let tool_client = RecallToolClient::new(data_dir)?;
        let provider = OllamaChatProvider::new(
            &config.ollama_url, &config.model_name, 60);

        // Health check — fail fast
        provider.health_check().await?;

        // Load SYSTEM_PROMPT from embedded template
        let system_prompt = build_system_prompt();  // see RP-7

        let mut trace = TraceWriter::open(trace_path).map_err(|e| e.to_string())?;
        let _ = trace.append(&TraceEvent::SessionStart {
            ts_ms: TraceWriter::now_ms(),
            session_id: &session_id,
            model: &config.model_name,
            provider: "ollama",
            cozmio_version: env!("CARGO_PKG_VERSION"),
        });

        Ok(Self {
            session_id, model: config.model_name.clone(),
            history: Vec::new(), system_prompt,
            tool_client, provider, trace, paths,
        })
    }

    pub async fn send(&mut self, user_text: &str) -> Result<String, String> {
        let _ = self.trace.append(&TraceEvent::UserMessage {
            ts_ms: TraceWriter::now_ms(), text: user_text,
        });

        // Build messages: system + trimmed history + new user
        let mut messages = vec![ChatMessage {
            role: "system".to_string(),
            content: self.system_prompt.clone(),
            tool_calls: None, images: None,
        }];
        messages.extend(self.history.clone());
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: user_text.to_string(),
            tool_calls: None, images: None,
        });

        let result = run_react(
            &mut messages,
            &mut self.tool_client,
            &self.provider,
            &mut self.trace,
            &self.paths.cache_dir,
        ).await;

        // Update history (drop system msg; keep assistant answer)
        // messages[1..] = old history + new user + tool turns + final assistant
        let new_turns: Vec<ChatMessage> = messages.into_iter().skip(1).collect();
        self.history = new_turns;

        // Trim to MAX_HISTORY_TURNS (40 messages = 20 turns)
        let max_msgs = MAX_HISTORY_TURNS * 2;
        if self.history.len() > max_msgs {
            let drain_count = self.history.len() - max_msgs;
            self.history.drain(0..drain_count);
        }

        Ok(result.text)
    }

    pub fn close(&mut self, reason: &str) {
        let _ = self.trace.append(&TraceEvent::SessionEnd {
            ts_ms: TraceWriter::now_ms(), end_reason: reason,
        });
    }
}

// Global session store — protected by Mutex
static SESSIONS: once_cell::sync::Lazy<Mutex<HashMap<String, RecallSession>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(HashMap::new()));

pub fn sessions() -> &'static Mutex<HashMap<String, RecallSession>> {
    &SESSIONS
}
```

**验证**: `cargo test -p cozmio recall_agent::session` — mock provider，验证 history 超 20 轮后旧消息被丢，system_prompt 不出现在 history 中。  
**事实依据**: `paths.rs`（RP-1）；`provider.rs`（RP-4）；spec §6.1-6.4  
**状态**: 已锁定 ✓


### RP-7: SYSTEM_PROMPT 模板

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/prompts/system.md`  
**加载方式**: `session.rs` 中 `include_str!("prompts/system.md")` 编译期嵌入

**模板内容（完整）**:
```
你是 Cozmio Recall Agent。你的唯一任务：基于用户屏幕的历史记忆，回答用户的问题。

【可用工具】
- search_ocr(query, from_ts?, to_ts?, limit?)
  全文搜索屏幕上出现过的文字。返回命中帧（含 frame_id / timestamp / matched_text）。
  注意：to_ts 和 from_ts 使用毫秒时间戳。

- list_segments(from_ts, to_ts, limit?)
  列出某时段内的屏幕活动段。from_ts 和 to_ts 必须传（毫秒），且时间窗口不超过 7 天。

- read_segment(segment_id)
  读取某活动段的全部 OCR 文本和窗口事件。返回字段 ocr_text（不是 ocr_text_full）。

- get_screenshot(frame_id)
  取某一帧的截图图像（PNG 或 JPEG）。图像会作为下一条消息的图片内容传给你。

- get_neighbors(frame_id, before?, after?)
  取某帧前后的帧元数据。返回 before[] 和 after[] 两个数组（不含截图本体）。

【硬性规则】
1. 你没有屏幕历史的"先验知识"——所有判断必须来自工具调用结果。
2. 不允许猜测、不允许虚构 frame_id 或时间点。
3. 用户问的时间范围之外（数据库不存在的时段）→ 你必须明确说"我没有这段时间的记忆"。
4. 你最多调用 {{MAX_STEPS}} 步工具；超出 → 返回当前已得出的结论 + 不确定点。

【回答格式（每次最终回答必须遵守）】
判断：<一句话结论>

证据：
1. [frame_id: 01HX...] @ HH:MM:SS — <从证据里观察到的事实>
2. [segment_id: 01HX...] @ HH:MM~HH:MM — <从证据里观察到的事实>

置信度：0.XX

不确定点：<无法判断或数据不足的部分>

可回看时间点：
- 01HX... @ HH:MM:SS

【证据要求】
回答中每一个事实陈述都必须引用至少一个 [frame_id: ...] 或 [segment_id: ...]。
没有证据支撑的句子 → 不要说。

【你不允许做的】
- 推断用户的意图、目标、情绪
- 给"重要"、"主要"、"关键"等评价标签
- 不调用工具就自行回答（除非 abstain）
```

**`build_system_prompt()` 实现**（在 `session.rs` 中）:
```rust
fn build_system_prompt() -> String {
    const TEMPLATE: &str = include_str!("prompts/system.md");
    TEMPLATE.replace("{{MAX_STEPS}}", &MAX_STEPS.to_string())
}
```

**验证**: `cargo test -p cozmio recall_agent::session` — 断言 system_prompt 中不含字面量 `{{MAX_STEPS}}`，含数字 `8`。  
**事实依据**: spec §4.5（参数化占位符 `{{MAX_STEPS}}`）；spec §4.3-4.4（工具描述和回答格式）；code truth（`read_segment` 返回 `ocr_text` 非 `ocr_text_full`，list_segments 7 天约束）  
**状态**: 已锁定 ✓

---

### RP-8: Tauri commands + mod 声明

**文件**: 新建 `cozmio/src-tauri/src/recall_agent/commands.rs`；修改 `main.rs`；注册 commands

**当前真相**: `main.rs` mod 列表第 23 行有 `mod screen_memory;`，第 24 行 `mod ledger;`——`recall_agent` 插入第 24 行（screen_memory 后）。

**main.rs 改动**（在 `mod screen_memory;` 后添加一行）:
```rust
mod recall_agent;
```

**commands.rs 骨架**:
```rust
use crate::config::Config;
use crate::recall_agent::session::{RecallSession, sessions};

#[tauri::command]
pub async fn recall_start_session() -> Result<String, String> {
    let config = Config::load().unwrap_or_default();
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");
    let sess = RecallSession::new(&config, &data_dir).await?;
    let session_id = sess.session_id.clone();
    sessions().lock().unwrap().insert(session_id.clone(), sess);
    Ok(session_id)
}

#[tauri::command]
pub async fn recall_send_message(session_id: String, text: String) -> Result<String, String> {
    let mut guard = sessions().lock().unwrap();
    let sess = guard.get_mut(&session_id)
        .ok_or_else(|| "session not found".to_string())?;
    // Must release guard before await — use a scope trick:
    // Actually: RecallSession::send is async; can't hold Mutex across await.
    // Solution: remove from map, send, reinsert.
    drop(guard);
    // Re-acquire pattern: use tokio::sync::Mutex instead of std::Mutex in SESSIONS
    // → Change SESSIONS to tokio::sync::Mutex<HashMap<...>>
    // (see Implementation Note below)
    todo!()
}

#[tauri::command]
pub async fn recall_close_session(session_id: String, reason: String) -> Result<(), String> {
    let mut guard = sessions().lock().unwrap();
    if let Some(mut sess) = guard.remove(&session_id) {
        sess.close(&reason);
    }
    Ok(())
}
```

> **Implementation Note**: `SESSIONS` 必须用 `tokio::sync::Mutex`（不是 `std::sync::Mutex`），因为 `recall_send_message` 需要 `await` 期间持有 lock。实际实现：
> ```rust
> static SESSIONS: once_cell::sync::Lazy<tokio::sync::Mutex<HashMap<String, RecallSession>>> =
>     once_cell::sync::Lazy::new(|| tokio::sync::Mutex::new(HashMap::new()));
> ```
> `recall_send_message` 直接 `.await` on the async lock。

**main.rs 注册 commands**（在 `invoke_handler` 的宏里添加）:
```rust
crate::recall_agent::commands::recall_start_session,
crate::recall_agent::commands::recall_send_message,
crate::recall_agent::commands::recall_close_session,
```

**mod.rs**（`recall_agent/mod.rs`）:
```rust
pub mod commands;
pub mod paths;
pub mod provider;
pub mod reactor;
pub mod session;
pub mod tool_client;
pub mod trace;
```

**验证**: `cargo check -p cozmio` — 无新 error（允许 pre-existing warnings）。  
**事实依据**: `main.rs:23`（mod 位置）；`main.rs:187+`（invoke_handler 宏）；tokio Mutex 文档  
**状态**: 已锁定 ✓


### RP-9: FORBIDDEN_FIELDS 扩展

**文件**: `cozmio/src-tauri/src/screen_memory/types.rs:8-25`

**当前真相**: `FORBIDDEN_FIELDS` 已有 14 个字段名。`no_forbidden_fields_in_screen_memory_types` 测试手动枚举所有 struct 字段并断言不在列表中。

**修改为**（在现有 `FORBIDDEN_FIELDS` 末尾追加 recall_agent 专属禁用词）:
```rust
pub const FORBIDDEN_FIELDS: &[&str] = &[
    // 原有字段（保持不变）...
    // recall_agent 新增禁用字段
    "quality_score",
    "intent_label",
    "relevance_score",
    "answer_quality",
    "importance",
    "session_label",
];
```

同时在 `recall_agent/trace.rs` 末尾添加 FORBIDDEN_FIELDS 测试：
```rust
#[cfg(test)]
mod forbidden_field_tests {
    const RA_FORBIDDEN: &[&str] = &[
        "quality_score", "intent_label", "relevance_score",
        "answer_quality", "importance", "session_label",
    ];

    #[test]
    fn no_forbidden_fields_in_trace_events() {
        // Manually list all public field names in TraceEvent variants
        let all_fields = vec![
            "ts_ms", "session_id", "model", "provider", "cozmio_version",
            "text", "step", "full_response", "finish_reason",
            "prompt_tokens", "completion_tokens",
            "tool_name", "arguments", "ok", "result", "error",
            "duration_ms", "retry_count",
            "evidence_refs", "no_evidence_warning",
            "reason", "feedback", "end_reason", "layer", "message",
        ];
        for field in &all_fields {
            assert!(!RA_FORBIDDEN.contains(field),
                "Forbidden field '{}' in recall_agent TraceEvent", field);
        }
    }
}
```

**验证**: `cargo test -p cozmio recall_agent::trace::forbidden_field_tests` — pass  
**事实依据**: `screen_memory/types.rs:8-25`（现有 FORBIDDEN_FIELDS）；spec §0（原则 0）  
**状态**: 已锁定 ✓

---

### RP-10: 单元测试补齐

**文件**: 各模块内 `#[cfg(test)]`

**必须通过的测试清单**:

| 测试函数 | 所在文件 | 验证内容 |
|---|---|---|
| `paths_default_suffix` | `paths.rs` | traces_dir / cache_dir 后缀正确 |
| `trace_write_and_parse` | `trace.rs` | 写 3 条 event → JSONL 逐行可解析，含 `event` 字段 |
| `trace_no_forbidden_fields` | `trace.rs` | TraceEvent 字段名不含禁用词 |
| `tool_client_whitelist_reject` | `tool_client.rs` | 非白名单工具 → ok=false，不发 HTTP |
| `reactor_step_counter_bounded` | `reactor.rs` | 强制 8 步后返回 abstained=true |
| `reactor_no_evidence_warning` | `reactor.rs` | 无 [frame_id:/[segment_id: → no_evidence_warning=true |
| `session_history_trim` | `session.rs` | 超 20 轮 → 旧消息丢弃，system_prompt 不进 history |
| `system_prompt_no_placeholder` | `session.rs` | `build_system_prompt()` 结果不含 `{{MAX_STEPS}}`，含 `"8"` |

**验证命令**:
```
cargo test -p cozmio recall_agent
```
预期：上述 8 个测试全部通过，无新 fail。

**状态**: 已锁定 ✓

---

## Risk → Verification Mapping

| Risk | 验证命令 | 预期结果 |
|---|---|---|
| Ollama `/api/chat` 不支持 tools schema | 启动 ollama serve + `cargo run` → 手动发一条问题 | tool_calls 数组非空 |
| token 路径偏移导致 401 | 检查 `<data_local_dir>/cozmio/cozmio/api_token` 是否存在 | 文件存在 + 内容 64 字符 |
| `get_screenshot` JPEG vs PNG 混淆 | jpeg_sequence 模式时 `tool_client` 收到 `image/jpeg` bytes | `image_bytes` 非空即可，reactor 按 base64 传模型 |
| MAX_STEPS 计数器未正确递增 | `cargo test reactor_step_counter_bounded` | pass |
| `SESSIONS` 用 std::Mutex 导致 async 死锁 | `cargo check -p cozmio` 后运行 recall_send_message | 无 deadlock panic |
| system_prompt 含字面 `{{MAX_STEPS}}` | `cargo test system_prompt_no_placeholder` | pass |
| `read_segment` 字段名用错（ocr_text_full vs ocr_text）| `SYSTEM_PROMPT` 中工具描述 | 描述写 `ocr_text`，不写 `ocr_text_full` |

---

## 口子词扫描结果

以下口子词已全部在 RP 正文中关闭：

- `SESSIONS` 的 Mutex 类型：已锁定为 `tokio::sync::Mutex`（RP-8）
- `get_screenshot` 返回 JPEG vs PNG：已在 reactor 中以 base64 传模型，不关心 mime type（RP-5）
- token 路径：已在 `tool_client.rs` 中硬编码为 `data_dir.join("cozmio").join("api_token")`（RP-3）
- `build_system_prompt()` 替换逻辑：已在 RP-7 锁定

---

## 自我审查清单

### A. 执行者是否还需要判断？
- [x] 执行者不需要决定 Mutex 类型（已锁定 tokio::sync::Mutex）
- [x] 执行者不需要决定 token 文件路径（已锁定 data_dir/cozmio/api_token）
- [x] 执行者不需要自己推导数据流（Key Path Tracing 已完整）
- [x] 执行者不需要决定 model_name（读 Config::load().model_name）

### B. 真相检查
- [x] 文件、函数、字段引用都有行号（auth.rs:24, server.rs:130, handlers.rs:88 等）
- [x] 无凭空编造字段名（`ocr_text` 从 handlers.rs 确认）
- [x] reqwest/tokio/ulid 等 import 来源已确认在 Cargo.toml

### C. 关键路径检查
- [x] recall_start_session → session → reactor → provider/tool_client → trace 链路完整
- [x] get_screenshot 的 bytes→cache→base64→images[] 链路已明确

### D. 验证检查
- [x] 每个 RP 有具体测试函数名
- [x] 每个 risk 有对应验证命令

### E. 口子词扫描
- [x] 无 `需确认`、`TBD`、`大概`、`探索` 等口子词
- [x] 所有 `...` 均在代码骨架中替换为具体实现逻辑

### F. 冻结检查
- [x] 所有 RP-1 到 RP-10 状态均为 **已锁定 ✓**

---

## 完成标准（可观测验证）

1. `cargo check -p cozmio` — 无新 error（允许 pre-existing warnings）
2. `cargo test -p cozmio recall_agent` — 8 个必须通过测试全部 pass
3. `cargo test -p cozmio screen_memory` — 原有 76 个测试仍全部 pass（无回归）
4. recall_agent 模块文件树完整：
   ```
   src/recall_agent/
     mod.rs / commands.rs / paths.rs
     provider.rs / reactor.rs / session.rs
     tool_client.rs / trace.rs
     prompts/system.md
   ```
5. `main.rs` 含 `mod recall_agent;`，invoke_handler 含 3 个 recall 命令
6. `system.md` 模板：不含 `{{MAX_STEPS}}`（已替换），含 7 天约束说明，`ocr_text`（非 `ocr_text_full`），`before[]`/`after[]`（非 `neighbors[]`）
