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
//!   we bound two inactivity windows: waiting for the response to start, and
//!   per-chunk heartbeat (HEARTBEAT_TIMEOUT) once streaming has begun.
//! - Callers that want incremental UI updates pass a `ChatChunkSink`; the
//!   reactor uses this to emit `model_chunk` progress events. Non-streaming
//!   callers (warmup, health_check_chat in state_commands, memory_curator)
//!   keep the original 2-arg `chat()` shape …it just internally delegates
//!   to the streaming implementation with a NoopChatChunkSink.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::time::Duration;

use crate::raw_chunk::clip_8kb;
use cozmio_context::config::Config;

/// No chunk has been observed for this long ->abort the stream.
///
/// Bounded inactivity, NOT bounded total time. ollama emits at least one
/// chunk every few hundred ms while a model is genuinely producing tokens
/// (even during pure thinking the token stream is alive). 60s of zero
/// chunks means the upstream is genuinely stuck (process pause, OOM
/// recovery, broken pipe) and the user should see an error rather than
/// stare at a frozen "thinking" spinner forever.
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(60);

fn response_start_timeout(timeout_secs: u64) -> Duration {
    Duration::from_secs(timeout_secs.max(HEARTBEAT_TIMEOUT.as_secs()))
}

fn model_status_error(status: u16, url: &str, model: &str, body: &str) -> String {
    format!(
        "status={}\nurl={}\nmodel={}\nbody={}",
        status,
        url,
        model,
        clip_8kb(body)
    )
}

fn model_transport_error(url: &str, model: &str, elapsed: f64, raw: &str) -> String {
    format!(
        "url={}\nmodel={}\nelapsed_s={:.1}\nerror={}",
        url,
        model,
        elapsed,
        clip_8kb(raw)
    )
}

fn model_stream_heartbeat_error(model: &str, heartbeat_secs: u64, elapsed: f64) -> String {
    format!(
        "model={}\nheartbeat_secs={}\nelapsed_s={:.1}",
        model, heartbeat_secs, elapsed
    )
}

fn model_stream_read_error(model: &str, elapsed: f64, raw: &str) -> String {
    format!(
        "model={}\nelapsed_s={:.1}\nerror={}",
        model,
        elapsed,
        clip_8kb(raw)
    )
}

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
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
    /// mid-stream …the client sees `error sending request for url`.
    ///
    /// 8192: 6 GiB 鍗曞崱 sweet spot銆俷um_ctx 鍐冲畾 ollama 鍦?GPU 涓婁负 KV cache
    /// 棰勫垎閰嶅灏?token 妲戒綅锛堟寜 num_ctx 鍏ㄥ紑锛屼笉鎸夊疄闄?prompt size锛夈€傜湡瀹?
    /// prompt 浼扮畻锛歴ystem.md ~1500 + 7 宸ュ叿 spec ~800 + 鐢ㄦ埛娑堟伅 + 澶氳疆宸ュ叿
    /// 缁撴灉鍥炵亴 ~3000 = ~5300 tokens锛涚暀 2900 tokens 缁欏洖绛斻€傛瘮 4096 澶氬
    /// 澶氳疆 ReAct锛屾瘮 16384 鑺傜渷 ~500 MB 鏄惧瓨璁?OCR 涓嶅啀鎶?GPU銆?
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
/// Per spec `2026-05-26-recall-agent-loop-tool-fault-anchor.md` 搂3.2:
/// "tool_calls=[] AND content=\"\" ->EmptyCompletion" …independent of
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
    /// truncated) …reactor falls through to the normal final-answer
    /// path after logging the warning.
    LengthLimitReached,
    /// `content == "" AND tool_calls.is_empty()` (regardless of
    /// thinking / completion_tokens). Treated as an upstream anomaly:
    /// stream interruption, model 0-token stop, proxy hiccup, etc.
    /// Reactor must abstain (transparent error transport …never fake
    /// a "completed" empty answer).
    ///
    /// No payload: anchor `2026-05-27-no-code-synthesized-language-anchor.md`
    /// 搂2.1 forbids carrying a synthesized `details: String`. The
    /// upstream evidence (NDJSON last line with `eval_count:0`,
    /// `done_reason:"stop"`, etc.) already travels through
    /// `RawChunk::ProviderRawLine` / `RawChunk::ProviderEnded` so the
    /// reactor can reconstruct context without code-generated prose.
    EmptyCompletion,
}

#[derive(Debug)]
pub struct ChatResponse {
    /// Why the stream ended; see [`ChatResponseStatus`]. Populated by
    /// [`compute_chat_status`] before constructing the response.
    pub status: ChatResponseStatus,
    /// Raw model content text (post-stream aggregate). Per anchor spec
    /// 搂5.1 + v2 RP-8: this is the unmodified `accumulated_content` from
    /// the upstream stream …the provider does NOT fold thinking into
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
    /// fabricate content …empty `content` + empty `tool_calls` always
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
/// 1. `tool_calls` non-empty ->`ToolCallsRequested` (regardless of
///    finish_reason; ollama sometimes emits `stop` alongside tool calls).
/// 2. `finish_reason == "length"` ->`LengthLimitReached`.
/// 3. `content` empty (after trim) AND `tool_calls` empty ->
///    `EmptyCompletion`. Thinking is logged in `details` for debug but
///    does NOT change the outcome (anchor spec 搂3.2 + v2 RP-5).
/// 4. Otherwise ->`Complete`.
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
        // Anchor `2026-05-27-no-code-synthesized-language-anchor.md` 搂2.1:
        // EmptyCompletion is a mechanical state …the upstream NDJSON
        // last line (carrying `eval_count`, `done_reason`,
        // `prompt_eval_count`) already flows out as `ProviderEnded` /
        // `ProviderRawLine` `RawChunk` values, so callers can render
        // upstream evidence verbatim without a synthesized `details`
        // string. Both `completion_tokens` and `thinking` are no-ops
        // for the decision; the parameters are kept on the signature
        // for backward compatibility but are intentionally unused here.
        let _ = completion_tokens;
        let _ = thinking;
        return ChatResponseStatus::EmptyCompletion;
    }
    ChatResponseStatus::Complete
}

