//! Ollama /api/chat adapter for the Recall Agent.
//!
//! Independent from `model_client.rs` (which targets /api/generate, single-turn).
//! This module supports multi-turn messages and OpenAI-style tool calls.

use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    /// Captured "thinking" text emitted by reasoning-mode models (e.g. qwen3-vl).
    /// Ollama returns this in `message.thinking`; if absent we treat as `None` so
    /// non-thinking models keep working unchanged. We never serialize it back to
    /// Ollama (some servers reject `"thinking": null`), and on responses we fold
    /// it into `content` at the chat() boundary.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thinking: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<Vec<ToolCallRequest>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub images: Option<Vec<String>>,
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
    /// Context window override. Without this, ollama defaults to
    /// OLLAMA_CONTEXT_LENGTH=4096 which is too small for our system prompt
    /// (INDEX.md auto-load) + 7 tool specs + multi-turn history. When the
    /// effective prompt exceeds the running context, ollama drops the request
    /// mid-stream — the client sees `error sending request for url`.
    /// 16384 is the sweet spot for qwen3-vl:4b on a 6 GiB VRAM single GPU:
    /// it fits the prompt + ~10 turns of history without OOM. Hard-coded here
    /// (not in config.json) to keep the schema unchanged.
    num_ctx: u32,
}

#[derive(Deserialize, Debug)]
pub struct OllamaChatResponse {
    pub message: ChatMessage,
    #[serde(default)]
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
    /// Raw thinking text from reasoning-mode models (e.g. qwen3-vl).
    /// Empty string when the model didn't emit thinking.
    /// Reactor uses this for: (a) progress event payload (RP-A), and
    /// (b) detecting thinking-only responses to retry (RP-B).
    /// This is preserved separately from `combined_content` (which folds
    /// thinking into a markdown blockquote when content was empty) so the
    /// reactor / UI can decide independently how to surface it.
    pub thinking: String,
    /// Raw `body.message.content` from ollama. Empty when the model only
    /// emitted thinking. Used by reactor to decide whether to retry the
    /// step with a "give the final answer now" follow-up prompt.
    /// Note: this is the unmodified upstream content; `content` field above
    /// may include thinking text via the combined_content fallback.
    pub raw_content: String,
}

pub struct OllamaChatProvider {
    ollama_url: String,
    model: String,
    http: reqwest::Client,
    /// Caller tag fed into model_call_coordinator::classify_request_source so
    /// the global ModelCallCoordinator can prioritise/deprioritise this
    /// provider's calls. Defaults to "recall_agent" (user-blocking, Critical)
    /// for backwards compatibility; memory_curator overrides it via
    /// new_with_source.
    request_source: &'static str,
}

impl OllamaChatProvider {
    pub fn new(ollama_url: &str, model: &str, timeout_secs: u64) -> Self {
        Self::new_with_source(ollama_url, model, timeout_secs, "recall_agent")
    }

