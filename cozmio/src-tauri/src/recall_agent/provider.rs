//! Ollama /api/chat adapter for the Recall Agent.
//!
//! Independent from `model_client.rs` (which targets /api/generate, single-turn).
//! This module supports multi-turn messages and OpenAI-style tool calls.
//!
//! Streaming model:
//! - We always issue `stream=true` to /api/chat. ollama returns one
//!   newline-delimited JSON object per chunk; the final object carries
//!   `done=true` plus prompt_eval_count / eval_count.
//! - The client-side wall-clock `timeout(...)` builder option is intentionally
//!   NOT set on `reqwest::Client`: ollama itself has no timeout concept and
//!   "the model is still thinking" is not a failure mode. Multi-step ReAct
//!   loops with long memory regularly exceed any bounded duration. Instead,
//!   we enforce a per-chunk heartbeat (HEARTBEAT_TIMEOUT) inside `chat()`:
//!   if no chunk arrives for HEARTBEAT_TIMEOUT, we abort the read.
//! - Callers that want incremental UI updates pass a `ChatChunkSink`; the
//!   reactor uses this to emit `model_chunk` progress events. Non-streaming
//!   callers (warmup, health_check_chat in state_commands, memory_curator)
//!   keep the original 2-arg `chat()` shape — it just internally delegates
//!   to the streaming implementation with a NoopChatChunkSink.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::config::Config;

/// No chunk has been observed for this long → abort the stream.
///
/// Bounded inactivity, NOT bounded total time. ollama emits at least one
/// chunk every few hundred ms while a model is genuinely producing tokens
/// (even during pure thinking the token stream is alive). 60s of zero
/// chunks means the upstream is genuinely stuck (process pause, OOM
/// recovery, broken pipe) and the user should see an error rather than
/// stare at a frozen "thinking" spinner forever.
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(60);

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
    ///
    /// 8192: 6 GiB 单卡 sweet spot。num_ctx 决定 ollama 在 GPU 上为 KV cache
    /// 预分配多少 token 槽位（按 num_ctx 全开，不按实际 prompt size）。真实
    /// prompt 估算：system.md ~1500 + 7 工具 spec ~800 + 用户消息 + 多轮工具
    /// 结果回灌 ~3000 = ~5300 tokens；留 2900 tokens 给回答。比 4096 多容
    /// 多轮 ReAct，比 16384 节省 ~500 MB 显存让 OCR 不再抢 GPU。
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

/// Why the model stream ended. Computed by `compute_chat_status` at the
/// end of `chat_with_chunks` and inspected by the reactor to decide
/// whether the step represents real progress, a needs-tools turn, a
/// length truncation, or an empty / interrupted completion.
///
/// Per spec `2026-05-26-recall-agent-loop-tool-fault-anchor.md` §3.2:
/// "tool_calls=[] AND content=\"\" → EmptyCompletion" — independent of
/// whether the model emitted thinking text. Thinking is preserved in
/// `ChatResponse.thinking` and the trace, but is NOT a substitute for
/// content. v2 RP-5 deliberately drops the old "thinking-only retry"
/// path: code does not nudge the model to "give the final answer now".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatResponseStatus {
    /// Model produced content (final answer text). The normal case.
    Complete,
    /// Model requested one or more tool calls. The reactor must execute
    /// them and feed the results back on the next turn.
    ToolCallsRequested,
    /// `finish_reason == "length"`: the model was cut off by the
    /// `num_predict` budget. Content may still be present (just
    /// truncated) — reactor falls through to the normal final-answer
    /// path after logging the warning.
    LengthLimitReached,
    /// `content == "" AND tool_calls.is_empty()` (regardless of
    /// thinking / completion_tokens). Treated as an upstream anomaly:
    /// stream interruption, model 0-token stop, proxy hiccup, etc.
    /// Reactor must abstain (transparent error transport — never fake
    /// a "completed" empty answer).
    EmptyCompletion { details: String },
}

#[derive(Debug)]
pub struct ChatResponse {
    /// Why the stream ended; see [`ChatResponseStatus`]. Populated by
    /// [`compute_chat_status`] before constructing the response.
    pub status: ChatResponseStatus,
    /// Raw model content text (post-stream aggregate). Per anchor spec
    /// §5.1 + v2 RP-8: this is the unmodified `accumulated_content` from
    /// the upstream stream — the provider does NOT fold thinking into
    /// it. Thinking text travels in `thinking` and reaches the UI via
    /// `model_chunk` progress events / the foldable panel; it never
    /// disguises itself as a model answer.
    pub content: String,
    pub tool_calls: Vec<ToolCallRequest>,
    pub finish_reason: String,
    pub prompt_tokens: u32,
    pub completion_tokens: u32,
    /// Raw thinking text from reasoning-mode models (e.g. qwen3-vl,
    /// gemini-3-flash with reasoning enabled). Empty when the model
    /// didn't emit thinking. Reactor mirrors it to the UI via
    /// `model_chunk` progress events (kind=thinking) so the user can
    /// inspect the reasoning trace in a foldable panel; the trace
    /// JSONL also records it. Per v2 RP-5, thinking is NOT used to
    /// fabricate content — empty `content` + empty `tool_calls` always
    /// becomes `EmptyCompletion`, regardless of thinking length.
    pub thinking: String,
    /// Mirror of `content` for backwards compatibility with callers
    /// that distinguished "raw upstream content" from a synthesized
    /// markdown blockquote. With v2 RP-8 the two are identical (the
    /// blockquote fallback was removed); this field is kept to avoid
    /// breaking the public struct shape and the existing trace fields.
    pub raw_content: String,
}
///
/// Decision order (first match wins):
/// 1. `tool_calls` non-empty → `ToolCallsRequested` (regardless of
///    finish_reason; ollama sometimes emits `stop` alongside tool calls).
/// 2. `finish_reason == "length"` → `LengthLimitReached`.
/// 3. `content` empty (after trim) AND `tool_calls` empty →
///    `EmptyCompletion`. Thinking is logged in `details` for debug but
///    does NOT change the outcome (anchor spec §3.2 + v2 RP-5).
/// 4. Otherwise → `Complete`.
pub(crate) fn compute_chat_status(
    tool_calls: &[ToolCallRequest],
    finish_reason: &str,
    completion_tokens: u32,
    content: &str,
    thinking: &str,
) -> ChatResponseStatus {
    if !tool_calls.is_empty() {
        return ChatResponseStatus::ToolCallsRequested;
    }
    if finish_reason == "length" {
        return ChatResponseStatus::LengthLimitReached;
    }
    if content.trim().is_empty() {
        return ChatResponseStatus::EmptyCompletion {
            details: format!(
                "content empty + no tool_calls; thinking={}ch, completion_tokens={}, finish_reason={}",
                thinking.chars().count(),
                completion_tokens,
                finish_reason,
            ),
        };
    }
    ChatResponseStatus::Complete
}