/// Streaming NDJSON chunk shape from ollama `/api/chat` with `stream=true`.
///
/// Every line is a JSON object. Most carry incremental `message.thinking`
/// and/or `message.content` deltas. The final line carries `done=true`
/// plus `done_reason`, `prompt_eval_count`, `eval_count`. Tool-call shapes
/// usually only appear in non-streaming mode, but ollama versions vary …
/// we accept it on streaming too and use the latest set seen.
#[derive(Deserialize, Debug)]
struct OllamaChatStreamChunk {
    /// Some lines carry no `message` (defensive …never observed in practice).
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
/// Borrowed string …the lifetime is tied to the parsed NDJSON line so the
/// sink does not have to allocate per chunk. Sinks that need to retain the
/// text past the callback must clone it themselves.
#[derive(Debug, Clone, Copy)]
pub struct ChatChunk<'a> {
    pub kind: ChatChunkKind,
    pub text: &'a str,
}

/// Whether a chunk is reasoning-mode thinking text or final answer content.
///
/// qwen3-vl emits thinking and content interleaved or sequentially …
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
/// of a failed emit. This mirrors the trace JSONL contract …the on-disk
/// trace is canonical, the UI sink is lossy.
///
/// `Send + Sync` because the reactor holds `&mut dyn ChatChunkSink` across
/// `.await` and may be polled on a worker thread.
///
/// The four `on_*` methods below the `on_chunk` shim were added by the
/// `2026-05-27-no-code-synthesized-language-fix-plan.md` RP-2 so the
/// provider can hand verbatim upstream events to the reactor as
/// `RawChunk` values. They have empty default impls so existing sinks
/// (e.g. `NoopChatChunkSink`) need no change.
pub trait ChatChunkSink: Send + Sync {
    fn on_chunk(&mut self, chunk: ChatChunk<'_>);

    /// Verbatim upstream NDJSON / SSE line, after utf-8 validation but
    /// before any client-side parsing. Default impl drops the line; the
    /// reactor's sink overrides this to push a `RawChunk::ProviderRawLine`.
    fn on_raw_line(&mut self, _raw: &str) {}

    /// Model has requested a tool be invoked. `args_json` is the model's
    /// literal arguments JSON (NOT a re-serialized round-trip). Default
    /// impl drops; reactor pushes a `RawChunk::ToolCallStarted`.
    fn on_tool_call_started(&mut self, _name: &str, _args_json: &str) {}

    /// The upstream chat stream ended. Fields are taken verbatim from the
    /// upstream payload. Default impl drops; reactor pushes a
    /// `RawChunk::ProviderEnded`.
    fn on_provider_ended(
        &mut self,
        _finish_reason: &str,
        _prompt_tokens: u32,
        _completion_tokens: u32,
    ) {
    }

    /// The provider is about to retry a failed request. `attempt` is 1-based
    /// (first retry = attempt 2). `max_retries` is the configured cap.
    /// `error` is the verbatim error string from the failed attempt.
    /// `wait_secs` is how long the provider will sleep before the next try.
    fn on_retry(&mut self, _attempt: u32, _max_retries: u32, _error: &str, _wait_secs: u64) {}

    // 鈹€鈹€ Model slot lifecycle callbacks (RP-2) 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

    /// The provider is about to block-wait for a model slot from the
    /// `ModelCallCoordinator`. `source` is the request source tag
    /// (e.g. "recall_agent", "memory_curator").
    fn on_model_slot_wait_started(&mut self, _source: &str) {}

    /// A model slot was granted. `source` is the request source tag;
    /// `wait_ms` is the wall-clock time spent waiting (milliseconds).
    fn on_model_slot_acquired(&mut self, _source: &str, _wait_ms: u64) {}

    /// The model slot has been released (either after normal completion
    /// or on error). `source` is the request source tag.
    fn on_model_slot_released(&mut self, _source: &str) {}

    /// The provider is about to send the HTTP request to the model
    /// backend. `provider` is the provider kind (e.g. "ollama",
    /// "openai_compatible"); `model` is the model identifier.
    fn on_provider_request_started(&mut self, _provider: &str, _model: &str) {}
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
/// - `"ollama"` ->`OllamaChatProvider`
/// - `"openai_compatible"` ->validates config fields, returns `OpenAICompatibleProvider`
pub fn create_provider(config: &Config) -> Result<Box<dyn ChatProvider>, String> {
    create_provider_with_source(config, "recall_agent")
}

/// Like `create_provider` but tags the provider with an explicit
/// `request_source` so the global ModelCallCoordinator can route the
/// resulting calls to the right priority class (e.g. `"memory_curator"`
/// ->Low + allow_wait=false). The string must be a key understood by
/// `model_call_coordinator::classify_request_source`; unknown tags fall
/// through to the coordinator's default classification.
pub fn create_provider_with_source(
    config: &Config,
    request_source: &'static str,
) -> Result<Box<dyn ChatProvider>, String> {
    match config.provider_type.as_str() {
        "ollama" => Ok(Box::new(OllamaChatProvider::new_with_source(
            &config.ollama_url,
            &config.model_name,
            600,
            request_source,
        ))),
        "openai_compatible" => {
            if config.cloud_endpoint.is_empty() {
                return Err("cloud_endpoint is required for openai_compatible provider".into());
            }
            // OpenAICompatibleProvider does not yet route through the
            // ModelCallCoordinator, so request_source is informational
            // only at this provider; the coordinator hook is added when
            // cloud-side concurrency policy is decided.
            let _ = request_source;
            let api_key =
                (!config.cloud_api_key.trim().is_empty()).then_some(config.cloud_api_key.as_str());
            Ok(Box::new(OpenAICompatibleProvider::new(
                &config.cloud_endpoint,
                api_key,
                &config.cloud_model,
            )))
        }
        other => Err(other.to_string()),
    }
}

/// Create a boxed `ChatProvider` from a [`ResolvedRouteSnapshot`].
///
/// This is the **preferred** factory path for all agents.  The snapshot
/// carries every fact the provider needs (endpoint, model, timeout, api_key)
/// so callers never have to re-derive them from flat config fields.
///
/// `request_source` must be a `&'static str` because the
/// `ModelCallCoordinator` uses it as a long-lived classifier key.
/// Callers should pass a string literal matching their agent name.
pub fn create_provider_from_snapshot(
    snapshot: &cozmio_context::model_route::ResolvedRouteSnapshot,
    request_source: &'static str,
) -> Result<Box<dyn ChatProvider>, String> {
    match snapshot.provider_type.as_str() {
        "ollama" => Ok(Box::new(OllamaChatProvider::new_with_source(
            &snapshot.endpoint,
            &snapshot.model,
            snapshot.timeout_secs,
            request_source,
        ))),
        "openai_compatible" => {
            let _ = (snapshot.timeout_secs, request_source);
            Ok(Box::new(OpenAICompatibleProvider::new(
                &snapshot.endpoint,
                snapshot.api_key.as_deref(),
                &snapshot.model,
            )))
        }
        other => Err(format!("unknown provider type: {}", other)),
    }
}

pub struct OllamaChatProvider {
    ollama_url: String,
    model: String,
    http: reqwest::Client,
    response_start_timeout: Duration,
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
    /// `timeout_secs` bounds waiting for the streaming response to start. It is
    /// not a total generation timeout: once chunks are arriving, the per-chunk
    /// heartbeat inside `chat()` governs aborts so long thinking streams can
    /// continue as long as they keep producing data.
    pub fn new_with_source(
        ollama_url: &str,
        model: &str,
        timeout_secs: u64,
        request_source: &'static str,
    ) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy() // ollama is always 127.0.0.1; never route through system proxy
            // No client-side wall-clock `timeout(...)`: ollama has no timeout
            // concept and a model is still making progress as long as it is
            // emitting chunks. We only need a short connect_timeout so a
            // fully-down ollama (port closed) returns fast …once a TCP
            // connection is established, the per-chunk heartbeat in chat()
            // governs aborts.
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("build reqwest client");
        Self {
            ollama_url: ollama_url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            http,
            response_start_timeout: response_start_timeout(timeout_secs),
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
    ///
    /// Errors are propagated verbatim (anchor
    /// `2026-05-27-no-code-synthesized-language-anchor.md` 搂2.1 #4): the
    /// `Err` payload is either the raw `reqwest::Error::to_string()` or
    /// the upstream HTTP status + body, with no synthesized prose
    /// prefix.
    async fn health_check(&self) -> Result<(), String> {
        let url = format!("{}/api/tags", self.ollama_url);
        let resp: reqwest::Response = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|e| e.to_string())?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(format!("{}\n{}", status.as_u16(), clip_8kb(&body)));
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
        // wait …we run it on a blocking thread so we never freeze the tokio
        // runtime. The permit is `Send + 'static` (it holds `&'static` to the
        // OnceLock-backed coordinator), so it can travel back across `await`
        // and live in the async stack until this function returns; Drop then
        // releases the slot.
        //
        // For background sources (memory_curator etc.), classify_request_source
        // returns allow_wait=false …the acquire returns Err immediately when
        // a Critical request is in flight, and we propagate that "busy" error
        // to the caller so it can skip its tick instead of piling up backlog.
        let request_source = self.request_source;
        // RP-2: notify sink that we are about to block-wait for a model slot.
        sink.on_model_slot_wait_started(request_source);
        let slot_wait_start = std::time::Instant::now();
        let _permit = tokio::task::spawn_blocking(move || {
            cozmio_context::model_coordinator::model_call_coordinator().acquire(
                cozmio_context::model_coordinator::classify_request_source(request_source, true),
            )
        })
        .await
        .map_err(|e| e.to_string())??;
        // RP-2: slot acquired …report wait duration.
        let wait_ms = slot_wait_start.elapsed().as_millis().min(u64::MAX as u128) as u64;
        sink.on_model_slot_acquired(request_source, wait_ms);

        let url = format!("{}/api/chat", self.ollama_url);
        let req = OllamaChatRequest {
            model: &self.model,
            messages,
            tools,
            // STREAM=true: ollama emits one NDJSON object per chunk with
            // `message.thinking` and/or `message.content` deltas. The final
            // chunk carries `done=true` plus prompt_eval_count / eval_count.
            // This is what unblocks the chat UI from showing only "thinking..."
            // for 4 minutes …the reactor can now emit `model_chunk` progress
            // events as soon as the first token arrives.
            stream: true,
            options: OllamaChatOptions {
                temperature: 0.2,
                top_p: 0.8,
                // 32768: multi-round tool-call loops need a large output budget.
                // 8192 caused the model to stop after ~4 rounds when accumulated
                // output tokens hit the cap. Let it grow freely.
                num_predict: 32768,
                // 8192: see OllamaChatOptions::num_ctx doc …6 GiB 鍗曞崱涓?
                // 16384 澶ぇ锛圞V cache 鍗?~1 GB 璁?OCR 鎶笉鍒?GPU 浜掔浉 swap锛夛紱
                // 4096 澶皬锛堝杞?ReAct + 宸ュ叿缁撴灉鍥炵亴浼氳 ollama 鎴柇锛夈€?
                // 8192 瑁呭緱涓?prompt + 澶氳疆鍘嗗彶 + 绛旀锛孠V cache ~500 MB銆?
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
            32768,
        );
        // Anchor `2026-05-27-no-code-synthesized-language-anchor.md` 搂5
        // 淇濂戠害 #2: the verbatim request body (clipped to 8 KB) must
        // be in cozmio.log so an auditor can reproduce the conversation
        // from log alone, with no code-synthesized summary acting as a
        // proxy.
        if let Ok(body) = serde_json::to_string(&req) {
            log::info!(
                "[recall_agent::provider] raw_request_body: model={} {}",
                self.model,
                clip_8kb(&body),
            );
        }
        let request_start = std::time::Instant::now();

        // RP-2: notify sink that the HTTP request is about to be sent.
        sink.on_provider_request_started(self.provider_type(), &self.model);

        let send_future = self.http.post(&url).json(&req).send();

        let resp: reqwest::Response = match tokio::time::timeout(
            self.response_start_timeout,
            send_future,
        )
        .await
        {
            Err(_) => {
                let elapsed = request_start.elapsed().as_secs_f64();
                log::warn!(
                    "[recall_agent::provider] raw_error_body: kind=response_start_timeout timeout_secs={} elapsed={:.1}s url={} model={}",
                    self.response_start_timeout.as_secs(),
                    elapsed,
                    url,
                    self.model,
                );
                sink.on_model_slot_released(request_source);
                return Err(format!(
                    "ollama chat response start timed out after {}s",
                    self.response_start_timeout.as_secs()
                ));
            }
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                let elapsed = request_start.elapsed().as_secs_f64();
                let raw = e.to_string();
                log::warn!(
                    "[recall_agent::provider] raw_error_body: kind=http_transport elapsed={:.1}s url={} model={} body={}",
                    elapsed, url, self.model, clip_8kb(&raw),
                );
                sink.on_model_slot_released(request_source);
                return Err(format!("ollama chat request failed: {}", raw));
            }
        };

        let status = resp.status();
        log::info!(
            "[recall_agent::provider] raw_response_status: {} model={}",
            status.as_u16(),
            self.model,
        );
        if !status.is_success() {
            let txt = resp.text().await.unwrap_or_default();
            let elapsed = request_start.elapsed().as_secs_f64();
            log::warn!(
                "[recall_agent::provider] raw_error_body: kind=http_status status={} elapsed={:.1}s model={} body={}",
                status.as_u16(), elapsed, self.model, clip_8kb(&txt),
            );
            sink.on_model_slot_released(request_source);
            return Err(format!("{}\n{}", status.as_u16(), clip_8kb(&txt)));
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
            // no chunk, the upstream is wedged …abort rather than make the
            // user stare at "thinking..." forever.
            let chunk_result =
                tokio::time::timeout(HEARTBEAT_TIMEOUT, response_stream.chunk()).await;

            let bytes: Vec<u8> = match chunk_result {
                Err(_) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    log::warn!(
                        "[recall_agent::provider] raw_error_body: kind=stream_heartbeat heartbeat_secs={} elapsed={:.1}s model={}",
                        HEARTBEAT_TIMEOUT.as_secs(), elapsed, self.model,
                    );
                    sink.on_model_slot_released(request_source);
                    return Err(HEARTBEAT_TIMEOUT.as_secs().to_string());
                }
                Ok(Err(e)) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    let raw = e.to_string();
                    log::warn!(
                        "[recall_agent::provider] raw_error_body: kind=stream_read_failed elapsed={:.1}s model={} body={}",
                        elapsed, self.model, clip_8kb(&raw),
                    );
                    sink.on_model_slot_released(request_source);
                    return Err(raw);
                }
                Ok(Ok(None)) => break, // stream ended
                Ok(Ok(Some(b))) => b.to_vec(),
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
                            e,
                            self.model
                        );
                        continue;
                    }
                };
                if line_str.is_empty() {
                    continue;
                }