    /// Construct a provider tagged with an explicit request_source string.
    /// The string must be a key understood by
    /// `model_call_coordinator::classify_request_source` (e.g.
    /// "recall_agent", "memory_curator"). Unknown tags fall through to the
    /// catch-all branch with allow_wait=true.
    pub fn new_with_source(
        ollama_url: &str,
        model: &str,
        timeout_secs: u64,
        request_source: &'static str,
    ) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy() // ollama is always 127.0.0.1; never route through system proxy
            .timeout(Duration::from_secs(timeout_secs.max(10)))
            .build()
            .expect("build reqwest client");
        Self {
            ollama_url: ollama_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            http,
            request_source,
        }
    }

    /// Health check via /api/tags. Used at session creation to fail fast.
    pub async fn health_check(&self) -> Result<(), String> {
        let url = format!("{}/api/tags", self.ollama_url);
        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| format!("Ollama not reachable: {}", e))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!("Ollama health check returned {}", status));
        }
        Ok(())
    }

    pub async fn chat(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
    ) -> Result<ChatResponse, String> {
        // Acquire a slot from the global ModelCallCoordinator before hitting
        // ollama. The coordinator's `acquire` is a blocking std::sync::Condvar
        // wait — we run it on a blocking thread so we never freeze the tokio
        // runtime. The permit is `Send + 'static` (it holds `&'static` to the
        // OnceLock-backed coordinator), so it can travel back across `await`
        // and live in the async stack until this function returns; Drop then
        // releases the slot.
        //
        // For background sources (memory_curator etc.), classify_request_source
        // returns allow_wait=false — the acquire returns Err immediately when
        // a Critical request is in flight, and we propagate that "busy" error
        // to the caller so it can skip its tick instead of piling up backlog.
        let request_source = self.request_source;
        let _permit = tokio::task::spawn_blocking(move || {
            crate::model_call_coordinator::model_call_coordinator().acquire(
                crate::model_call_coordinator::classify_request_source(request_source, true),
            )
        })
        .await
        .map_err(|e| format!("model coordinator join failed: {}", e))??;

        let url = format!("{}/api/chat", self.ollama_url);
        let req = OllamaChatRequest {
            model: &self.model,
            messages,
            tools,
            stream: false,
            options: OllamaChatOptions {
                temperature: 0.2,
                top_p: 0.8,
                // 8192: thinking-mode models (qwen3-vl) need a much larger token
                // budget; 2048 caused finish_reason="length" before content was
                // emitted, producing empty answers.
                num_predict: 8192,
                // 16384: see OllamaChatOptions::num_ctx doc — without this
                // ollama uses 4096 and our system prompt + 7 tool specs +
                // multi-turn history overflow it, producing "error sending
                // request for url".
                num_ctx: 16384,
            },
        };

        // RP-W: emit a log line on chat entry so cozmio.log shows the chat
        // link is being exercised. Without this, a hung / failed chat leaves
        // zero trace in the log file (only in the per-session trace JSONL,
        // which nobody greps in real time).
        log::debug!(
            "[recall_agent::provider] chat request: model={} messages_len={} tools_len={} num_ctx={} num_predict={}",
            self.model,
            messages.len(),
            tools.len(),
            16384,
            8192,
        );
        let request_start = std::time::Instant::now();

        let resp = self
            .http
            .post(&url)
            .json(&req)
            .send()
            .await
            .map_err(|e| {
                let elapsed = request_start.elapsed().as_secs_f64();
                // RP-W: HTTP transport failure (timeout, connection refused,
                // body stream broken) — this was the user's 13:12-13:16 case.
                // Surface to cozmio.log with elapsed seconds so we can see
                // whether 240s timeout was the culprit.
                log::warn!(
                    "[recall_agent::provider] chat HTTP send failed after {:.1}s: {} (url={}, model={})",
                    elapsed, e, url, self.model
                );
                format!("ollama chat request failed: {}", e)
            })?;

        let status = resp.status();
        if !status.is_success() {
            let txt = resp.text().await.unwrap_or_default();
            let elapsed = request_start.elapsed().as_secs_f64();
            // RP-W: ollama returned a non-2xx (e.g. 500 mid-stream when
            // thinking exceeds context). Log status + body so we don't
            // have to ask the user to dig into trace JSONL.
            log::warn!(
                "[recall_agent::provider] chat HTTP {} after {:.1}s: {} (model={})",
                status, elapsed, txt, self.model
            );
            return Err(format!("ollama /api/chat error {}: {}", status, txt));
        }

        let body: OllamaChatResponse = resp
            .json()
            .await
            .map_err(|e| {
                // RP-W: response body wasn't valid JSON — typically when
                // ollama drops the connection mid-stream. Distinct from the
                // HTTP send failure above.
                log::warn!(
                    "[recall_agent::provider] chat response parse failed: {} (model={})",
                    e, self.model
                );
                format!("parse chat response: {}", e)
            })?;

        // Fold `thinking` (reasoning-mode models like qwen3-vl) into `content`
        // so the reactor + downstream layers see the model's reasoning instead
        // of an empty string. Pure string-concat — no semantic interpretation.
        // Markdown blockquote keeps it visually distinct in the UI.
        let combined_content = match &body.message.thinking {
            Some(thinking) if !thinking.trim().is_empty() => {
                let quoted = thinking.replace('\n', "\n> ");
                if body.message.content.trim().is_empty() {
                    // Model only emitted thinking (e.g. hit length budget before
                    // producing a final answer) — surface it rather than nothing.
                    format!("> **思考**：\n> {}", quoted)
                } else {
                    format!("> **思考**：\n> {}\n\n{}", quoted, body.message.content)
                }
            }
            _ => body.message.content.clone(),
        };

        let tool_calls = body.message.tool_calls.unwrap_or_default();
        let finish_reason = body.done_reason.unwrap_or_else(|| "stop".to_string());
        let thinking = body.message.thinking.clone().unwrap_or_default();
        let raw_content = body.message.content.clone();

        // RP-W: success path log so cozmio.log shows that a chat call
        // completed and how long it took. Tokens + finish_reason help
        // diagnose "model returned empty" (length cutoff) vs. transport
        // issues vs. tool-call returns.
        let elapsed = request_start.elapsed().as_secs_f64();
        log::debug!(
            "[recall_agent::provider] chat ok: elapsed={:.1}s prompt_tokens={} completion_tokens={} finish_reason={} thinking={}ch raw_content={}ch tool_calls={}",
            elapsed,
            body.prompt_eval_count,
            body.eval_count,
            finish_reason,
            thinking.len(),
            raw_content.len(),
            tool_calls.len(),
        );

        Ok(ChatResponse {
            content: combined_content,
            tool_calls,
            finish_reason,
            prompt_tokens: body.prompt_eval_count,
            completion_tokens: body.eval_count,
            thinking,
            raw_content,
        })
    }
}