/// Streaming NDJSON chunk shape from ollama `/api/chat` with `stream=true`.
///
/// Every line is a JSON object. Most carry incremental `message.thinking`
/// and/or `message.content` deltas. The final line carries `done=true`
/// plus `done_reason`, `prompt_eval_count`, `eval_count`. Tool-call shapes
/// usually only appear in non-streaming mode, but ollama versions vary —
/// we accept it on streaming too and use the latest set seen.
#[derive(Deserialize, Debug)]
struct OllamaChatStreamChunk {
    /// Some lines carry no `message` (defensive — never observed in practice).
    #[serde(default)]
    message: Option<ChatMessage>,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    done_reason: Option<String>,
    #[serde(default)]
    prompt_eval_count: Option<u32>,
    #[serde(default)]
    eval_count: Option<u32>,
}

/// One delta from the streaming `/api/chat` body.
///
/// Borrowed string — the lifetime is tied to the parsed NDJSON line so the
/// sink does not have to allocate per chunk. Sinks that need to retain the
/// text past the callback must clone it themselves.
#[derive(Debug, Clone, Copy)]
pub struct ChatChunk<'a> {
    pub kind: ChatChunkKind,
    pub text: &'a str,
}

/// Whether a chunk is reasoning-mode thinking text or final answer content.
///
/// qwen3-vl emits thinking and content interleaved or sequentially —
/// either way each chunk is unambiguously one or the other on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChatChunkKind {
    Thinking,
    Content,
}

/// Real-time receiver for streaming chat deltas.
///
/// `on_chunk` is invoked synchronously inside the streaming loop, once per
/// thinking/content delta in the NDJSON body. Implementations MUST be
/// non-blocking and best-effort: any failure (channel closed, serialization
/// error) is the sink's problem to log; the chat() loop never aborts because
/// of a failed emit. This mirrors the trace JSONL contract — the on-disk
/// trace is canonical, the UI sink is lossy.
///
/// `Send + Sync` because the reactor holds `&mut dyn ChatChunkSink` across
/// `.await` and may be polled on a worker thread.
pub trait ChatChunkSink: Send + Sync {
    fn on_chunk(&mut self, chunk: ChatChunk<'_>);
}

/// No-op sink for callers that just want the aggregated `ChatResponse` and
/// don't care about per-chunk progress (warmup / health_check / curator /
/// tests). Backward-compat `chat(messages, tools)` shim wraps this.
pub struct NoopChatChunkSink;
impl ChatChunkSink for NoopChatChunkSink {
    fn on_chunk(&mut self, _chunk: ChatChunk<'_>) {}
}

/// Abstraction over chat model providers (Ollama, OpenAI-compatible, etc.).
///
/// Implementors handle the transport layer (HTTP, streaming, tool-call parsing)
/// while the reactor and session code stay provider-agnostic.
#[async_trait]
pub trait ChatProvider: Send + Sync {
    /// Streaming chat: `sink.on_chunk` fires per NDJSON delta; returns
    /// aggregated `ChatResponse` when the stream ends.
    async fn chat_with_chunks(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
        sink: &mut dyn ChatChunkSink,
    ) -> Result<ChatResponse, String>;

    /// Liveness probe. Used at session creation to fail fast.
    async fn health_check(&self) -> Result<(), String>;

    /// Stable identifier for the provider kind (e.g. "ollama", "openai").
    fn provider_type(&self) -> &'static str;
}

/// Factory: create a boxed `ChatProvider` from application config.
///
/// Dispatches on `config.provider_type`:
/// - `"ollama"` → `OllamaChatProvider`
/// - `"openai_compatible"` → validates config fields, returns `OpenAICompatibleProvider`
pub fn create_provider(config: &Config) -> Result<Box<dyn ChatProvider>, String> {
    match config.provider_type.as_str() {
        "ollama" => Ok(Box::new(OllamaChatProvider::new(
            &config.ollama_url,
            &config.model_name,
            600,
        ))),
        "openai_compatible" => {
            if config.cloud_api_key.is_empty() {
                return Err("cloud_api_key is required for openai_compatible provider".into());
            }
            if config.cloud_endpoint.is_empty() {
                return Err("cloud_endpoint is required for openai_compatible provider".into());
            }
            Ok(Box::new(OpenAICompatibleProvider::new(
                &config.cloud_endpoint,
                &config.cloud_api_key,
                &config.cloud_model,
            )))
        }
        other => Err(format!("unknown provider_type: {}", other)),
    }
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
    ///
    /// `timeout_secs` is ACCEPTED for ABI compatibility with existing call
    /// sites but is **deliberately ignored**: see the streaming/heartbeat
    /// rationale in the module doc-comment. The previous behavior — wrapping
    /// the entire HTTP request in `reqwest::Client::timeout(timeout_secs)` —
    /// terminated requests that were still making real progress server-side
    /// (qwen3-vl:4b emitting 1500+ tokens of thinking through num_ctx=16384)
    /// and surfaced as `error sending request for url` to the user. We now
    /// rely on per-chunk heartbeat inside `chat()` instead.
    pub fn new_with_source(
        ollama_url: &str,
        model: &str,
        _timeout_secs: u64,
        request_source: &'static str,
    ) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy() // ollama is always 127.0.0.1; never route through system proxy
            // No client-side wall-clock `timeout(...)`: ollama has no timeout
            // concept and a model is still making progress as long as it is
            // emitting chunks. We only need a short connect_timeout so a
            // fully-down ollama (port closed) returns fast — once a TCP
            // connection is established, the per-chunk heartbeat in chat()
            // governs aborts.
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("build reqwest client");
        Self {
            ollama_url: ollama_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            http,
            request_source,
        }
    }