                // Anchor 搂5 淇濂戠害 #2: every successful NDJSON line is
                // mirrored to the sink so trace/final-result consumers can
                // inspect upstream evidence. Keep the per-token main-log
                // mirror at DEBUG; INFO-level streaming lines can dominate
                // cozmio.log and make the desktop feel stuck during chat.
                log::debug!(
                    "[recall_agent::provider] raw_chunk_in: {}",
                    clip_8kb(line_str),
                );
                sink.on_raw_line(line_str);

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
                        // Anchor 搂2.1: surface tool requests verbatim so
                        // the UI can render `name(args_json)` without any
                        // code-synthesized label. Ollama emits the entire
                        // arguments object atomically on the last chunk
                        // (no field-level streaming), so re-serializing
                        // the parsed `Value` is faithful to the upstream
                        // bytes modulo key order.
                        for tc in tcs {
                            let args_json =
                                serde_json::to_string(&tc.function.arguments).unwrap_or_default();
                            sink.on_tool_call_started(&tc.function.name, &args_json);
                        }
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

        // Drain any trailing partial line (defensive …ollama always ends with \n).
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

        // Anchor 搂5 淇濂戠害 #2: signal stream end with raw upstream
        // numbers so the UI can render `ProviderEnded` (or omit it) and
        // the reactor can construct a `RawChunk::ProviderEnded` for
        // RecallChatReply / cozmio.log auditing.
        sink.on_provider_ended(&finish_reason, prompt_tokens, completion_tokens);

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