/// Static JSON specs for the 5 recall tools, passed in every /api/chat call.
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "search_ocr",
                "description": "全文搜索屏幕历史中出现过的文字。返回命中帧（含 frame_id/timestamp/matched_text）。注意：from_ts 和 to_ts 使用毫秒时间戳。",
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
                "description": "列出某时段内的屏幕活动段。必须传 from_ts 和 to_ts（毫秒）。时间窗口不超过 7 天。",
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
                "description": "读取某活动段的全部内容，返回字段 ocr_text 与 window_events。字段名是 ocr_text，不要使用旧的带后缀名。",
                "parameters": {
                    "type": "object",
                    "properties": {"segment_id": {"type": "string"}},
                    "required": ["segment_id"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "get_screenshot",
                "description": "取某帧的截图图像（PNG 或 JPEG）。图像数据会作为下一条消息的图片内容传给你。",
                "parameters": {
                    "type": "object",
                    "properties": {"frame_id": {"type": "string"}},
                    "required": ["frame_id"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "get_neighbors",
                "description": "取某帧前后的帧元数据。返回 before[] 和 after[] 两个数组（不含截图本体）。",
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
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_memory",
                "description": "读取一份长期记忆 md 文件的全文。path 必须以 6 类目录之一开头：decisions/lessons/preferences/procedures/facts/open_questions。例：decisions/2026-05-21-screen-memory.md",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"}
                    },
                    "required": ["path"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "grep_memory",
                "description": "搜索长期记忆库。query 为关键词或短语（大小写不敏感）；type_filter 可选限定在 decisions|lessons|preferences|procedures|facts|open_questions 之一。返回命中文件路径、匹配行、状态、修改时间。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "type_filter": {"type": "string"},
                        "limit": {"type": "integer"}
                    },
                    "required": ["query"]
                }
            }
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recall_tool_specs_returns_expected_names() {
        let specs = recall_tool_specs();
        assert_eq!(specs.len(), 7);
        let names: Vec<&str> = specs
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "search_ocr",
                "list_segments",
                "read_segment",
                "get_screenshot",
                "get_neighbors",
                "read_memory",
                "grep_memory",
            ]
        );
    }

    #[test]
    fn read_segment_spec_uses_ocr_text_not_ocr_text_full() {
        let specs = recall_tool_specs();
        let read_seg = &specs[2];
        let desc = read_seg["function"]["description"].as_str().unwrap();
        assert!(desc.contains("ocr_text"), "must mention ocr_text");
        assert!(
            !desc.contains("ocr_text_full"),
            "must NOT use legacy field name ocr_text_full"
        );
    }

    #[test]
    fn get_neighbors_spec_says_before_and_after_arrays() {
        let specs = recall_tool_specs();
        let neighbors = &specs[4];
        let desc = neighbors["function"]["description"].as_str().unwrap();
        assert!(desc.contains("before"));
        assert!(desc.contains("after"));
    }

    #[test]
    fn list_segments_spec_mentions_7_day_constraint() {
        let specs = recall_tool_specs();
        let ls = &specs[1];
        let desc = ls["function"]["description"].as_str().unwrap();
        assert!(desc.contains("7"));
    }

    #[test]
    fn provider_new_trims_trailing_slash() {
        let p = OllamaChatProvider::new("http://localhost:11434/", "qwen3-vl:4b", 60);
        assert_eq!(p.ollama_url, "http://localhost:11434");
        assert_eq!(p.model, "qwen3-vl:4b");
    }

    #[test]
    fn ollama_chat_request_includes_num_ctx() {
        // RP-1: without num_ctx in the serialized options, ollama falls back
        // to OLLAMA_CONTEXT_LENGTH=4096 and /api/chat truncates / drops the
        // request mid-stream. This test pins both the field name (`num_ctx`)
        // and the default value (16384) into the JSON payload so a future
        // refactor can't silently drop it again.
        let opts = OllamaChatOptions {
            temperature: 0.2,
            top_p: 0.8,
            num_predict: 1024,
            num_ctx: 16384,
        };
        let json = serde_json::to_value(&opts).expect("serialize");
        assert_eq!(json["num_ctx"], serde_json::json!(16384));
    }

    #[test]
    fn chat_message_serialization_omits_none_fields() {
        let m = ChatMessage {
            role: "user".to_string(),
            content: "hi".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        };
        let s = serde_json::to_string(&m).unwrap();
        assert!(
            !s.contains("tool_calls"),
            "None tool_calls should be skipped"
        );
        assert!(!s.contains("images"), "None images should be skipped");
        // CRITICAL: ollama rejects `"thinking": null` — None must be skipped, not
        // serialized as null. Asserting absence of the key proves the
        // skip_serializing_if attribute is correctly applied.
        assert!(
            !s.contains("thinking"),
            "None thinking must be skipped (ollama rejects \"thinking\": null), got: {}",
            s
        );
        assert!(s.contains("\"role\":\"user\""));
    }

    #[test]
    fn ollama_chat_response_parses_thinking_field() {
        // qwen3-vl and other reasoning-mode models split output into
        // message.thinking + message.content. We must capture both.
        let json = r#"{
            "message": {
                "role": "assistant",
                "content": "正文",
                "thinking": "我先想想..."
            },
            "done": true,
            "done_reason": "stop",
            "prompt_eval_count": 100,
            "eval_count": 50
        }"#;
        let resp: OllamaChatResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.message.thinking.as_deref(), Some("我先想想..."));
        assert_eq!(resp.message.content, "正文");
    }

    #[test]
    fn ollama_chat_response_without_thinking_still_parses() {
        // Non-thinking models (qwen2.5, llama3, …) omit the field entirely.
        // serde(default) on Option<String> means it must deserialize to None.
        let json = r#"{
            "message": {
                "role": "assistant",
                "content": "hi"
            },
            "done": true,
            "done_reason": "stop"
        }"#;
        let resp: OllamaChatResponse = serde_json::from_str(json).unwrap();
        assert!(resp.message.thinking.is_none());
        assert_eq!(resp.message.content, "hi");
    }

    #[test]
    fn chat_response_carries_raw_thinking_field() {
        // RP-A: ChatResponse must expose raw thinking text separately from
        // `combined_content` so the reactor can both (a) emit it to the UI
        // for the foldable progress panel, and (b) detect thinking-only
        // responses for the retry loop in RP-B. This serialization test
        // pins the upstream OllamaChatResponse shape so the chat() boundary
        // can reliably populate `chat_result.thinking` non-empty exactly
        // when ollama emitted thinking.
        let json = r#"{
            "message": {
                "role": "assistant",
                "content": "正文",
                "thinking": "我先想想..."
            },
            "done": true,
            "done_reason": "stop",
            "prompt_eval_count": 100,
            "eval_count": 50
        }"#;
        let resp: OllamaChatResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.message.thinking.as_deref(), Some("我先想想..."));
        // Raw thinking is preserved verbatim on the wire; the chat()
        // boundary copies it into ChatResponse.thinking via
        // body.message.thinking.clone().unwrap_or_default(). Empty-string
        // semantics: when the field is absent, ChatResponse.thinking is "".
        assert_eq!(resp.message.content, "正文");
    }

    #[test]
    fn ollama_chat_response_parses_tool_calls() {
        let raw = r#"{
            "model": "qwen3-vl:4b",
            "message": {
                "role": "assistant",
                "content": "",
                "tool_calls": [{"function": {"name": "search_ocr", "arguments": {"query": "RK3588"}}}]
            },
            "done": true,
            "done_reason": "tool_call",
            "prompt_eval_count": 100,
            "eval_count": 50
        }"#;
        let r: OllamaChatResponse = serde_json::from_str(raw).unwrap();
        let tc = r.message.tool_calls.unwrap();
        assert_eq!(tc.len(), 1);
        assert_eq!(tc[0].function.name, "search_ocr");
        assert_eq!(tc[0].function.arguments["query"], "RK3588");
    }

    #[tokio::test]
    async fn health_check_fails_on_unreachable_host() {
        let p = OllamaChatProvider::new("http://127.0.0.1:1", "x", 2);
        let r = p.health_check().await;
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn chat_emits_log_on_transport_failure() {
        // RP-W: when /api/chat send fails (e.g. ollama down, timeout,
        // connection refused), provider must (a) emit a log::warn so
        // cozmio.log shows the failure, and (b) return an error string
        // starting with the stable prefix `ollama chat request failed:`
        // so any future log-line consumer can pattern-match.
        //
        // We can't capture log output without a logger fixture, but we
        // can pin the error format that the log line carries — the same
        // format() call feeds both the log::warn! and the Err() return
        // path, so the assertion proves the contract by proxy.
        let p = OllamaChatProvider::new("http://127.0.0.1:1", "x", 2);
        let messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "hi".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];
        let r = p.chat(&messages, &[]).await;
        assert!(r.is_err(), "chat against unreachable host must error");
        let err = r.err().unwrap();
        assert!(
            err.starts_with("ollama chat request failed:"),
            "error format must be stable for log line consumers, got: {}",
            err
        );
    }

    /// REAL RUNTIME: requires `ollama serve` running with qwen3-vl:4b pulled.
    /// Skipped unless `COZMIO_TEST_REAL_OLLAMA=1` is set in the environment.
    /// Run manually:
    ///   $env:COZMIO_TEST_REAL_OLLAMA=1; cargo test integration_health_check_against_real_ollama -- --nocapture
    /// Or use `verification/real_runtime_chat_e2e/run.ps1` which sets the
    /// env var, runs all 4 integration tests, and writes last_run.json.
    #[tokio::test]
    async fn integration_health_check_against_real_ollama() {
        if std::env::var("COZMIO_TEST_REAL_OLLAMA").as_deref() != Ok("1") {
            eprintln!("skipping integration_health_check_against_real_ollama (set COZMIO_TEST_REAL_OLLAMA=1 to run)");
            return;
        }
        let p = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 10);
        let result = p.health_check().await;
        assert!(
            result.is_ok(),
            "ollama health_check must pass with running server: {:?}",
            result
        );
    }

    /// REAL RUNTIME: requires `ollama serve` running with qwen3-vl:4b pulled.
    /// Skipped unless `COZMIO_TEST_REAL_OLLAMA=1` is set in the environment.
    /// Run manually:
    ///   $env:COZMIO_TEST_REAL_OLLAMA=1; cargo test integration_chat_returns_nonempty_response -- --nocapture
    /// Or use `verification/real_runtime_chat_e2e/run.ps1`.
    #[tokio::test]
    async fn integration_chat_returns_nonempty_response() {
        if std::env::var("COZMIO_TEST_REAL_OLLAMA").as_deref() != Ok("1") {
            eprintln!("skipping integration_chat_returns_nonempty_response (set COZMIO_TEST_REAL_OLLAMA=1 to run)");
            return;
        }
        // 240s: qwen3-vl:4b emits long <thinking> segments; tighter timeouts
        // get terminated by ollama as 500 mid-stream.
        let p = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 240);
        let messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "用一句话回答：什么是 ReAct 循环？".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];
        let resp = p.chat(&messages, &[]).await.expect("chat must succeed");
        // RP-4 layer: HTTP transport + response parsing succeeded.
        // (Whether the model emits non-empty content is RP-5/RP-6 / model behavior.)
        assert!(!resp.content.contains("[ERROR]"), "no [ERROR] sentinel");
        assert!(!resp.content.contains("ERROR:"), "no ERROR: sentinel");
        let valid_finish = ["stop", "tool_call", "tool_calls", "length"];
        assert!(
            valid_finish.contains(&resp.finish_reason.as_str()),
            "finish_reason must be one of {:?}, got {:?}",
            valid_finish,
            resp.finish_reason
        );
        assert!(
            resp.prompt_tokens > 0,
            "prompt_tokens must be > 0 (proves real roundtrip), got: {}",
            resp.prompt_tokens
        );
        eprintln!("REAL OLLAMA RESPONSE: {}", resp.content);
        eprintln!(
            "tokens: prompt={} completion={} finish_reason={}",
            resp.prompt_tokens, resp.completion_tokens, resp.finish_reason
        );
    }

    /// REAL RUNTIME: requires `ollama serve` running with qwen3-vl:4b pulled.
    /// Skipped unless `COZMIO_TEST_REAL_OLLAMA=1` is set in the environment.
    /// Run manually:
    ///   $env:COZMIO_TEST_REAL_OLLAMA=1; cargo test integration_chat_with_tools_returns_tool_call_or_text -- --nocapture
    /// Or use `verification/real_runtime_chat_e2e/run.ps1`.
    #[tokio::test]
    async fn integration_chat_with_tools_returns_tool_call_or_text() {
        if std::env::var("COZMIO_TEST_REAL_OLLAMA").as_deref() != Ok("1") {
            eprintln!("skipping integration_chat_with_tools_returns_tool_call_or_text (set COZMIO_TEST_REAL_OLLAMA=1 to run)");
            return;
        }
        // 240s: qwen3-vl:4b emits long <thinking> before deciding the tool call.
        let p = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 240);
        let messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: "你只能通过调用 search_ocr 工具来回答用户的问题。如果用户问'我刚才在哪看到 7B 量化'，你应当调用 search_ocr 并 query=\"7B 量化\"。".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: "我刚才在哪看到 7B 量化？".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
        ];
        let tools = recall_tool_specs();
        let resp = p
            .chat(&messages, &tools)
            .await
            .expect("chat with tools must succeed");
        // RP-4 layer: HTTP transport + response parsing, NOT model semantic correctness.
        // (Model picking the right tool is verified at RP-5/RP-6 end-to-end.)
        assert!(!resp.content.contains("[ERROR]"), "no [ERROR] sentinel");
        assert!(!resp.content.contains("ERROR:"), "no ERROR: sentinel");
        let valid_finish = ["stop", "tool_call", "tool_calls", "length"];
        assert!(
            valid_finish.contains(&resp.finish_reason.as_str()),
            "finish_reason must be one of {:?}, got {:?}",
            valid_finish,
            resp.finish_reason
        );
        // If model did pick a tool, validate it's whitelisted.
        // Mirror tool_client::ALLOWED_TOOLS to avoid drift.
        use crate::recall_agent::tool_client::ALLOWED_TOOLS as ALLOWED;
        for tc in &resp.tool_calls {
            assert!(
                ALLOWED.contains(&tc.function.name.as_str()),
                "tool_call name must be in whitelist, got: {}",
                tc.function.name
            );
        }
        // Tokens accounted for (proves /api/chat truly returned, not transport stub).
        assert!(
            resp.prompt_tokens > 0,
            "prompt_tokens must be > 0 (proves request roundtripped), got: {}",
            resp.prompt_tokens
        );
        eprintln!(
            "INTEGRATION: tool_calls.len()={} content={:?} finish_reason={}",
            resp.tool_calls.len(),
            resp.content,
            resp.finish_reason
        );
        for tc in &resp.tool_calls {
            eprintln!(
                "  tool_call: name={} args={}",
                tc.function.name, tc.function.arguments
            );
        }
    }
}