    pub async fn chat(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
    ) -> Result<ChatResponse, String> {
        // Backward-compat shim: most callers (warmup, health_check, memory_curator,
        // tests) don't care about per-chunk streaming. Delegate to the streaming
        // implementation with a no-op sink so they still get a single ChatResponse
        // at the end.
        self.chat_with_chunks(messages, tools, &mut NoopChatChunkSink)
            .await
    }
}

#[async_trait]
impl ChatProvider for OllamaChatProvider {
    /// Health check via /api/tags. Used at session creation to fail fast.
    async fn health_check(&self) -> Result<(), String> {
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

    /// Streaming variant. `sink.on_chunk` is invoked for every NDJSON line
    /// (each chunk carries `message.thinking` and/or `message.content` deltas).
    /// At the end the accumulated thinking + content + tool_calls + token counts
    /// are returned as a single ChatResponse for ABI compatibility with `chat()`.
    async fn chat_with_chunks(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
        sink: &mut dyn ChatChunkSink,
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
            // STREAM=true: ollama emits one NDJSON object per chunk with
            // `message.thinking` and/or `message.content` deltas. The final
            // chunk carries `done=true` plus prompt_eval_count / eval_count.
            // This is what unblocks the chat UI from showing only "thinking..."
            // for 4 minutes — the reactor can now emit `model_chunk` progress
            // events as soon as the first token arrives.
            stream: true,
            options: OllamaChatOptions {
                temperature: 0.2,
                top_p: 0.8,
                // 8192: thinking-mode models (qwen3-vl) need a much larger token
                // budget; 2048 caused finish_reason="length" before content was
                // emitted, producing empty answers.
                num_predict: 8192,
                // 8192: see OllamaChatOptions::num_ctx doc — 6 GiB 单卡上
                // 16384 太大（KV cache 占 ~1 GB 让 OCR 抢不到 GPU 互相 swap）；
                // 4096 太小（多轮 ReAct + 工具结果回灌会被 ollama 截断）。
                // 8192 装得下 prompt + 多轮历史 + 答案，KV cache ~500 MB。
                num_ctx: 8192,
            },
        };

        // RP-W: emit a log line on chat entry so cozmio.log shows the chat
        // link is being exercised. Without this, a hung / failed chat leaves
        // zero trace in the log file (only in the per-session trace JSONL,
        // which nobody greps in real time).
        log::debug!(
            "[recall_agent::provider] chat request: model={} messages_len={} tools_len={} num_ctx={} num_predict={} stream=true",
            self.model,
            messages.len(),
            tools.len(),
            8192,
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
            log::warn!(
                "[recall_agent::provider] chat HTTP {} after {:.1}s: {} (model={})",
                status, elapsed, txt, self.model
            );
            return Err(format!("ollama /api/chat error {}: {}", status, txt));
        }

        // Parse the NDJSON stream. Ollama emits one JSON object per line; the
        // last one has `done=true` and carries prompt_eval_count/eval_count.
        // We accumulate thinking + content deltas + tool_calls and feed each
        // chunk to the sink for real-time UI updates.
        let mut accumulated_thinking = String::new();
        let mut accumulated_content = String::new();
        let mut final_tool_calls: Vec<ToolCallRequest> = Vec::new();
        let mut prompt_tokens: u32 = 0;
        let mut completion_tokens: u32 = 0;
        let mut finish_reason: String = "stop".to_string();
        let mut byte_buf: Vec<u8> = Vec::with_capacity(8 * 1024);

        let mut response_stream = resp;
        loop {
            // Per-chunk heartbeat: ollama emits a chunk every few hundred ms
            // while a model is genuinely producing tokens. If 60s pass with
            // no chunk, the upstream is wedged — abort rather than make the
            // user stare at "thinking..." forever.
            let chunk_result = tokio::time::timeout(
                HEARTBEAT_TIMEOUT,
                response_stream.chunk(),
            )
            .await;

            let bytes = match chunk_result {
                Err(_) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    log::warn!(
                        "[recall_agent::provider] chat stream heartbeat timeout: no chunk for {}s after {:.1}s elapsed (model={})",
                        HEARTBEAT_TIMEOUT.as_secs(), elapsed, self.model
                    );
                    return Err(format!(
                        "ollama chat stream stalled: no chunk for {}s",
                        HEARTBEAT_TIMEOUT.as_secs()
                    ));
                }
                Ok(Err(e)) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    log::warn!(
                        "[recall_agent::provider] chat stream read failed after {:.1}s: {} (model={})",
                        elapsed, e, self.model
                    );
                    return Err(format!("ollama chat stream read failed: {}", e));
                }
                Ok(Ok(None)) => break, // stream ended
                Ok(Ok(Some(b))) => b,
            };

            byte_buf.extend_from_slice(&bytes);