        // RP-2: release model slot on successful completion.
        sink.on_model_slot_released(request_source);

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
    /// Maximum tokens the model may generate. Without this, some proxies
    /// (especially Gemini-compatible ones) default to 0 or a very low cap,
    /// causing the model to return `finish_reason=stop` with
    /// `completion_tokens=0` on the turn after tool calls.
    max_tokens: u32,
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
/// - `images` ->content parts array (vision)
/// - `thinking` field is NOT sent (Ollama-specific)
/// - `tool_calls` and `tool` role messages pass through as-is
fn chat_message_to_openai_with_tool_id(
    msg: &ChatMessage,
    tool_call_id: Option<&str>,
) -> serde_json::Value {
    let role = &msg.role;

    if role == "tool" {
        let mut obj = serde_json::json!({
            "role": role,
            "content": msg.content,
        });
        if let Some(id) = tool_call_id {
            obj["tool_call_id"] = serde_json::Value::String(id.to_string());
        }
        return obj;
    }

    // Assistant messages with tool_calls: pass through tool_calls, content as-is.
    if let Some(tcs) = &msg.tool_calls {
        let tool_calls_json: Vec<serde_json::Value> = tcs
            .iter()
            .map(|tc| {
                let mut obj = serde_json::json!({
                    "type": "function",
                    "function": {
                        "name": tc.function.name,
                        "arguments": tc.function.arguments,
                    }
                });
                if let Some(id) = &tc.id {
                    obj["id"] = serde_json::Value::String(id.clone());
                }
                obj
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

/// Convert a multi-turn transcript to OpenAI-compatible wire messages.
///
/// OpenAI-compatible providers require the assistant tool call `id` and the
/// following `role=tool` message's `tool_call_id` to match. Cozmio keeps the
/// conversation state provider-neutral, so this conversion derives the next
/// tool result id from the immediately preceding assistant tool calls.
fn chat_messages_to_openai(messages: &[ChatMessage]) -> Vec<serde_json::Value> {
    let mut out = Vec::with_capacity(messages.len());
    let mut pending_tool_call_ids: std::collections::VecDeque<String> =
        std::collections::VecDeque::new();

    for msg in messages {
        let tool_call_id = if msg.role == "tool" {
            pending_tool_call_ids.pop_front()
        } else {
            None
        };

        let obj = chat_message_to_openai_with_tool_id(msg, tool_call_id.as_deref());

        if let Some(tcs) = &msg.tool_calls {
            pending_tool_call_ids.clear();
            for (idx, tc) in tcs.iter().enumerate() {
                let id = tc
                    .id
                    .clone()
                    .unwrap_or_else(|| format!("cozmio_tool_call_{}", idx));
                pending_tool_call_ids.push_back(id);
            }
        }

        out.push(obj);
    }

    out
}

pub struct OpenAICompatibleProvider {
    endpoint: String,
    api_key: Option<String>,
    model: String,
    http: reqwest::Client,
}

fn normalize_openai_endpoint(endpoint: &str) -> String {
    endpoint.trim().trim_end_matches('/').to_string()
}

impl OpenAICompatibleProvider {
    pub fn new(endpoint: &str, api_key: Option<&str>, model: &str) -> Self {
        let http = reqwest::Client::builder()
            .no_proxy()
            .connect_timeout(Duration::from_secs(15))
            .build()
            .expect("build reqwest client");
        Self {
            endpoint: normalize_openai_endpoint(endpoint),
            api_key: api_key.map(str::to_string),
            model: model.to_string(),
            http,
        }
    }

    fn models_url(&self) -> String {
        format!("{}/models", self.endpoint)
    }

    fn chat_completions_url(&self) -> String {
        format!("{}/chat/completions", self.endpoint)
    }

    fn with_auth(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self.api_key.as_deref() {
            Some(api_key) if !api_key.is_empty() => {
                request.header("Authorization", format!("Bearer {}", api_key))
            }
            _ => request,
        }
    }
}

#[async_trait]
impl ChatProvider for OpenAICompatibleProvider {
    /// Lightweight liveness probe: GET {base_url}/models with auth header.
    ///
    /// Errors are propagated verbatim per anchor 搂2.1 #4 …no
    /// "OpenAI-compatible health check returned" prefix that disguises
    /// raw upstream evidence as code-authored prose.
    async fn health_check(&self) -> Result<(), String> {
        let url = self.models_url();
        let request_start = std::time::Instant::now();
        let resp: reqwest::Response =
            self.with_auth(self.http.get(&url))
                .send()
                .await
                .map_err(|e| {
                    model_transport_error(
                        &url,
                        &self.model,
                        request_start.elapsed().as_secs_f64(),
                        &e.to_string(),
                    )
                })?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(model_status_error(
                status.as_u16(),
                &url,
                &self.model,
                &body,
            ));
        }
        Ok(())
    }

    /// SSE streaming chat: POST {base_url}/chat/completions with stream=true.
    ///
    /// Parses `data: ` prefixed SSE lines, accumulates tool calls by index,
    /// and feeds thinking/content deltas to the sink in real time.
    ///
    /// Retries on 5xx and transport errors up to `MAX_RETRIES` times with
    /// exponential backoff. 4xx errors are not retried. Each retry is
    /// announced to the sink via `on_retry()` so the UI can show progress.
    async fn chat_with_chunks(
        &self,
        messages: &[ChatMessage],
        tools: &[serde_json::Value],
        sink: &mut dyn ChatChunkSink,
    ) -> Result<ChatResponse, String> {
        const MAX_RETRIES: u32 = 3;
        const BASE_WAIT_SECS: u64 = 2;

        // Convert messages to OpenAI wire format.
        let openai_messages: Vec<serde_json::Value> = chat_messages_to_openai(messages);

        let url = self.chat_completions_url();
        let req_body = OpenAIChatRequest {
            model: &self.model,
            messages: &openai_messages,
            tools,
            stream: true,
            // 65536: cloud models have large context windows (128k+).
            // 8192 was causing the model to stop after ~4 tool-call rounds
            // because accumulated output tokens hit the cap. Let it grow.
            max_tokens: 65536,
            stream_options: Some(serde_json::json!({"include_usage": true})),
        };

        log::debug!(
            "[recall_agent::provider] openai_compatible chat request: model={} messages_len={} tools_len={} stream=true",
            self.model,
            messages.len(),
            tools.len(),
        );
        // Anchor 搂5 淇濂戠害 #2: log the verbatim request body (clipped
        // to 8 KB) so an auditor can reconstruct the conversation
        // entirely from cozmio.log.
        if let Ok(body) = serde_json::to_string(&req_body) {
            log::info!(
                "[recall_agent::provider] raw_request_body: model={} {}",
                self.model,
                clip_8kb(&body),
            );
        }

        // RP-2: notify sink that the HTTP request is about to be sent.
        // OpenAICompatibleProvider does NOT go through ModelCallCoordinator,
        // so skip model slot callbacks but still emit provider_request_started.
        sink.on_provider_request_started(self.provider_type(), &self.model);

        // --- Retry loop: connect + initial status check ---
        let mut attempt: u32 = 0;
        let resp: reqwest::Response = loop {
            attempt += 1;
            let request_start = std::time::Instant::now();

            let send_result: Result<reqwest::Response, reqwest::Error> = self
                .with_auth(self.http.post(&url))
                .header("Content-Type", "application/json")
                .json(&req_body)
                .send()
                .await;

            let resp = match send_result {
                Ok(r) => r,
                Err(e) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    let raw = e.to_string();
                    let err = model_transport_error(&url, &self.model, elapsed, &raw);
                    log::warn!(
                        "[recall_agent::provider] raw_error_body: kind=http_transport elapsed={:.1}s url={} model={} body={}",
                        elapsed, url, self.model, clip_8kb(&err),
                    );
                    if attempt < MAX_RETRIES {
                        let wait = BASE_WAIT_SECS * (1 << (attempt - 1));
                        sink.on_retry(attempt + 1, MAX_RETRIES, &err, wait);
                        log::info!(
                            "[recall_agent::provider] retry: attempt={}/{} wait={}s",
                            attempt + 1,
                            MAX_RETRIES,
                            wait,
                        );
                        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                        continue;
                    }
                    return Err(err);
                }
            };

            let status = resp.status();
            log::info!(
                "[recall_agent::provider] raw_response_status: {} model={}",
                status.as_u16(),
                self.model,
            );

            if status.is_success() {
                break resp;
            }

            let txt = resp.text().await.unwrap_or_default();
            let elapsed = request_start.elapsed().as_secs_f64();
            let status_code = status.as_u16();
            let err = model_status_error(status_code, &url, &self.model, &txt);
            log::warn!(
                "[recall_agent::provider] raw_error_body: kind=http_status status={} elapsed={:.1}s model={} body={}",
                status_code, elapsed, self.model, clip_8kb(&err),
            );

            // 4xx: client error, do not retry.
            if (400..500).contains(&status_code) {
                return Err(err);
            }

            // 5xx: server error, retry if attempts remain.
            if attempt < MAX_RETRIES {
                let wait = BASE_WAIT_SECS * (1 << (attempt - 1));
                sink.on_retry(attempt + 1, MAX_RETRIES, &err, wait);
                log::info!(
                    "[recall_agent::provider] retry: attempt={}/{} wait={}s status={}",
                    attempt + 1,
                    MAX_RETRIES,
                    wait,
                    status_code,
                );
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                continue;
            }

            return Err(err);
        };

        // --- SSE stream parsing ---
        let request_start = std::time::Instant::now();
        let mut accumulated_thinking = String::new();
        let mut accumulated_content = String::new();
        // Tool call accumulation: index ->(name, arguments_buffer).
        let mut tool_call_accum: std::collections::HashMap<
            usize,
            (Option<String>, String, String),
        > = std::collections::HashMap::new();
        let mut prompt_tokens: u32 = 0;
        let mut completion_tokens: u32 = 0;
        let mut finish_reason: String = "stop".to_string();
        let mut byte_buf: Vec<u8> = Vec::with_capacity(8 * 1024);

        let mut response_stream = resp;
        loop {
            let chunk_result =
                tokio::time::timeout(HEARTBEAT_TIMEOUT, response_stream.chunk()).await;

            let bytes: Vec<u8> = match chunk_result {
                Err(_) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    let err = model_stream_heartbeat_error(
                        &self.model,
                        HEARTBEAT_TIMEOUT.as_secs(),
                        elapsed,
                    );
                    log::warn!(
                        "[recall_agent::provider] raw_error_body: kind=stream_heartbeat heartbeat_secs={} elapsed={:.1}s model={}",
                        HEARTBEAT_TIMEOUT.as_secs(), elapsed, self.model,
                    );
                    return Err(err);
                }
                Ok(Err(e)) => {
                    let elapsed = request_start.elapsed().as_secs_f64();
                    let raw = e.to_string();
                    let err = model_stream_read_error(&self.model, elapsed, &raw);
                    log::warn!(
                        "[recall_agent::provider] raw_error_body: kind=stream_read_failed elapsed={:.1}s model={} body={}",
                        elapsed, self.model, clip_8kb(&err),
                    );
                    return Err(err);
                }
                Ok(Ok(None)) => break, // stream ended
                Ok(Ok(Some(b))) => b.to_vec(),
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

                // Anchor 搂5 淇濂戠害 #2: every successful SSE line is
                // mirrored to the sink (with the `data: ` prefix stripped,
                // so consumers see the raw JSON the model emitted). Keep the
                // per-token main-log mirror at DEBUG for the same reason as
                // the Ollama NDJSON path above.
                log::debug!(
                    "[recall_agent::provider] raw_chunk_in: {}",
                    clip_8kb(line_str),
                );

                // SSE: lines must start with "data: ".
                let data = match line_str.strip_prefix("data: ") {
                    Some(d) => d,
                    None => {
                        // Lines like "event: ..." or comments …skip.
                        continue;
                    }
                };

                sink.on_raw_line(data);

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
                    // Tool calls (incremental …name in first chunk, arguments streamed).
                    if let Some(tc_deltas) = &choice.delta.tool_calls {
                        for delta in tc_deltas {
                            let entry = tool_call_accum
                                .entry(delta.index)
                                .or_insert_with(|| (None, String::new(), String::new()));
                            if let Some(id) = &delta.id {
                                if !id.is_empty() {
                                    entry.0 = Some(id.clone());
                                }
                            }
                            if let Some(name) =
                                &delta.function.as_ref().and_then(|f| f.name.as_deref())
                            {
                                if !name.is_empty() {
                                    entry.1 = name.to_string();
                                }
                            }
                            if let Some(args) =
                                &delta.function.as_ref().and_then(|f| f.arguments.as_deref())
                            {
                                entry.2.push_str(args);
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
                tool_call_accum.get(idx).map(|(id, name, args)| {
                    let arguments: serde_json::Value = serde_json::from_str(args)
                        .unwrap_or_else(|_| serde_json::Value::String(args.clone()));
                    ToolCallRequest {
                        id: id
                            .clone()
                            .or_else(|| Some(format!("cozmio_tool_call_{}", idx))),
                        function: ToolCallFunction {
                            name: name.clone(),
                            arguments,
                        },
                    }
                })
            })
            .collect();

        // Anchor 搂2.1 #5: surface the OpenAI-side tool calls verbatim
        // (the model's `name` + the raw streamed `arguments` text). Used
        // by the reactor to push `RawChunk::ToolCallStarted` so the UI
        // shows `name(args_json)` without any client synthesis.
        for idx in &indices {
            if let Some((_id, name, args_raw)) = tool_call_accum.get(idx) {
                sink.on_tool_call_started(name, args_raw);
            }
        }

        // v2 RP-8: removed combined_content markdown blockquote fallback;
        // see ollama path comment above.

        // Anchor 搂5 淇濂戠害 #2: signal stream end with raw upstream
        // numbers.
        sink.on_provider_ended(&finish_reason, prompt_tokens, completion_tokens);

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

/// Model-visible tool specs from the tool registry.
///
/// Single source of truth: `tools::registry::recall_tool_pool_profile()`.
/// Do not maintain a parallel list here; Recall should only expose tools that
/// this harness can actually dispatch.
pub fn recall_tool_specs() -> Vec<serde_json::Value> {
    cozmio_tools::registry::recall_model_specs()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openai_compatible_endpoint_preserves_root_base_url() {
        let provider = OpenAICompatibleProvider::new(
            "https://api.gmi-serving.com/",
            Some("test-key"),
            "test-model",
        );

        assert_eq!(provider.endpoint, "https://api.gmi-serving.com");
        assert_eq!(provider.models_url(), "https://api.gmi-serving.com/models");
        assert_eq!(
            provider.chat_completions_url(),
            "https://api.gmi-serving.com/chat/completions"
        );
    }

    #[test]
    fn openai_compatible_endpoint_preserves_existing_v1_base_url() {
        let provider = OpenAICompatibleProvider::new(
            "https://api.gmi-serving.com/v1/",
            Some("test-key"),
            "test-model",
        );

        assert_eq!(provider.endpoint, "https://api.gmi-serving.com/v1");
        assert_eq!(
            provider.models_url(),
            "https://api.gmi-serving.com/v1/models"
        );
        assert_eq!(
            provider.chat_completions_url(),
            "https://api.gmi-serving.com/v1/chat/completions"
        );
    }

    #[test]
    fn recall_tool_specs_returns_registry_specs() {
        let specs = recall_tool_specs();
        let registry_specs = cozmio_tools::registry::recall_tool_pool_profile().model_specs();
        assert_eq!(specs.len(), registry_specs.len());
        let names: Vec<&str> = specs
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap())
            .collect();
        let registry_names: Vec<&str> = registry_specs
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names, registry_names,
            "recall_tool_specs names must match model-visible registry"
        );
    }

    #[test]
    fn evidence_tools_specs_present_with_required_args() {
        let specs = recall_tool_specs();
        let by_name: std::collections::HashMap<String, &serde_json::Value> = specs
            .iter()
            .map(|s| (s["function"]["name"].as_str().unwrap().to_string(), s))
            .collect();
        for (name, expected_required) in [
            ("read", "path"),
            ("grep", "pattern"),
            ("glob", "pattern"),
            ("write", "path"),
            ("write", "mode"),
            ("TaskCreate", "subject"),
            ("TaskCreate", "description"),
            ("TaskGet", "taskId"),
            ("TaskUpdate", "taskId"),
            ("TaskUpdate", "status"),
        ] {
            let s = by_name
                .get(name)
                .unwrap_or_else(|| panic!("missing {} tool spec", name));
            let required = s["function"]["parameters"]["required"]
                .as_array()
                .unwrap_or_else(|| panic!("{} missing required[]", name));
            assert!(
                required.iter().any(|v| v == expected_required),
                "{} must require '{}'",
                name,
                expected_required
            );
        }
    }

    #[test]
    fn legacy_source_specific_tools_are_not_model_visible() {
        let specs = recall_tool_specs();
        for legacy in ["grep_screen", "read_screen", "grep_memory", "read_memory"] {
            assert!(
                specs.iter().all(|s| s["function"]["name"] != legacy),
                "{legacy} must not be part of the model-visible tool surface"
            );
        }
    }

    #[test]
    fn tool_specs_descriptions_use_existential_voice() {
        // RP-2 (2026-05-27): descriptions must be short (鈮?00 chars,
        // char-counted not byte-counted), use existential voice, and
        // contain no imperative role-play words. Limit relaxed from 80
        // ->100 to fit the "(杩囨浮鎬?...)" hints on the legacy 4 tools.
        const MAX_DESC_CHARS: usize = 100;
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

        for (name, desc) in &by_name {
            let chars = desc.chars().count();
            assert!(
                chars <= MAX_DESC_CHARS,
                "{} description exceeds {} chars (got {}): {}",
                name,
                MAX_DESC_CHARS,
                chars,
                desc
            );
            for forbidden in ["蹇呴』", "浣犳槸", "绂佹"] {
                assert!(
                    !desc.contains(forbidden),
                    "{} description contains forbidden word '{}'",
                    name,
                    forbidden
                );
            }
        }

        // Spot-check key terms present on the generic model-visible surface.
        assert!(by_name["read"].contains("璇诲彇"));
        assert!(by_name["grep"].contains("鎼滅储"));
        assert!(by_name["glob"].contains("鍒楀嚭"));
        assert!(by_name["write"].contains("write"));
        for legacy in ["grep_screen", "read_screen", "grep_memory", "read_memory"] {
            assert!(
                !by_name.contains_key(legacy),
                "{legacy} must not be part of the model-visible tool surface"
            );
        }
    }

    #[test]
    fn recall_tool_specs_include_real_agent_and_hide_legacy_tools() {
        let specs = recall_tool_specs();
        let names: Vec<&str> = specs
            .iter()
            .map(|s| s["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            vec![
                "read",
                "grep",
                "glob",
                "write",
                "edit",
                "bash",
                "web_fetch",
                "get_screenshot",
                "memory_search",
                "Skill",
                "TaskCreate",
                "TaskList",
                "TaskGet",
                "TaskUpdate",
                "agent"
            ]
        );
        for legacy in ["grep_screen", "read_screen", "grep_memory", "read_memory"] {
            assert!(
                !names.contains(&legacy),
                "{legacy} must not be part of the model-visible tool surface"
            );
        }
    }

    #[test]
    fn compute_chat_status_tool_calls_first() {
        // tool_calls non-empty wins over any other signal …even when
        // finish_reason is "stop" (some ollama versions emit `stop`
        // alongside tool_calls).
        let tcs = vec![ToolCallRequest {
            id: None,
            function: ToolCallFunction {
                name: "grep".to_string(),
                arguments: serde_json::json!({"pattern": "x"}),
            },
        }];
        assert_eq!(
            compute_chat_status(&tcs, "stop", 5, "", ""),
            ChatResponseStatus::ToolCallsRequested
        );
    }

    #[test]
    fn openai_message_conversion_preserves_tool_call_ids() {
        let messages = vec![
            ChatMessage {
                role: "assistant".to_string(),
                content: String::new(),
                thinking: None,
                tool_calls: Some(vec![ToolCallRequest {
                    id: Some("call-1".to_string()),
                    function: ToolCallFunction {
                        name: "read".to_string(),
                        arguments: serde_json::json!({"path": "~/.cozmio/world/current.md"}),
                    },
                }]),
                images: None,
            },
            ChatMessage {
                role: "tool".to_string(),
                content: r#"{"output":"ok"}"#.to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
        ];

        let converted = chat_messages_to_openai(&messages);
        assert_eq!(converted[0]["tool_calls"][0]["id"], "call-1");
        assert_eq!(converted[1]["tool_call_id"], "call-1");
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
        // v2 RP-5: empty content + empty tool_calls ->EmptyCompletion,
        // regardless of thinking length or completion_tokens. The model
        // gave us nothing consumable; thinking is preserved separately.
        match compute_chat_status(&[], "stop", 0, "", "") {
            ChatResponseStatus::EmptyCompletion => {}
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
            ChatResponseStatus::EmptyCompletion => {}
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
            ChatResponseStatus::EmptyCompletion => {}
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
    fn response_start_timeout_respects_route_timeout_floor() {
        assert_eq!(response_start_timeout(240), Duration::from_secs(240));
        assert_eq!(response_start_timeout(1), HEARTBEAT_TIMEOUT);
    }

    #[test]
    fn model_error_helpers_keep_api_facts_visible() {
        let status = model_status_error(
            402,
            "http://localhost:8317/v1/chat/completions",
            "gemini-3-flash-agent",
            r#"{"error":"quota"}"#,
        );
        assert!(status.contains("status=402"));
        assert!(status.contains("url=http://localhost:8317/v1/chat/completions"));
        assert!(status.contains("model=gemini-3-flash-agent"));
        assert!(status.contains(r#"body={"error":"quota"}"#));

        let transport = model_transport_error(
            "http://localhost:8317/v1/models",
            "gemini-3-flash-agent",
            0.2,
            "connection refused",
        );
        assert!(transport.contains("url=http://localhost:8317/v1/models"));
        assert!(transport.contains("model=gemini-3-flash-agent"));
        assert!(transport.contains("elapsed_s=0.2"));
        assert!(transport.contains("error=connection refused"));
    }

    #[test]
    fn provider_new_stores_response_start_timeout() {
        let p = OllamaChatProvider::new("http://localhost:11434/", "qwen3-vl:4b", 120);
        assert_eq!(p.response_start_timeout, Duration::from_secs(120));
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
        // CRITICAL: ollama rejects `"thinking": null` …None must be skipped, not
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
                "content": "姝ｆ枃",
                "thinking": "鎴戝厛鎯虫兂..."
            },
            "done": true,
            "done_reason": "stop",
            "prompt_eval_count": 100,
            "eval_count": 50
        }"#;
        let resp: OllamaChatResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.message.thinking.as_deref(), Some("鎴戝厛鎯虫兂..."));
        assert_eq!(resp.message.content, "姝ｆ枃");
    }

    #[test]
    fn ollama_chat_response_without_thinking_still_parses() {
        // Non-thinking models (qwen2.5, llama3, … omit the field entirely.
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
        // into `content` …empty content + empty tool_calls always becomes
        // EmptyCompletion regardless of thinking length. This serialization
        // test pins the upstream OllamaChatResponse shape so the chat()
        // boundary can reliably populate `chat_result.thinking` non-empty
        // exactly when ollama emitted thinking.
        let json = r#"{
            "message": {
                "role": "assistant",
                "content": "姝ｆ枃",
                "thinking": "鎴戝厛鎯虫兂..."
            },
            "done": true,
            "done_reason": "stop",
            "prompt_eval_count": 100,
            "eval_count": 50
        }"#;
        let resp: OllamaChatResponse = serde_json::from_str(json).unwrap();
        assert_eq!(resp.message.thinking.as_deref(), Some("鎴戝厛鎯虫兂..."));
        // Raw thinking is preserved verbatim on the wire; the chat()
        // boundary copies it into ChatResponse.thinking via
        // body.message.thinking.clone().unwrap_or_default(). Empty-string
        // semantics: when the field is absent, ChatResponse.thinking is "".
        assert_eq!(resp.message.content, "姝ｆ枃");
    }

    #[test]
    fn ollama_chat_response_parses_tool_calls() {
        let raw = r#"{
            "model": "qwen3-vl:4b",
            "message": {
                "role": "assistant",
                "content": "",
                "tool_calls": [{"function": {"name": "grep", "arguments": {"pattern": "RK3588", "path": "world", "output_mode": "content"}}}]
            },
            "done": true,
            "done_reason": "tool_call",
            "prompt_eval_count": 100,
            "eval_count": 50
        }"#;
        let r: OllamaChatResponse = serde_json::from_str(raw).unwrap();
        let tc = r.message.tool_calls.unwrap();
        assert_eq!(tc.len(), 1);
        assert_eq!(tc[0].function.name, "grep");
        assert_eq!(tc[0].function.arguments["pattern"], "RK3588");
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
        // can pin the error format that the log line carries …the same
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
            content: "Answer in one sentence: what is a ReAct loop?".to_string(),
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
                content: "Use the generic grep tool to locate screen evidence under world/. If the user asks where they saw 7B quantization, call grep with pattern=\"7B quantization\".".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: "test query about 7B quantization".to_string(),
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
        // If model did pick a tool, validate it is in the registry-backed
        // Recall HTTP profile that the HTTP client uses before issuing calls.
        let http_profile = cozmio_tools::registry::recall_http_tool_pool_profile();
        for tc in &resp.tool_calls {
            assert!(
                http_profile.has_executable(tc.function.name.as_str()),
                "tool_call name must be in registry-backed Recall HTTP profile, got: {}",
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