            // Drain complete NDJSON lines from the buffer.
            while let Some(newline_pos) = byte_buf.iter().position(|b| *b == b'\n') {
                let line_bytes: Vec<u8> = byte_buf.drain(..=newline_pos).collect();
                let line_str = match std::str::from_utf8(&line_bytes) {
                    Ok(s) => s.trim(),
                    Err(e) => {
                        log::warn!(
                            "[recall_agent::provider] chat stream line not utf8: {} (model={})",
                            e, self.model
                        );
                        continue;
                    }
                };
                if line_str.is_empty() {
                    continue;
                }

                let obj: OllamaChatStreamChunk = match serde_json::from_str(line_str) {
                    Ok(o) => o,
                    Err(e) => {
                        log::warn!(
                            "[recall_agent::provider] chat stream line parse failed: {} (line first 200 chars: {})",
                            e,
                            &line_str[..line_str.len().min(200)]
                        );
                        continue;
                    }
                };

                // Accumulate deltas + push to the sink.
                if let Some(msg) = obj.message.as_ref() {
                    if let Some(thinking_delta) = msg.thinking.as_deref() {
                        if !thinking_delta.is_empty() {
                            accumulated_thinking.push_str(thinking_delta);
                            sink.on_chunk(ChatChunk {
                                kind: ChatChunkKind::Thinking,
                                text: thinking_delta,
                            });
                        }
                    }
                    if !msg.content.is_empty() {
                        accumulated_content.push_str(&msg.content);
                        sink.on_chunk(ChatChunk {
                            kind: ChatChunkKind::Content,
                            text: &msg.content,
                        });
                    }
                    if let Some(tcs) = msg.tool_calls.as_ref() {
                        // tool_calls only appear in non-streaming mode normally,
                        // but if ollama emits them mid-stream we keep the latest set.
                        final_tool_calls = tcs.clone();
                    }
                }

                if obj.done {
                    if let Some(reason) = obj.done_reason.as_deref() {
                        finish_reason = reason.to_string();
                    }
                    prompt_tokens = obj.prompt_eval_count.unwrap_or(0);
                    completion_tokens = obj.eval_count.unwrap_or(0);
                }
            }
        }

        // Drain any trailing partial line (defensive — ollama always ends with \n).
        if !byte_buf.is_empty() {
            let line_str = String::from_utf8_lossy(&byte_buf);
            let trimmed = line_str.trim();
            if !trimmed.is_empty() {
                if let Ok(obj) = serde_json::from_str::<OllamaChatStreamChunk>(trimmed) {
                    if let Some(msg) = obj.message.as_ref() {
                        if let Some(t) = msg.thinking.as_deref() {
                            accumulated_thinking.push_str(t);
                        }
                        if !msg.content.is_empty() {
                            accumulated_content.push_str(&msg.content);
                        }
                        if let Some(tcs) = msg.tool_calls.as_ref() {
                            final_tool_calls = tcs.clone();
                        }
                    }
                    if obj.done {
                        if let Some(reason) = obj.done_reason.as_deref() {
                            finish_reason = reason.to_string();
                        }
                        prompt_tokens = obj.prompt_eval_count.unwrap_or(prompt_tokens);
                        completion_tokens = obj.eval_count.unwrap_or(completion_tokens);
                    }
                }
            }
        }

        // v2 RP-8: removed `combined_content` markdown blockquote fallback.
        // Provider no longer disguises thinking text as model content. Empty
        // content + empty tool_calls produces `EmptyCompletion` via
        // `compute_chat_status`; thinking still travels in `ChatResponse.thinking`
        // and reaches the UI through progress events.

        let elapsed = request_start.elapsed().as_secs_f64();
        log::debug!(
            "[recall_agent::provider] chat stream ok: elapsed={:.1}s prompt_tokens={} completion_tokens={} finish_reason={} thinking={}ch raw_content={}ch tool_calls={}",
            elapsed,
            prompt_tokens,
            completion_tokens,
            finish_reason,
            accumulated_thinking.len(),
            accumulated_content.len(),
            final_tool_calls.len(),
        );

        let status = compute_chat_status(
            &final_tool_calls,
            &finish_reason,
            completion_tokens,
            &accumulated_content,
            &accumulated_thinking,
        );

        Ok(ChatResponse {
            status,
            content: accumulated_content.clone(),
            tool_calls: final_tool_calls,
            finish_reason,
            prompt_tokens,
            completion_tokens,
            thinking: accumulated_thinking,
            raw_content: accumulated_content,
        })
    }

    fn provider_type(&self) -> &'static str {
        "ollama"
    }
}

// ---------------------------------------------------------------------------
// OpenAI-compatible provider (RP-2)
// ---------------------------------------------------------------------------

/// Private SSE request/response types for OpenAI-compatible chat completions.
#[derive(Serialize)]
struct OpenAIChatRequest<'a> {
    model: &'a str,
    messages: &'a [serde_json::Value],
    tools: &'a [serde_json::Value],
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<serde_json::Value>,
}

#[derive(Deserialize, Debug, Default)]
struct OpenAIStreamResponse {
    #[serde(default)]
    choices: Vec<OpenAIStreamChoice>,
    #[serde(default)]
    usage: Option<OpenAIUsage>,
}

#[derive(Deserialize, Debug, Default)]
struct OpenAIStreamChoice {
    #[serde(default)]
    delta: OpenAIStreamDelta,
    finish_reason: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct OpenAIStreamDelta {
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    reasoning_content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<OpenAIToolCallDelta>>,
}

#[derive(Deserialize, Debug, Clone, Default)]
struct OpenAIToolCallDelta {
    #[serde(default)]
    index: usize,
    #[allow(dead_code)] // present in SSE stream but not used (index-based accumulation)
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    function: Option<OpenAIFunctionDelta>,
}

#[derive(Deserialize, Debug, Clone, Default)]
struct OpenAIFunctionDelta {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    arguments: Option<String>,
}

#[derive(Deserialize, Debug, Default)]
struct OpenAIUsage {
    #[serde(default)]
    prompt_tokens: u32,
    #[serde(default)]
    completion_tokens: u32,
}

/// Convert a `ChatMessage` into an OpenAI-compatible JSON value.
///
/// Key differences from the Ollama wire format:
/// - `images` → content parts array (vision)
/// - `thinking` field is NOT sent (Ollama-specific)
/// - `tool_calls` and `tool` role messages pass through as-is
fn chat_message_to_openai(msg: &ChatMessage) -> serde_json::Value {
    let role = &msg.role;

    // Tool-result messages: pass through content + tool_call_id if present.
    // We reconstruct from the serialized form since ChatMessage doesn't carry
    // tool_call_id as a typed field — callers embed it in content.
    if role == "tool" {
        return serde_json::json!({
            "role": role,
            "content": msg.content,
        });
    }

    // Assistant messages with tool_calls: pass through tool_calls, content as-is.
    if let Some(tcs) = &msg.tool_calls {
        let tool_calls_json: Vec<serde_json::Value> = tcs
            .iter()
            .map(|tc| {
                serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": tc.function.name,
                        "arguments": tc.function.arguments,
                    }
                })
            })
            .collect();
        let obj = serde_json::json!({
            "role": role,
            "content": if msg.content.is_empty() { serde_json::Value::Null } else { serde_json::Value::String(msg.content.clone()) },
            "tool_calls": tool_calls_json,
        });
        return obj;
    }

    // User messages with images: convert to content parts array.
    if let Some(images) = &msg.images {
        if !images.is_empty() {
            let mut parts: Vec<serde_json::Value> = vec![serde_json::json!({
                "type": "text",
                "text": msg.content,
            })];
            for img_b64 in images {
                parts.push(serde_json::json!({
                    "type": "image_url",
                    "image_url": {
                        "url": format!("data:image/jpeg;base64,{}", img_b64),
                    }
                }));
            }
            return serde_json::json!({
                "role": role,
                "content": parts,
            });
        }
    }

    // Plain text message.
    serde_json::json!({
        "role": role,
        "content": msg.content,
    })
}

pub struct OpenAICompatibleProvider {
    endpoint: String,
    api_key: String,
    model: String,
    http: reqwest::Client,
}

impl OpenAICompatibleProvider {
    pub fn new(endpoint: &str, api_key: &str, model: &str) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("build reqwest client");
        Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
            http,
        }
    }
}

#[async_trait]
impl ChatProvider for OpenAICompatibleProvider {
    /// Lightweight liveness probe: GET {endpoint}/v1/models with auth header.
    async fn health_check(&self) -> Result<(), String> {
        let url = format!("{}/v1/models", self.endpoint);
        let resp = self
            .http
            .get(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .send()
            .await
            .map_err(|e| format!("OpenAI-compatible endpoint not reachable: {}", e))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(format!(
                "OpenAI-compatible health check returned {}: {}",
                status,
                resp.text().await.unwrap_or_default()
            ));
        }
        Ok(())
    }

    /// SSE streaming chat: POST {endpoint}/v1/chat/completions with stream=true.
    ///
    /// Parses `data: ` prefixed SSE lines, accumulates tool calls by index,
    /// and feeds thinking/content deltas to the sink in real time.
    async fn chat_with_chunks(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
        sink: &mut dyn ChatChunkSink,
    ) -> Result<ChatResponse, String> {
        // Convert messages to OpenAI wire format.
        let openai_messages: Vec<serde_json::Value> =
            messages.iter().map(chat_message_to_openai).collect();

        let url = format!("{}/v1/chat/completions", self.endpoint);
        let req_body = OpenAIChatRequest {
            model: &self.model,
            messages: &openai_messages,
            tools,
            stream: true,
            stream_options: Some(serde_json::json!({"include_usage": true})),
        };

        log::debug!(
            "[recall_agent::provider] openai_compatible chat request: model={} messages_len={} tools_len={} stream=true",
            self.model,
            messages.len(),
            tools.len(),
        );
        let request_start = std::time::Instant::now();

        let resp = self
            .http
            .post(&url)
            .header("Authorization", format!("Bearer {}", self.api_key))
            .header("Content-Type", "application/json")
            .json(&req_body)
            .send()
            .await
            .map_err(|e| {
                let elapsed = request_start.elapsed().as_secs_f64();
                log::warn!(
                    "[recall_agent::provider] openai_compatible chat HTTP send failed after {:.1}s: {} (url={}, model={})",
                    elapsed, e, url, self.model
                );
                format!("openai_compatible chat request failed: {}", e)
            })?;

        let status = resp.status();
        if !status.is_success() {
            let txt = resp.text().await.unwrap_or_default();
            let elapsed = request_start.elapsed().as_secs_f64();
            log::warn!(
                "[recall_agent::provider] openai_compatible chat HTTP {} after {:.1}s: {} (model={})",
                status, elapsed, txt, self.model
            );
            return Err(format!(
                "openai_compatible /v1/chat/completions error {}: {}",
                status, txt
            ));
        }

        // --- SSE stream parsing ---
        let mut accumulated_thinking = String::new();
        let mut accumulated_content = String::new();
        // Tool call accumulation: index → (name, arguments_buffer).
        let mut tool_call_accum: std::collections::HashMap<usize, (String, String)> =
            std::collections::HashMap::new();
        let mut prompt_tokens: u32 = 0;
        let mut completion_tokens: u32 = 0;
        let mut finish_reason: String = "stop".to_string();
        let mut byte_buf: Vec<u8> = Vec::with_capacity(8 * 1024);

        let mut response_stream = resp;
        loop {
            let chunk_result =
                tokio::time::timeout(HEARTBEAT_TIMEOUT, response_stream.chunk()).await;

            let bytes = match chunk_result {
                Err(_) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    log::warn!(
                        "[recall_agent::provider] openai_compatible chat stream heartbeat timeout: no chunk for {}s after {:.1}s elapsed (model={})",
                        HEARTBEAT_TIMEOUT.as_secs(), elapsed, self.model
                    );
                    return Err(format!(
                        "openai_compatible chat stream stalled: no chunk for {}s",
                        HEARTBEAT_TIMEOUT.as_secs()
                    ));
                }
                Ok(Err(e)) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    log::warn!(
                        "[recall_agent::provider] openai_compatible chat stream read failed after {:.1}s: {} (model={})",
                        elapsed, e, self.model
                    );
                    return Err(format!("openai_compatible chat stream read failed: {}", e));
                }
                Ok(Ok(None)) => break, // stream ended
                Ok(Ok(Some(b))) => b,
            };

            byte_buf.extend_from_slice(&bytes);

            // Drain complete SSE lines from the buffer.
            while let Some(newline_pos) = byte_buf.iter().position(|b| *b == b'\n') {
                let line_bytes: Vec<u8> = byte_buf.drain(..=newline_pos).collect();
                let line_str = match std::str::from_utf8(&line_bytes) {
                    Ok(s) => s.trim(),
                    Err(e) => {
                        log::warn!(
                            "[recall_agent::provider] openai_compatible stream line not utf8: {} (model={})",
                            e, self.model
                        );
                        continue;
                    }
                };

                // SSE: empty lines are separators.
                if line_str.is_empty() {
                    continue;
                }

                // SSE: lines must start with "data: ".
                let data = match line_str.strip_prefix("data: ") {
                    Some(d) => d,
                    None => {
                        // Lines like "event: ..." or comments — skip.
                        continue;
                    }
                };

                // SSE end signal.
                if data == "[DONE]" {
                    break;
                }

                let obj: OpenAIStreamResponse = match serde_json::from_str(data) {
                    Ok(o) => o,
                    Err(e) => {
                        log::warn!(
                            "[recall_agent::provider] openai_compatible stream JSON parse failed: {} (line first 200 chars: {})",
                            e,
                            &data[..data.len().min(200)]
                        );
                        continue;
                    }
                };

                // Process choices (usually exactly one).
                for choice in &obj.choices {
                    // Thinking / reasoning content.
                    if let Some(reasoning) = choice.delta.reasoning_content.as_deref() {
                        if !reasoning.is_empty() {
                            accumulated_thinking.push_str(reasoning);
                            sink.on_chunk(ChatChunk {
                                kind: ChatChunkKind::Thinking,
                                text: reasoning,
                            });
                        }
                    }
                    // Content.
                    if let Some(content) = choice.delta.content.as_deref() {
                        if !content.is_empty() {
                            accumulated_content.push_str(content);
                            sink.on_chunk(ChatChunk {
                                kind: ChatChunkKind::Content,
                                text: content,
                            });
                        }
                    }
                    // Tool calls (incremental — name in first chunk, arguments streamed).
                    if let Some(tc_deltas) = &choice.delta.tool_calls {
                        for delta in tc_deltas {
                            let entry =
                                tool_call_accum.entry(delta.index).or_insert_with(|| {
                                    (String::new(), String::new())
                                });
                            if let Some(name) = &delta.function.as_ref().and_then(|f| f.name.as_deref()) {
                                if !name.is_empty() {
                                    entry.0 = name.to_string();
                                }
                            }
                            if let Some(args) = &delta.function.as_ref().and_then(|f| f.arguments.as_deref()) {
                                entry.1.push_str(args);
                            }
                        }
                    }
                    // Finish reason.
                    if let Some(reason) = &choice.finish_reason {
                        finish_reason = reason.clone();
                    }
                }

                // Token usage (only in final chunk when stream_options.include_usage=true).
                if let Some(usage) = &obj.usage {
                    prompt_tokens = usage.prompt_tokens;
                    completion_tokens = usage.completion_tokens;
                }
            }
        }

        // Drain any trailing partial line (defensive).
        if !byte_buf.is_empty() {
            let line_str = String::from_utf8_lossy(&byte_buf);
            let trimmed = line_str.trim();
            if let Some(data) = trimmed.strip_prefix("data: ") {
                if data != "[DONE]" {
                    if let Ok(obj) = serde_json::from_str::<OpenAIStreamResponse>(data) {
                        for choice in &obj.choices {
                            if let Some(r) = choice.delta.reasoning_content.as_deref() {
                                accumulated_thinking.push_str(r);
                            }
                            if let Some(c) = choice.delta.content.as_deref() {
                                accumulated_content.push_str(c);
                            }
                            if let Some(reason) = &choice.finish_reason {
                                finish_reason = reason.clone();
                            }
                        }
                        if let Some(usage) = &obj.usage {
                            prompt_tokens = usage.prompt_tokens;
                            completion_tokens = usage.completion_tokens;
                        }
                    }
                }
            }
        }

        // Convert accumulated tool calls to Vec<ToolCallRequest>.
        let mut indices: Vec<usize> = tool_call_accum.keys().copied().collect();
        indices.sort();
        let final_tool_calls: Vec<ToolCallRequest> = indices
            .iter()
            .filter_map(|idx| {
                tool_call_accum.get(idx).map(|(name, args)| {
                    let arguments: serde_json::Value =
                        serde_json::from_str(args).unwrap_or_else(|_| {
                            serde_json::Value::String(args.clone())
                        });
                    ToolCallRequest {
                        function: ToolCallFunction {
                            name: name.clone(),
                            arguments,
                        },
                    }
                })
            })
            .collect();

        // v2 RP-8: removed combined_content markdown blockquote fallback;
        // see ollama path comment above.

        let elapsed = request_start.elapsed().as_secs_f64();
        log::debug!(
            "[recall_agent::provider] openai_compatible chat stream ok: elapsed={:.1}s prompt_tokens={} completion_tokens={} finish_reason={} thinking={}ch raw_content={}ch tool_calls={}",
            elapsed,
            prompt_tokens,
            completion_tokens,
            finish_reason,
            accumulated_thinking.len(),
            accumulated_content.len(),
            final_tool_calls.len(),
        );

        let status = compute_chat_status(
            &final_tool_calls,
            &finish_reason,
            completion_tokens,
            &accumulated_content,
            &accumulated_thinking,
        );

        Ok(ChatResponse {
            status,
            content: accumulated_content.clone(),
            tool_calls: final_tool_calls,
            finish_reason,
            prompt_tokens,
            completion_tokens,
            thinking: accumulated_thinking,
            raw_content: accumulated_content,
        })
    }

    fn provider_type(&self) -> &'static str {
        "openai_compatible"
    }
}

/// Static JSON specs for the 4 recall tools, passed in every /api/chat call.
///
/// Tool surface collapsed 7→4 on 2026-05-25 (see
/// `docs/superpowers/plans/2026-05-25-tools-grep-read-collapse-plan.md`):
///   - screen: `grep_screen` + `read_screen` replace search_ocr / list_segments
///     / read_segment / get_screenshot / get_neighbors
///   - memory: `grep_memory` + `read_memory` are unchanged
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    vec![
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "grep_screen",
                "description": "搜屏幕历史里出现过的字（OCR 文本）。返回命中位置（segment_id / frame_id / 时间 / 进程 / 窗口）和一行预览。\n\n它搜的是屏幕过去显示过的字，不是这次对话的上文，也不是长期记忆 md。对话历史已经在你能看到的对话里；长期记忆 md 用 grep_memory。\n\nquery 是 FTS5 关键词或短语（多个词空格分隔）。不支持 * 通配符 / 正则。\n\n命中为空时，说明屏幕上没出现过这件事——不是工具坏了。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "from_ts": {"type": "integer", "description": "毫秒"},
                        "to_ts": {"type": "integer", "description": "毫秒"},
                        "limit": {"type": "integer", "description": "默认20，最大100"}
                    },
                    "required": ["query"]
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_screen",
                "description": "按地址打开屏幕历史的一帧或一段。frame_id 看一帧的全部 OCR + 当时的窗口元数据；segment_id 看一段时间内多帧 OCR + 窗口序列。with_image=true（仅 frame_id）一并返回截图。\n\nframe_id 和 segment_id 是 grep_screen 已返回过的，不是凭空编的。\n\n返回是 raw 文本（按 OCR 空间顺序拼接），不是摘要。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "frame_id": {"type": "string"},
                        "segment_id": {"type": "string"},
                        "with_image": {"type": "boolean", "description": "仅 frame_id 模式：是否一并返回截图"}
                    }
                }
            }
        }),
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "grep_memory",
                "description": "搜你的长期记忆 md（你过去做过的判断、偏好、决定、经验）。返回文件路径和一行预览。\n\ntype_filter 可选限定 6 类目录之一：decisions / lessons / preferences / procedures / facts / open_questions。\n\n它搜的是你之前记下来的事，不是屏幕上显示的字，也不是这次对话的上文。\n\nquery 是关键词或短语，不是正则，不支持 * 通配符。\n\n命中为空时，说明你过去没记下这件事。",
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
        serde_json::json!({
            "type": "function",
            "function": {
                "name": "read_memory",
                "description": "打开一份长期记忆 md 文件全文。\n\npath 必须以 6 类目录之一开头（decisions / lessons / preferences / procedures / facts / open_questions），且文件必须真存在（grep_memory 返回过的）。\n\n返回是 md 原文，不是摘要。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string"}
                    },
                    "required": ["path"]
                }
            }
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recall_tool_specs_returns_4_tools() {
        let specs = recall_tool_specs();
        assert_eq!(specs.len(), 4, "tool surface must be 4 after 7→4 collapse");
        let names: Vec<&str> = specs
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec!["grep_screen", "read_screen", "grep_memory", "read_memory"]
        );
    }

    #[test]
    fn grep_screen_spec_takes_query_and_optional_time_window() {
        let specs = recall_tool_specs();
        let g = &specs[0];
        assert_eq!(g["function"]["name"], "grep_screen");
        let params = &g["function"]["parameters"]["properties"];
        assert!(params.get("query").is_some());
        assert!(params.get("from_ts").is_some());
        assert!(params.get("to_ts").is_some());
        assert!(params.get("limit").is_some());
        let required = g["function"]["parameters"]["required"]
            .as_array()
            .unwrap();
        assert_eq!(required.len(), 1);
        assert_eq!(required[0], "query");
    }

    #[test]
    fn read_screen_spec_accepts_frame_id_xor_segment_id() {
        let specs = recall_tool_specs();
        let r = &specs[1];
        assert_eq!(r["function"]["name"], "read_screen");
        let params = &r["function"]["parameters"]["properties"];
        assert!(params.get("frame_id").is_some());
        assert!(params.get("segment_id").is_some());
        assert!(params.get("with_image").is_some());
        // Neither frame_id nor segment_id is `required` — XOR enforcement is
        // server-side. Locking this here so a future revert can't slip a
        // `required: ["frame_id"]` past us.
        let required = r["function"]["parameters"]
            .get("required")
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0);
        assert_eq!(required, 0);
    }

    #[test]
    fn recall_tool_specs_descriptions_satisfy_three_part_contract() {
        // Anchor spec 2026-05-26-recall-agent-loop-tool-fault-anchor.md §2.3:
        // every tool description must say (a) what it does + what it doesn't,
        // (b) input syntax limits, (c) what an empty result means. Pinned here
        // so a future revert that shrinks descriptions back to one-liners
        // breaks the build, not just trace evidence.
        let specs = recall_tool_specs();
        let by_name: std::collections::HashMap<String, String> = specs
            .iter()
            .map(|s| {
                (
                    s["function"]["name"].as_str().unwrap().to_string(),
                    s["function"]["description"].as_str().unwrap().to_string(),
                )
            })
            .collect();

        // (a) boundary: each must say what space it covers and what it does NOT
        let g_screen = &by_name["grep_screen"];
        assert!(g_screen.contains("屏幕"), "grep_screen must mention 屏幕");
        assert!(
            g_screen.contains("不是"),
            "grep_screen must say what it is NOT searching"
        );
        let g_mem = &by_name["grep_memory"];
        assert!(
            g_mem.contains("长期记忆") || g_mem.contains("md"),
            "grep_memory must mention 长期记忆/md"
        );
        assert!(
            g_mem.contains("不是"),
            "grep_memory must say what it is NOT searching"
        );

        // (b) input syntax: query language for grep tools, path constraints
        // for read tools.
        assert!(
            g_screen.contains("query") || g_screen.contains("关键词"),
            "grep_screen must describe the query field"
        );
        assert!(
            g_screen.contains("不支持") && g_screen.contains("通配符"),
            "grep_screen must warn that * wildcards aren't supported"
        );
        let r_mem = &by_name["read_memory"];
        assert!(
            r_mem.contains("path") || r_mem.contains("路径"),
            "read_memory must describe the path constraint"
        );

        // (c) empty-result behavior: at least the grep tools must say what
        // an empty hit means.
        assert!(
            g_screen.contains("命中为空") || g_screen.contains("没出现"),
            "grep_screen must describe empty-hit semantics"
        );
        assert!(
            g_mem.contains("命中为空") || g_mem.contains("没记下"),
            "grep_memory must describe empty-hit semantics"
        );

        // Ceiling + imperative-word ban (anchor §2.3 + §6 #15/#16).
        for (name, desc) in &by_name {
            let chars = desc.chars().count();
            assert!(
                chars <= 250,
                "{} description exceeds 250 chars (got {})",
                name,
                chars
            );
            for forbidden in ["你必须", "不允许", "禁止"] {
                assert!(
                    !desc.contains(forbidden),
                    "{} description contains imperative word '{}'",
                    name,
                    forbidden
                );
            }
        }
    }

    #[test]
    fn compute_chat_status_tool_calls_first() {
        // tool_calls non-empty wins over any other signal — even when
        // finish_reason is "stop" (some ollama versions emit `stop`
        // alongside tool_calls).
        let tcs = vec![ToolCallRequest {
            function: ToolCallFunction {
                name: "grep_screen".to_string(),
                arguments: serde_json::json!({"query": "x"}),
            },
        }];
        assert_eq!(
            compute_chat_status(&tcs, "stop", 5, "", ""),
            ChatResponseStatus::ToolCallsRequested
        );
    }

    #[test]
    fn compute_chat_status_length_truncation() {
        assert_eq!(
            compute_chat_status(&[], "length", 8192, "partial answer", ""),
            ChatResponseStatus::LengthLimitReached
        );
    }

    #[test]
    fn compute_chat_status_empty_completion_when_content_and_tools_empty() {
        // v2 RP-5: empty content + empty tool_calls → EmptyCompletion,
        // regardless of thinking length or completion_tokens. The model
        // gave us nothing consumable; thinking is preserved separately.
        match compute_chat_status(&[], "stop", 0, "", "") {
            ChatResponseStatus::EmptyCompletion { details } => {
                assert!(details.contains("content empty"));
                assert!(details.contains("thinking=0ch"));
                assert!(details.contains("completion_tokens=0"));
            }
            other => panic!("expected EmptyCompletion, got {:?}", other),
        }
    }

    #[test]
    fn compute_chat_status_thinking_only_still_counts_as_empty() {
        // v2 RP-5 critical regression test: even when thinking is huge
        // and completion_tokens > 0, content="" + tool_calls=[] is
        // EmptyCompletion. No more "let the user see the thinking as
        // the answer" fallback.
        match compute_chat_status(&[], "stop", 1500, "", "long reasoning trace...") {
            ChatResponseStatus::EmptyCompletion { details } => {
                assert!(details.contains("content empty"));
                assert!(details.contains("thinking=23ch"));
            }
            other => panic!("expected EmptyCompletion, got {:?}", other),
        }
    }

    #[test]
    fn compute_chat_status_complete_when_content_nonempty() {
        assert_eq!(
            compute_chat_status(&[], "stop", 42, "the answer", ""),
            ChatResponseStatus::Complete
        );
    }

    #[test]
    fn provider_does_not_inject_thinking_blockquote() {
        // v2 RP-8 anti-revert: source-as-string scan. The combined_content
        // fallback that disguised thinking text as model content has been
        // removed; this test catches future reverts that bring it back.
        // We forbid the binding name itself rather than the markdown marker
        // because legitimate test assertions may still reference the marker.
        let src = include_str!("provider.rs");
        assert!(
            !src.contains(concat!("let combined", "_content =")),
            "provider.rs must not reintroduce combined_content thinking fold (v2 RP-8 anti-revert)"
        );
    }

    #[test]
    fn compute_chat_status_whitespace_only_content_is_empty() {
        // Defense against whitespace masking: " \n " is not a real answer.
        match compute_chat_status(&[], "stop", 3, "   \n  ", "") {
            ChatResponseStatus::EmptyCompletion { .. } => {}
            other => panic!("expected EmptyCompletion, got {:?}", other),
        }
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
        // and the default value (8192) into the JSON payload so a future
        // refactor can't silently drop it again.
        let opts = OllamaChatOptions {
            temperature: 0.2,
            top_p: 0.8,
            num_predict: 1024,
            num_ctx: 8192,
        };
        let json = serde_json::to_value(&opts).expect("serialize");
        assert_eq!(json["num_ctx"], serde_json::json!(8192));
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
        // ChatResponse must expose raw thinking text in its own field so the
        // reactor can mirror it to the UI's foldable panel (kind=thinking
        // model_chunk events). Per v2 RP-5/RP-8, thinking is NEVER folded
        // into `content` — empty content + empty tool_calls always becomes
        // EmptyCompletion regardless of thinking length. This serialization
        // test pins the upstream OllamaChatResponse shape so the chat()
        // boundary can reliably populate `chat_result.thinking` non-empty
        // exactly when ollama emitted thinking.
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
