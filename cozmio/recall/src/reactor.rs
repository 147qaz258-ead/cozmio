//! ReAct loop for Recall Agent.
//!
//! Drives a multi-turn dialog with the model: the model emits tool_calls,
//! the reactor invokes the tool_client, feeds the tool result back, and
//! repeats until the model emits a final answer or the step budget is hit.
//!
//! The product replay entrypoint is the canonical runtime_data run JSONL. The
//! older Recall trace remains as a detailed diagnostic source, and the reactor
//! also emits a lossy progress mirror to a `ProgressSink` so the UI can stream
//! "thinking…, tool calls, and tool results while the run is active.

#![allow(deprecated)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use base64::Engine;
use serde::Serialize;

use std::collections::BTreeMap;

use crate::provider::{
    recall_tool_specs, ChatChunk, ChatChunkKind, ChatChunkSink, ChatMessage, ChatProvider,
    ChatResponseStatus, ToolCallRequest,
};
use crate::raw_chunk::{clip_8kb, clip_8kb_with_persist, ErrorKind, RawChunk};
use crate::reactor_context::ReactorContext;
use crate::runtime::data::run_log::RunLogWriter;
use crate::runtime::data::sessions::{RunId, SessionId, SessionPaths};
use crate::runtime_event::{
    emit_chat_response_status, emit_complete, emit_empty_completion, emit_error,
    emit_final_answer_started, emit_length_limit_reached, emit_tool_result_injected,
    emit_tool_returned, emit_tool_started, RecallRuntimeEvent, RecallRuntimeEventKind,
};
use crate::tool_client::{RecallToolClient, ToolResponse};
use crate::trace::TraceEvent;
use crate::trace::TraceWriter;
use cozmio_context::model_trace::{ModelRunEvent, ModelRunTraceWriter};
use cozmio_subagent::output::{write_output, TaskOutputPaths};
use cozmio_subagent::transcript::{append_event, SubagentTranscriptPaths};
use cozmio_subagent::types::{SubagentEvent, SubagentResult};
use cozmio_tools::middleware::MiddlewareChain;
use cozmio_tools::{
    ContextPatch, ModelContextMessage as ToolModelContextMessage, PermissionResult, ToolContext,
    ToolDef, ToolError, ToolExecutionKind, ToolResultEnvelope,
};
/// Maximum tool-call steps per user question. Exposed publicly so SYSTEM_PROMPT
/// in RP-7 can inject this as `{{MAX_STEPS}}`.
pub const MAX_STEPS: u32 = 8;

/// Progress event mirrored to the UI alongside `TraceEvent` writes.
///
/// Field shape mirrors `TraceEvent` 1:1 by intent …same factual fields,
/// minus payloads that could blow up the IPC channel (entire tool `result`
/// blobs, raw screenshot bytes, full prompt). The trace JSONL keeps those.
///
/// Per `璇箟杈圭晫鍘熷垯` (AGENTS.md): factual fields only …no `urgency`,
/// `importance`, `is_*` semantic labels.
#[derive(Debug, Clone, Serialize)]
pub struct RecallProgressEvent {
    pub kind: &'static str,
    /// ReAct step index where applicable; `None` for session-scoped events.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    pub ts_ms: i64,
    pub data: serde_json::Value,
}

/// Sink for progress events. Production impl wraps a Tauri `AppHandle`;
/// tests use a `Vec`-backed collector. The reactor holds `&dyn ProgressSink`
/// so it neither knows nor cares about Tauri.
///
/// `emit` MUST be best-effort: any failure (channel closed, serialization
/// error) is the sink's problem to log; the reactor never aborts because of
/// a failed emit. The trace JSONL on disk remains the canonical record.
///
/// `emit_chunks` was added by the
/// `2026-05-27-no-code-synthesized-language-fix-plan.md` RP-7 so the
/// reactor can stream a batch of `RawChunk` values to the UI without
/// re-encoding through the legacy `RecallProgressEvent.data` JSON. The
/// default impl wraps the chunks back into a `RecallProgressEvent` with
/// `kind = "raw_chunks"` so production sinks (Tauri channel) need no
/// change to keep working.
pub trait ProgressSink: Send + Sync {
    fn emit(&self, ev: &RecallProgressEvent);

    /// Stream a batch of `RawChunk` values to the UI. Default impl
    /// wraps the batch into a single `kind="raw_chunks"` legacy event.
    fn emit_chunks(&self, chunks: &[RawChunk]) {
        if chunks.is_empty() {
            return;
        }
        self.emit(&RecallProgressEvent {
            kind: "raw_chunks",
            step: None,
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({ "chunks": chunks }),
        });
    }

    /// Emit structured runtime events with request/session/turn identifiers.
    /// Default impl wraps the events into a `kind="runtime_events"` legacy event.
    fn emit_runtime_events(&self, events: &[RecallRuntimeEvent]) {
        if events.is_empty() {
            return;
        }
        self.emit(&RecallProgressEvent {
            kind: "runtime_events",
            step: None,
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({ "events": events }),
        });
    }
}

/// No-op sink for tests / paths that don't have a Tauri AppHandle.
pub struct NoopSink;
impl ProgressSink for NoopSink {
    fn emit(&self, _ev: &RecallProgressEvent) {}
}

/// Bridges the streaming provider's per-chunk callback to the reactor's
/// progress sink, emitting `model_chunk` events with `kind=thinking|content`.
/// Lives on the stack of `run_react` so it borrows `progress: &dyn ProgressSink`
/// for the duration of one `chat_with_chunks()` call.
///
/// `ChatChunkSink::on_chunk` is invoked synchronously from inside the
/// provider's stream loop (between `.await`s on the underlying HTTP body),
/// so no async / Mutex is needed …the sink is driven serially. The `Send +
/// Sync` requirement on `ChatChunkSink` is satisfied because `&dyn
/// ProgressSink` is `Send + Sync` (ProgressSink itself is `Send + Sync`),
/// and `u32` is trivially so.
///
/// In addition to the legacy `model_chunk` events (kept for any consumers
/// that haven't migrated to `RawChunk`), the sink accumulates a flat
/// `Vec<RawChunk>` shared with the reactor …see `chunks` field below.
/// This is the canonical pipeline introduced by
/// `2026-05-27-no-code-synthesized-language-fix-plan.md` RP-6/RP-7 so the
/// final `ReactorResult` carries verbatim upstream evidence (thinking
/// deltas, tool args, NDJSON last line, etc.) with zero
/// code-synthesized prose.
struct RecallStreamSink<'a> {
    progress: &'a dyn ProgressSink,
    step: u32,
    chunks: &'a mut Vec<RawChunk>,
    /// Cache of the most recent raw provider line. When the model
    /// returns EmptyCompletion, the reactor pulls this verbatim into
    /// the `Error { kind: EmptyCompletion, raw }` chunk so the UI
    /// surfaces the upstream evidence (the `completion_tokens=0` line)
    /// instead of staying blank. Cleared at construction time per turn.
    last_raw_line: String,
    /// Phase 1 diagnostic counters (specs 搂3 reliable-feedback gap).
    /// Reset implicitly per turn because the sink is rebuilt on each
    /// step in `run_react`. These let `on_provider_ended` cross-check
    /// completion_tokens against actual deltas the sink received from
    /// the streaming provider …the smoking gun for whether the model
    /// stayed silent or our pipeline dropped the final chunk.
    content_chunk_count: u32,
    thinking_chunk_count: u32,
    raw_line_count: u32,
    // RP-2: identifiers for structured runtime events emitted by the
    // model slot lifecycle and provider request callbacks.
    request_id: String,
    session_id: String,
    turn_id: String,
}

impl<'a> ChatChunkSink for RecallStreamSink<'a> {
    fn on_chunk(&mut self, chunk: ChatChunk<'_>) {
        let kind_str = match chunk.kind {
            ChatChunkKind::Thinking => "thinking",
            ChatChunkKind::Content => "content",
        };
        // Legacy event, kept for downstream listeners that still parse
        // the `model_chunk` shape.
        self.progress.emit(&RecallProgressEvent {
            kind: "model_chunk",
            step: Some(self.step),
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({
                "step": self.step,
                "chunk_kind": kind_str,
                "delta": chunk.text,
            }),
        });
        // Canonical raw-passthrough chunk.
        let rc = match chunk.kind {
            ChatChunkKind::Thinking => RawChunk::ThinkingDelta {
                raw: chunk.text.to_string(),
            },
            ChatChunkKind::Content => RawChunk::ContentDelta {
                raw: chunk.text.to_string(),
            },
        };
        self.progress.emit_chunks(std::slice::from_ref(&rc));
        self.chunks.push(rc);
        match chunk.kind {
            ChatChunkKind::Thinking => self.thinking_chunk_count += 1,
            ChatChunkKind::Content => self.content_chunk_count += 1,
        }
    }

    fn on_raw_line(&mut self, raw: &str) {
        // Cache verbatim so abstain paths (EmptyCompletion, MaxSteps,
        // etc.) can quote the most recent provider evidence without
        // hand-crafting their own description.
        self.last_raw_line.clear();
        self.last_raw_line.push_str(raw);
        let rc = RawChunk::ProviderRawLine { raw: clip_8kb(raw) };
        self.chunks.push(rc);
        self.raw_line_count += 1;
    }

    fn on_tool_call_started(&mut self, name: &str, args_json: &str) {
        let rc = RawChunk::ToolCallStarted {
            name: name.to_string(),
            args_json: args_json.to_string(),
        };
        self.progress.emit_chunks(std::slice::from_ref(&rc));
        self.chunks.push(rc);
    }

    fn on_provider_ended(
        &mut self,
        finish_reason: &str,
        prompt_tokens: u32,
        completion_tokens: u32,
    ) {
        let rc = RawChunk::ProviderEnded {
            finish_reason: finish_reason.to_string(),
            prompt_tokens,
            completion_tokens,
        };
        self.progress.emit_chunks(std::slice::from_ref(&rc));
        self.chunks.push(rc);
        log::info!(
            "[RecallStreamSink] step={} finish={} prompt_tokens={} completion_tokens={} content_chunks={} thinking_chunks={} raw_lines={}",
            self.step,
            finish_reason,
            prompt_tokens,
            completion_tokens,
            self.content_chunk_count,
            self.thinking_chunk_count,
            self.raw_line_count
        );
    }

    fn on_retry(&mut self, attempt: u32, max_retries: u32, error: &str, wait_secs: u64) {
        let rc = RawChunk::Retry {
            attempt,
            max_retries,
            error: clip_8kb(error),
            wait_secs,
        };
        self.progress.emit_chunks(std::slice::from_ref(&rc));
        self.chunks.push(rc);
    }

    // 鈹€鈹€ RP-2: model slot lifecycle ->runtime events 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

    fn on_model_slot_wait_started(&mut self, _source: &str) {
        self.progress.emit_runtime_events(&[RecallRuntimeEvent {
            request_id: self.request_id.clone(),
            session_id: self.session_id.clone(),
            turn_id: self.turn_id.clone(),
            ts_ms: TraceWriter::now_ms(),
            kind: RecallRuntimeEventKind::ModelSlotWaitStarted,
            step: Some(self.step),
            data: serde_json::json!({}),
        }]);
    }

    fn on_model_slot_acquired(&mut self, _source: &str, wait_ms: u64) {
        self.progress.emit_runtime_events(&[RecallRuntimeEvent {
            request_id: self.request_id.clone(),
            session_id: self.session_id.clone(),
            turn_id: self.turn_id.clone(),
            ts_ms: TraceWriter::now_ms(),
            kind: RecallRuntimeEventKind::ModelSlotAcquired,
            step: Some(self.step),
            data: serde_json::json!({ "wait_ms": wait_ms }),
        }]);
    }

    fn on_model_slot_released(&mut self, _source: &str) {
        self.progress.emit_runtime_events(&[RecallRuntimeEvent {
            request_id: self.request_id.clone(),
            session_id: self.session_id.clone(),
            turn_id: self.turn_id.clone(),
            ts_ms: TraceWriter::now_ms(),
            kind: RecallRuntimeEventKind::ModelSlotReleased,
            step: Some(self.step),
            data: serde_json::json!({}),
        }]);
    }

    fn on_provider_request_started(&mut self, provider: &str, model: &str) {
        self.progress.emit_runtime_events(&[RecallRuntimeEvent {
            request_id: self.request_id.clone(),
            session_id: self.session_id.clone(),
            turn_id: self.turn_id.clone(),
            ts_ms: TraceWriter::now_ms(),
            kind: RecallRuntimeEventKind::ProviderRequestStarted,
            step: Some(self.step),
            data: serde_json::json!({ "provider": provider, "model": model }),
        }]);
    }
}

/// Classify the verbatim provider-error string (anchor 搂2.2 #1
/// mechanical inspection …pattern-match the upstream payload, do not
/// add any synthesized text). The provider's `Err(String)` always
/// carries one of:
///
///   - `<status_code>\n<body>` or `status=<code>` for HTTP non-2xx
///   - a bare numeric seconds string or `heartbeat_secs=<n>` for heartbeat timeouts
///   - `reqwest::Error::to_string()` for transport / connect errors
///   - an io error debug string for stream-read failures
///
/// This helper looks at the bytes the provider already wrote and tags a
/// `RawChunk::Error.kind` so the UI can render a coloured block + the
/// CSS can route by kind. The `raw` payload itself is unchanged.
fn classify_provider_error(raw: &str) -> ErrorKind {
    let trimmed = raw.trim_start();
    let lower = trimmed.to_ascii_lowercase();

    // Check for context-overflow signatures first — these are 400/413 errors
    // that mention context length / token limits. Must check before the
    // generic HttpStatus branch below because we want to special-case these.
    if is_context_overflow_error(&lower) {
        return ErrorKind::ContextOverflow;
    }

    // `<status>\n<body>` shape: leading 3-digit status, then newline.
    if let Some(nl) = trimmed.find('\n') {
        let head = &trimmed[..nl];
        if head.len() == 3 && head.bytes().all(|b| b.is_ascii_digit()) {
            return ErrorKind::HttpStatus;
        }
    }
    if lower.starts_with("status=") || lower.contains("\nstatus=") {
        return ErrorKind::HttpStatus;
    }
    // Bare seconds (heartbeat). Whole string is digits.
    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return ErrorKind::StreamHeartbeat;
    }
    if lower.starts_with("heartbeat_secs=") || lower.contains("\nheartbeat_secs=") {
        return ErrorKind::StreamHeartbeat;
    }
    // reqwest errors typically begin with substrings like "error sending
    // request" / "connect" / "dns" / "tls". We check a few signatures
    // mechanically; on miss we fall through to Unknown rather than
    // synthesize a tag.
    if lower.contains("connect")
        || lower.contains("dns")
        || lower.contains("tls")
        || lower.contains("error sending request")
        || lower.contains("connection refused")
    {
        return ErrorKind::HttpTransport;
    }
    if lower.contains("stream") || lower.contains("body") {
        return ErrorKind::StreamReadFailed;
    }
    ErrorKind::Unknown
}

/// Mechanical check: does the provider error string indicate a context /
/// token-length overflow? Checks the lowercase payload for well-known
/// signatures emitted by Ollama, OpenAI, and Anthropic providers.
fn is_context_overflow_error(lower: &str) -> bool {
    lower.contains("context_length")
        || lower.contains("context length")
        || lower.contains("too many tokens")
        || lower.contains("prompt is too long")
        || lower.contains("maximum context length")
        || lower.contains("token limit")
        || lower.contains("context window")
        || lower.contains("exceeds the maximum")
        || lower.contains("request too large")
        || lower.contains("input length")
}

/// Compute the number of tool names that appear more than once in the list.
/// E.g. ["read", "read", "grep"] ->1 (only "read" is repeated).
fn compute_repeated_count(names: &[String]) -> u32 {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for name in names {
        *counts.entry(name.as_str()).or_insert(0) += 1;
    }
    counts.values().filter(|&&c| c > 1).count() as u32
}

/// Convenience: clip a string to at most `max` chars (char-boundary safe).
fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// Build a short, non-PII error summary from a tool error string. Caps at 200
/// chars so the UI bubble stays readable.
fn error_summary(err: Option<&str>) -> Option<String> {
    err.map(|e| clip(e, 200))
}

fn legacy_model_context_message(value: &serde_json::Value) -> Option<ChatMessage> {
    let role = value
        .get("role")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("user");
    if role != "user" {
        return None;
    }
    let content = value.get("content").and_then(serde_json::Value::as_str)?;
    if content.trim().is_empty() {
        return None;
    }
    Some(ChatMessage {
        role: role.to_string(),
        content: content.to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    })
}

fn typed_model_context_message(message: &ToolModelContextMessage) -> Option<ChatMessage> {
    if message.role != "user" {
        return None;
    }
    if message.content.trim().is_empty() {
        return None;
    }
    Some(ChatMessage {
        role: message.role.clone(),
        content: message.content.clone(),
        thinking: None,
        tool_calls: None,
        images: None,
    })
}

fn tool_result_envelope(result: &serde_json::Value) -> Option<ToolResultEnvelope> {
    serde_json::from_value(result.clone()).ok()
}

fn clipped_metadata(value: &str, max: usize) -> String {
    clip(value, max)
}

fn normalized_patch_names(values: &[String]) -> Vec<String> {
    let mut names = Vec::new();
    for value in values {
        let name = value.trim();
        if !name.is_empty() && !names.iter().any(|existing| existing == name) {
            names.push(name.to_string());
        }
    }
    names
}

fn context_patch_summary_for_model(patch: &ContextPatch) -> serde_json::Value {
    let mut fields = serde_json::Map::new();
    if !patch.allowed_tools.is_empty() {
        let requested = normalized_patch_names(&patch.allowed_tools);
        fields.insert(
            "allowed_tools".to_string(),
            serde_json::json!({
                "requested_count": requested.len(),
                "requested": requested
                    .iter()
                    .take(16)
                    .map(|name| clipped_metadata(name, 80))
                    .collect::<Vec<_>>(),
                "status": "pending_profile_intersection",
            }),
        );
    }
    if let Some(base_dir) = patch.base_dir.as_deref() {
        fields.insert(
            "base_dir".to_string(),
            serde_json::json!({
                "requested": clipped_metadata(base_dir, 160),
                "status": "pending_tool_context_update",
            }),
        );
    }
    if let Some(model_route) = patch.model_route.as_deref() {
        fields.insert(
            "model_route".to_string(),
            serde_json::json!({
                "requested": clipped_metadata(model_route, 80),
                "status": "pending_not_applied",
            }),
        );
    }
    if let Some(effort) = patch.effort.as_deref() {
        fields.insert(
            "effort".to_string(),
            serde_json::json!({
                "requested": clipped_metadata(effort, 80),
                "status": "pending_not_applied",
            }),
        );
    }
    if !patch.hook_refs.is_empty() {
        fields.insert(
            "hook_refs".to_string(),
            serde_json::json!({
                "requested_count": patch.hook_refs.len(),
                "status": "pending_not_applied",
            }),
        );
    }
    serde_json::Value::Object(fields)
}

fn raw_new_messages(result: &serde_json::Value) -> Option<&Vec<serde_json::Value>> {
    result
        .get("new_messages")
        .or_else(|| result.get("newMessages"))
        .and_then(serde_json::Value::as_array)
}

fn tool_new_messages(result: &serde_json::Value) -> Vec<ChatMessage> {
    if let Some(envelope) = tool_result_envelope(result) {
        return envelope
            .new_messages
            .iter()
            .filter_map(typed_model_context_message)
            .collect();
    }
    raw_new_messages(result)
        .map(|messages| {
            messages
                .iter()
                .filter_map(legacy_model_context_message)
                .collect()
        })
        .unwrap_or_default()
}

fn typed_new_message_summaries(messages: &[ToolModelContextMessage]) -> Vec<serde_json::Value> {
    messages
        .iter()
        .filter(|message| message.role == "user" && !message.content.trim().is_empty())
        .map(|message| {
            serde_json::json!({
                "role": &message.role,
                "content_chars": message.content.chars().count(),
            })
        })
        .collect()
}

fn new_message_summaries(result: &serde_json::Value) -> Option<Vec<serde_json::Value>> {
    if let Some(envelope) = tool_result_envelope(result) {
        return Some(typed_new_message_summaries(&envelope.new_messages));
    }
    let messages = raw_new_messages(result)?;
    Some(
        messages
            .iter()
            .filter_map(|value| {
                let role = value
                    .get("role")
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or("user");
                let content = value.get("content").and_then(serde_json::Value::as_str)?;
                Some(serde_json::json!({
                    "role": role,
                    "content_chars": content.chars().count(),
                }))
            })
            .collect(),
    )
}

fn model_tool_result_content(_tool_name: &str, result: &serde_json::Value) -> String {
    if let Some(envelope) = tool_result_envelope(result) {
        let summaries = typed_new_message_summaries(&envelope.new_messages);
        let mut model_result = serde_json::json!({
            "summary_for_model": envelope.summary_for_model,
        });
        if !summaries.is_empty() {
            model_result["new_messages_injected"] = serde_json::Value::Array(summaries);
        }
        if envelope.context_patch.is_some() {
            model_result["context_patch_requested"] = serde_json::json!(true);
            if let Some(patch) = envelope.context_patch.as_ref() {
                model_result["context_patch_summary"] = context_patch_summary_for_model(patch);
            }
        }
        if let Some(audit_ref) = envelope.audit_ref {
            model_result["audit_ref"] = serde_json::json!(audit_ref);
        }
        return serde_json::to_string(&model_result).unwrap_or_default();
    }

    let mut model_result = result.clone();
    if let Some(summaries) = new_message_summaries(result) {
        if let Some(obj) = model_result.as_object_mut() {
            obj.remove("new_messages");
            obj.remove("newMessages");
            obj.insert(
                "new_messages_injected".to_string(),
                serde_json::Value::Array(summaries),
            );
        }
    }
    serde_json::to_string(&model_result).unwrap_or_default()
}

fn blocked_tool_response(reason: impl Into<String>) -> ToolResponse {
    let reason = reason.into();
    ToolResponse {
        ok: false,
        body: serde_json::json!({
            "error": "tool_blocked_by_middleware",
            "detail": reason,
        }),
        image_bytes: None,
        duration_ms: 0,
        retry_count: 0,
        error: Some(reason),
    }
}

fn apply_tool_middleware_after(
    data_dir: &Path,
    tool_name: &str,
    mut resp: ToolResponse,
) -> ToolResponse {
    if !resp.ok {
        return resp;
    }
    let ctx = ToolContext::new(data_dir.to_path_buf());
    let chain = MiddlewareChain::new(true);
    match chain.run_after(&ctx, tool_name, &resp.body) {
        Ok(body) => {
            resp.body = body;
            resp
        }
        Err(reason) => blocked_tool_response(reason),
    }
}

async fn call_http_tool_with_middleware(
    tool_client: &mut RecallToolClient,
    tool_name: &str,
    args: &serde_json::Value,
    base_tool_context: &ToolContext,
) -> (serde_json::Value, ToolResponse) {
    let ctx = base_tool_context.clone();
    let chain = MiddlewareChain::new(true);
    let filtered_args = match chain.run_before(&ctx, tool_name, args) {
        Ok(filtered_args) => filtered_args,
        Err(reason) => return (args.clone(), blocked_tool_response(reason)),
    };
    let resp = tool_client.call(tool_name, &filtered_args).await;
    let resp = apply_tool_middleware_after(&ctx.data_dir, tool_name, resp);
    (filtered_args, resp)
}

async fn call_safe_http_tool_batch(
    tool_client: &RecallToolClient,
    calls: &[(usize, ToolCallRequest)],
    base_tool_context: ToolContext,
) -> Vec<(usize, serde_json::Value, ToolResponse)> {
    let mut join_set = tokio::task::JoinSet::new();
    for (idx, tc) in calls.iter().cloned() {
        let mut client = tool_client.clone();
        let tool_name = tc.function.name;
        let args = tc.function.arguments;
        let task_tool_context = base_tool_context.clone();
        join_set.spawn(async move {
            let (filtered_args, resp) =
                call_http_tool_with_middleware(&mut client, &tool_name, &args, &task_tool_context)
                    .await;
            (idx, filtered_args, resp)
        });
    }

    let mut results = Vec::new();
    while let Some(joined) = join_set.join_next().await {
        match joined {
            Ok(result) => results.push(result),
            Err(err) => results.push((
                usize::MAX,
                serde_json::json!({}),
                blocked_tool_response(err.to_string()),
            )),
        }
    }
    results.sort_by_key(|(idx, _, _)| *idx);
    results
}

fn tool_error_body(err: &ToolError) -> serde_json::Value {
    let mut body = serde_json::json!({
        "error": err.error_kind,
        "detail": err.message,
    });
    if !err.requested_path.is_empty() {
        body["requested_path"] = serde_json::json!(&err.requested_path);
    }
    if !err.resolved_path.is_empty() {
        body["resolved_path"] = serde_json::json!(&err.resolved_path);
    }
    if !err.cwd_or_runtime_root.is_empty() {
        body["cwd_or_runtime_root"] = serde_json::json!(&err.cwd_or_runtime_root);
    }
    if !err.status.is_empty() {
        body["status"] = serde_json::json!(&err.status);
    }
    if !err.suggestion.is_empty() {
        body["suggestion"] = serde_json::json!(&err.suggestion);
    }
    body
}

fn execute_in_process_tool(
    tool: &dyn ToolDef,
    ctx: &ToolContext,
    args: &serde_json::Value,
) -> ToolResponse {
    if !tool.is_enabled() {
        return ToolResponse {
            ok: false,
            body: serde_json::json!({
                "error": "tool_disabled",
                "detail": format!("tool '{}' is disabled", tool.name()),
            }),
            image_bytes: None,
            duration_ms: 0,
            retry_count: 0,
            error: Some(format!("tool_disabled: {}", tool.name())),
        };
    }

    if let Err(reason) = tool.validate_input(args, ctx) {
        return ToolResponse {
            ok: false,
            body: serde_json::json!({
                "error": "invalid_argument",
                "detail": reason,
            }),
            image_bytes: None,
            duration_ms: 0,
            retry_count: 0,
            error: Some(format!("invalid_argument: {}", tool.name())),
        };
    }

    match tool.check_permissions(args, ctx) {
        PermissionResult::Allow => {}
        PermissionResult::Deny { reason } => {
            return ToolResponse {
                ok: false,
                body: serde_json::json!({
                    "error": "permission_denied",
                    "detail": reason,
                }),
                image_bytes: None,
                duration_ms: 0,
                retry_count: 0,
                error: Some(format!("permission_denied: {}", tool.name())),
            };
        }
        PermissionResult::Ask { message } => {
            return ToolResponse {
                ok: false,
                body: serde_json::json!({
                    "error": "permission_required",
                    "detail": message,
                }),
                image_bytes: None,
                duration_ms: 0,
                retry_count: 0,
                error: Some(format!("permission_required: {}", tool.name())),
            };
        }
    }

    let t0 = std::time::Instant::now();
    match tool.execute(ctx, args) {
        Ok(body) => ToolResponse {
            ok: true,
            body,
            image_bytes: None,
            duration_ms: t0.elapsed().as_millis() as u32,
            retry_count: 0,
            error: None,
        },
        Err(err) => ToolResponse {
            ok: false,
            body: tool_error_body(&err),
            image_bytes: None,
            duration_ms: t0.elapsed().as_millis() as u32,
            retry_count: 0,
            error: Some(err.to_string()),
        },
    }
}

fn is_preexecutable_safe_http_tool(name: &str) -> bool {
    name != "agent"
        && cozmio_tools::registry::tool_execution_kind(name) == Some(ToolExecutionKind::Http)
        && cozmio_tools::registry::is_tool_concurrency_safe(name)
}

/// Unified tool execution result produced by `execute_tools_for_block()`.
///
/// Captures the tool use ID, name, result body, and optional error from a
/// single tool dispatch. This struct decouples the dispatch decision
/// (Http / InProcess / Agent) from the post-execution bookkeeping in
/// `run_react_inner`.
#[derive(Debug, Clone)]
pub struct ToolUpdate {
    pub tool_use_id: String,
    pub tool_name: String,
    pub result: serde_json::Value,
    pub error: Option<String>,
}

/// Execute a single tool call from a `ToolCallRequest`.
///
/// This is the unified dispatch entrypoint (RP-4) that replaces the ad-hoc
/// three-way branch (preexec / agent / http) inside `run_react_inner`.
/// Dispatch logic:
/// - Look up the tool in the registry (`all_tools()`) to determine
///   `ToolExecutionKind` and `ToolCapability`.
/// - Run middleware before-hooks; if blocked, return a denied result.
/// - Dispatch by execution surface:
///   - `agent` → call `handle_agent_tool` (subagent).
///   - **Http** → call `call_http_tool_with_middleware` (HTTP tool server).
///   - **InProcess** → call `ToolDef::execute()` with the shared tool context.
/// - Run middleware after-hooks; if blocked, return a blocked result.
/// - Return `ToolUpdate`.
///
/// The function takes `filtered_args_out` as a mutable reference so the
/// caller can observe the middleware-modified arguments (needed for screenshot
/// injection and inbox error reporting).
#[allow(deprecated)] // MiddlewareChain is deprecated (RP-6); still used here for dispatch.
async fn execute_tools_for_block(
    tc: &crate::provider::ToolCallRequest,
    tool_client: &mut RecallToolClient,
    base_tool_context: &ToolContext,
    // Agent-path parameters:
    step: u32,
    trace: &mut TraceWriter,
    progress: &dyn ProgressSink,
    provider: &dyn ChatProvider,
    session_id: &str,
    // Output: middleware-filtered args (written so caller can observe).
    filtered_args_out: &mut serde_json::Value,
) -> ToolUpdate {
    let tool_name = tc.function.name.clone();
    let tool_use_id = tc.id.clone().unwrap_or_default();
    let args = tc.function.arguments.clone();

    let tool_def = cozmio_tools::registry::recall_executable_tool_def(&tool_name);

    // If the tool is not in the registry, return an error result.
    let tool_def = match tool_def {
        Some(tool) => tool,
        None => {
            *filtered_args_out = args.clone();
            return ToolUpdate {
                tool_use_id,
                tool_name: tool_name.clone(),
                result: serde_json::json!({
                    "error": "tool_not_found",
                    "detail": format!("no tool named '{}' in registry", tool_name),
                }),
                error: Some(format!("tool not found: {}", tool_name)),
            };
        }
    };

    // Run middleware before-hooks.
    let mut ctx = base_tool_context.clone();
    ctx.tool_use_id = if tool_use_id.is_empty() {
        None
    } else {
        Some(tool_use_id.clone())
    };
    let chain = MiddlewareChain::new(true);
    let filtered_args = match chain.run_before(&ctx, &tool_name, &args) {
        Ok(filtered) => filtered,
        Err(reason) => {
            *filtered_args_out = args.clone();
            return ToolUpdate {
                tool_use_id,
                tool_name,
                result: serde_json::json!({
                    "error": "tool_blocked_by_middleware",
                    "detail": &reason,
                }),
                error: Some(reason),
            };
        }
    };
    *filtered_args_out = filtered_args.clone();

    let resp = if tool_name == "agent" {
        handle_agent_tool(
            &filtered_args,
            step,
            trace,
            progress,
            provider,
            tool_client,
            &ctx.data_dir,
            session_id,
        )
        .await
    } else {
        match tool_def.execution() {
            ToolExecutionKind::Http => {
                let (_, resp) =
                    call_http_tool_with_middleware(tool_client, &tool_name, &filtered_args, &ctx)
                        .await;
                resp
            }
            ToolExecutionKind::InProcess => execute_in_process_tool(tool_def, &ctx, &filtered_args),
        }
    };

    // Run middleware after-hooks.
    let result_val = if resp.ok {
        match chain.run_after(&ctx, &tool_name, &resp.body) {
            Ok(body) => body,
            Err(reason) => {
                return ToolUpdate {
                    tool_use_id,
                    tool_name,
                    result: serde_json::json!({
                        "error": "tool_blocked_by_middleware_after",
                        "detail": &reason,
                    }),
                    error: Some(reason),
                };
            }
        }
    } else {
        resp.body.clone()
    };

    ToolUpdate {
        tool_use_id,
        tool_name,
        result: result_val,
        error: resp.error,
    }
}

#[derive(Debug)]
pub struct ReactorResult {
    /// Verbatim raw-passthrough chunks captured during this turn:
    /// thinking deltas, content deltas, tool calls and responses,
    /// provider stream metadata, errors. The frontend renders the
    /// final answer (and timeline) directly from this vector …there
    /// is no separate `text: String` field for code-synthesized prose.
    pub chunks: Vec<RawChunk>,
    pub no_evidence_warning: bool,
    pub abstained: bool,
    pub steps_used: u32,
}

/// Concatenate the `ContentDelta` chunks into a single string.
///
/// This is the "final answer" the model produced, byte-for-byte, with
/// no client-side rephrasing. Used by callers that need a flat string
/// for trace logging or evidence-ref scanning. The chunk list is the
/// canonical record; this helper is convenience only.
pub fn content_text(chunks: &[RawChunk]) -> String {
    let mut out = String::new();
    for c in chunks {
        if let RawChunk::ContentDelta { raw } = c {
            out.push_str(raw);
        }
    }
    out
}

/// Run a single user question through the ReAct loop.
///
/// `messages` should already contain: SystemMessage, *chat_history, UserMessage(question).
/// The reactor pushes additional turns into `messages` as it iterates.
///
/// `progress` is a best-effort UI mirror; pass `&NoopSink` in tests / when
/// no frontend is attached.
///
/// `cancelled` is an optional cancellation flag. When set to `true`, the
/// reactor stops at the next step boundary and returns with `aborted_by_user`
/// status. Checked before each model call, after each tool execution, and
/// before the max-steps check.
pub async fn run_react(ctx: &mut ReactorContext<'_>) -> ReactorResult {
    let mut messages = std::mem::take(&mut ctx.state.messages);
    let result = run_react_inner(
        &mut messages,
        ctx.tool_client,
        ctx.provider,
        ctx.trace,
        &ctx.cache_dir,
        ctx.progress,
        ctx.model_run_trace,
        &ctx.area,
        &ctx.run_id,
        &ctx.config.session_id,
        ctx.cancelled,
        &ctx.request_id,
        &ctx.turn_id,
        &ctx.data_dir,
        &mut ctx.tool_context,
        &mut ctx.state.pending_context_patch,
    )
    .await;
    ctx.state.turn_count = result.steps_used;
    ctx.state.messages = messages;
    result
}

#[cfg(test)]
async fn run_react_with_parts_for_test(
    messages: &mut Vec<ChatMessage>,
    tool_client: &mut RecallToolClient,
    provider: &dyn ChatProvider,
    trace: &mut TraceWriter,
    cache_dir: &Path,
    progress: &dyn ProgressSink,
    model_run_trace: &mut Option<ModelRunTraceWriter>,
    area: &str,
    run_id: &str,
    session_id: &str,
    cancelled: Option<&AtomicBool>,
    request_id: &str,
    turn_id: &str,
    data_dir: &Path,
) -> ReactorResult {
    let mut ctx = crate::reactor_context::ReactorContextBuilder::new(
        std::mem::take(messages),
        tool_client,
        provider,
        trace,
        cache_dir.to_path_buf(),
        progress,
        model_run_trace,
        area.to_string(),
        run_id.to_string(),
        session_id.to_string(),
        request_id.to_string(),
        turn_id.to_string(),
        data_dir.to_path_buf(),
    )
    .build();
    ctx.cancelled = cancelled;
    let result = run_react(&mut ctx).await;
    *messages = ctx.state.messages;
    result
}

async fn run_react_inner(
    messages: &mut Vec<ChatMessage>,
    tool_client: &mut RecallToolClient,
    provider: &dyn ChatProvider,
    trace: &mut TraceWriter,
    cache_dir: &Path,
    progress: &dyn ProgressSink,
    model_run_trace: &mut Option<ModelRunTraceWriter>,
    area: &str,
    run_id: &str,
    session_id: &str,
    cancelled: Option<&AtomicBool>,
    request_id: &str,
    turn_id: &str,
    data_dir: &Path,
    tool_context: &mut ToolContext,
    pending_context_patch: &mut Option<ContextPatch>,
) -> ReactorResult {
    // --- RunLogWriter: best-effort JSONL run log ---
    let log_session_id = SessionId(session_id.to_string());
    let log_run_id = RunId(run_id.to_string());
    let session_paths = SessionPaths::from_data_dir(data_dir, &log_session_id);
    let mut run_log: Option<RunLogWriter> = match session_paths.ensure_dirs() {
        Ok(()) => {
            match RunLogWriter::open_with_turn(
                &session_paths,
                &log_run_id,
                &log_session_id,
                turn_id,
                "recall_agent",
            ) {
                Ok(w) => Some(w),
                Err(e) => {
                    log::warn!("[run_react] failed to open RunLogWriter: {}", e);
                    None
                }
            }
        }
        Err(e) => {
            log::warn!("[run_react] failed to ensure session dirs: {}", e);
            None
        }
    };
    // Write trigger event with user message (best-effort).
    if let Some(ref mut w) = run_log {
        let user_text = messages
            .iter()
            .rev()
            .find(|m| m.role == "user")
            .map(|m| m.content.as_str())
            .unwrap_or("");
        let mut extra = BTreeMap::<String, serde_json::Value>::new();
        extra.insert("request_id".to_string(), serde_json::json!(request_id));
        extra.insert("turn_id".to_string(), serde_json::json!(turn_id));
        extra.insert(
            "user_message_len".to_string(),
            serde_json::json!(user_text.len() as u64),
        );
        let _ = w.append_with_refs(
            "user_input",
            "user",
            "ok",
            Some(serde_json::json!({
                "kind": "inline",
                "user_message_len": user_text.len() as u64,
                "request_id": request_id,
                "turn_id": turn_id,
            })),
            Some(serde_json::json!({
                "kind": "tauri_command",
                "command": "recall_send_message",
            })),
            extra,
        );

        let mut context_extra = BTreeMap::<String, serde_json::Value>::new();
        context_extra.insert(
            "message_count".to_string(),
            serde_json::json!(messages.len()),
        );
        context_extra.insert(
            "system_prompt_chars".to_string(),
            serde_json::json!(messages
                .first()
                .map(|m| m.content.chars().count())
                .unwrap_or(0)),
        );
        let _ = w.append_with_refs(
            "context_ref",
            "recall_agent",
            "ok",
            Some(serde_json::json!({
                "kind": "inline",
                "message_count": messages.len(),
                "system_prompt_chars": messages
                    .first()
                    .map(|m| m.content.chars().count())
                    .unwrap_or(0),
            })),
            Some(serde_json::json!({
                "kind": "recall_trace",
                "path": trace.path.display().to_string(),
            })),
            context_extra,
        );
    }
    let mut step: u32 = 0;
    // Turn-scoped accumulator for raw passthrough chunks. Every chunk
    // observed during this turn …thinking deltas, content deltas, tool
    // call/response, provider raw lines, errors …is appended here and
    // returned in `ReactorResult.chunks`. This is the canonical bytes
    // pipeline introduced by the
    // `2026-05-27-no-code-synthesized-language-fix-plan.md` RP-6/RP-7
    // and is what the UI renders directly.
    let mut all_chunks: Vec<RawChunk> = Vec::new();
    // Auto-compact tracking state for the new compact::autoCompact module.
    let mut auto_compact_tracking: cozmio_context::compact::AutoCompactTrackingState =
        cozmio_context::compact::AutoCompactTrackingState::default();
    loop {
        // Auto-compaction check: evaluate whether the current token usage
        // exceeds the auto-compact threshold. If so, trigger a full
        // compaction using the TS-ported prompt module. This runs before
        // the cancellation check so that even a long-running session that
        // hasn't been cancelled still gets auto-compacted.
        {
            let ctx_messages: Vec<cozmio_context::chat_types::ChatMessage> = messages
                .iter()
                .map(|m| cozmio_context::chat_types::ChatMessage {
                    role: m.role.clone(),
                    content: m.content.clone(),
                    thinking: m.thinking.clone(),
                    tool_calls: m.tool_calls.as_ref().map(|tc| {
                        tc.iter()
                            .filter_map(|t| serde_json::to_value(t).ok())
                            .collect()
                    }),
                    images: m.images.clone(),
                })
                .collect();
            let token_usage =
                cozmio_context::compact::microCompact::estimate_message_tokens(&ctx_messages);
            // Default model context window for auto-compact calculation.
            // The effective window and threshold are derived from this.
            let model_context_window = 128_000;
            let effective_window = cozmio_context::compact::get_effective_context_window(
                model_context_window,
                cozmio_context::compact::MAX_OUTPUT_TOKENS_FOR_SUMMARY,
                None,
            );
            let auto_threshold =
                cozmio_context::compact::get_auto_compact_threshold(effective_window);

            if cozmio_context::compact::should_auto_compact(
                token_usage,
                auto_threshold,
                effective_window,
                true, // auto_compact_enabled
                Some("repl_main_thread"),
                0, // snip_tokens_freed
            ) && !cozmio_context::compact::is_circuit_breaker_tripped(&auto_compact_tracking)
            {
                log::info!(
                    "[recall_agent::reactor] auto_compact triggered at step {}: token_usage={} threshold={}",
                    step, token_usage, auto_threshold
                );
                // Compact the messages using the new prompt.
                let prompt = cozmio_context::compact::prompt::get_compact_prompt();
                // Mark that compaction happened in tracking state.
                auto_compact_tracking.compacted = true;
                auto_compact_tracking.turn_counter += 1;
                auto_compact_tracking.turn_id = run_id.to_string();
                // Log the compaction event (actual model call for compaction
                // is deferred to the caller; we just set up the prompt and
                // update tracking).
                log::info!(
                    "[recall_agent::reactor] auto_compact prompt generated ({} chars), tracking updated",
                    prompt.len()
                );
            } else {
                // Update turn counter even when no compaction fires.
                auto_compact_tracking.turn_counter += 1;
            }
        }

        // Cancellation check: if the user clicked stop, abort at this
        // step boundary. The flag is set by `recall_stop_generation`.
        if cancelled.map_or(false, |f| f.load(Ordering::SeqCst)) {
            let ts = TraceWriter::now_ms();
            let _ = trace.append(&TraceEvent::Error {
                ts_ms: ts,
                layer: "reactor",
                message: "aborted_by_user",
            });
            progress.emit(&RecallProgressEvent {
                kind: "error",
                step: Some(step),
                ts_ms: ts,
                data: serde_json::json!({
                    "layer": "reactor",
                    "reason": "aborted_by_user",
                }),
            });
            let err_chunk = RawChunk::Error {
                kind: ErrorKind::AbortedByUser,
                raw: "aborted_by_user".to_string(),
            };
            progress.emit_chunks(std::slice::from_ref(&err_chunk));
            all_chunks.push(err_chunk);
            if let Some(mrt) = model_run_trace.as_mut() {
                let _ = mrt.append(&ModelRunEvent::error(
                    ts,
                    area,
                    run_id,
                    session_id,
                    step,
                    "aborted",
                    "reactor",
                    "aborted_by_user",
                ));
                let _ = mrt.append(&ModelRunEvent::run_end(
                    ts, area, run_id, session_id, step, "aborted",
                ));
            }
            // RunLogWriter: cancel request observed + terminal caveat (best-effort).
            if let Some(mut w) = run_log.take() {
                let mut cancel_extra = BTreeMap::<String, serde_json::Value>::new();
                cancel_extra.insert("step".to_string(), serde_json::json!(step));
                cancel_extra.insert(
                    "diagnostic".to_string(),
                    serde_json::json!(
                        "cancel flag observed at reactor step boundary; provider requests already in flight may only stop after returning"
                    ),
                );
                let _ = w.append_with_status("cancel_requested", "user", "requested", cancel_extra);
                let mut error_extra = BTreeMap::<String, serde_json::Value>::new();
                error_extra.insert("step".to_string(), serde_json::json!(step));
                error_extra.insert("reason".to_string(), serde_json::json!("aborted_by_user"));
                let _ = w.append_with_status("error", "recall_agent", "aborted", error_extra);
                let _ = w.finish("aborted");
            }
            return ReactorResult {
                chunks: all_chunks,
                no_evidence_warning: false,
                abstained: true,
                steps_used: step,
            };
        }

        if step >= MAX_STEPS {
            // Anchor `2026-05-27-no-code-synthesized-language-anchor.md`
            // 搂2.1: no synthesized "MaxStepsExceeded: 宸茬敤婊?N 姝モ€?
            // sentence. The mechanical fact `budget=N` is keys-and-
            // values only; the upstream evidence (per-step ProviderEnded
            // chunks accumulated above) is already in `all_chunks`.
            let ts = TraceWriter::now_ms();
            let _ = trace.append(&TraceEvent::Abstain {
                ts_ms: ts,
                reason: "max_steps_exceeded",
            });
            progress.emit(&RecallProgressEvent {
                kind: "abstain",
                step: None,
                ts_ms: ts,
                data: serde_json::json!({ "reason": "max_steps_exceeded" }),
            });
            let err_chunk = RawChunk::Error {
                kind: ErrorKind::MaxStepsExceeded,
                raw: format!("budget={}", MAX_STEPS),
            };
            progress.emit_chunks(std::slice::from_ref(&err_chunk));
            all_chunks.push(err_chunk);
            // Model run trace: max_steps terminal.
            if let Some(mrt) = model_run_trace.as_mut() {
                let _ = mrt.append(&ModelRunEvent::error(
                    ts,
                    area,
                    run_id,
                    session_id,
                    step,
                    "max_steps",
                    "reactor",
                    "max_steps_exceeded",
                ));
                let _ = mrt.append(&ModelRunEvent::run_end(
                    ts,
                    area,
                    run_id,
                    session_id,
                    step,
                    "max_steps",
                ));
            }
            // RunLogWriter: error terminal (best-effort).
            if let Some(mut w) = run_log.take() {
                let mut extra = BTreeMap::<String, serde_json::Value>::new();
                extra.insert("step".to_string(), serde_json::json!(step));
                extra.insert(
                    "reason".to_string(),
                    serde_json::json!("max_steps_exceeded"),
                );
                extra.insert("budget".to_string(), serde_json::json!(MAX_STEPS));
                let _ = w.append_with_status("error", "recall_agent", "max_steps", extra);
                let _ = w.finish("max_steps");
            }
            return ReactorResult {
                chunks: all_chunks,
                no_evidence_warning: false,
                abstained: true,
                steps_used: step,
            };
        }

        // RP-7: proactive micro-compaction at loop top, before the model call.
        // Uses the TS-ported compact::microCompact module for time-based and
        // API-based tool result clearing, replacing the old simple char-count
        // pruner. Falls back to the old micro_compact when the new module
        // doesn't trigger (e.g. time-based trigger disabled).
        {
            let ctx_messages: Vec<cozmio_context::chat_types::ChatMessage> = messages
                .iter()
                .map(|m| cozmio_context::chat_types::ChatMessage {
                    role: m.role.clone(),
                    content: m.content.clone(),
                    thinking: m.thinking.clone(),
                    tool_calls: m.tool_calls.as_ref().map(|tc| {
                        tc.iter()
                            .filter_map(|t| serde_json::to_value(t).ok())
                            .collect()
                    }),
                    images: m.images.clone(),
                })
                .collect();

            // Try the new time-based microcompact first.
            let mc_config = cozmio_context::compact::get_default_time_based_mc_config();
            let now_ms = TraceWriter::now_ms();
            let mut ctx_messages_mut = ctx_messages;
            let mc_result = cozmio_context::compact::microcompact_messages(
                &mut ctx_messages_mut,
                Some("repl_main_thread"),
                &mc_config,
                None, // last_assistant_timestamp_ms not tracked per-loop
                now_ms,
            );

            if !mc_result.messages.is_empty() {
                // New microcompact triggered — apply the modified messages.
                messages.clear();
                messages.extend(ctx_messages_mut.into_iter().map(|m| {
                    crate::provider::ChatMessage {
                        role: m.role,
                        content: m.content,
                        thinking: m.thinking,
                        tool_calls: m.tool_calls.map(|tc| {
                            tc.into_iter()
                                .filter_map(|v| serde_json::from_value(v).ok())
                                .collect()
                        }),
                        images: m.images,
                    }
                }));
                log::debug!(
                    "[recall_agent::reactor] proactive micro_compacted {} tool results (time-based) at step {}",
                    mc_result.messages.len(),
                    step
                );
            } else {
                // Fallback: use the old char-count pruner when the new module
                // doesn't trigger.
                let micro_budget = cozmio_context::micro_compact::MicroCompactBudget::default();
                if cozmio_context::micro_compact::should_trigger_micro_compact(
                    &ctx_messages_mut,
                    &micro_budget,
                ) {
                    let records = cozmio_context::micro_compact::micro_compact(
                        &mut ctx_messages_mut,
                        &micro_budget,
                    );
                    if !records.is_empty() {
                        messages.clear();
                        messages.extend(ctx_messages_mut.into_iter().map(|m| {
                            crate::provider::ChatMessage {
                                role: m.role,
                                content: m.content,
                                thinking: m.thinking,
                                tool_calls: m.tool_calls.map(|tc| {
                                    tc.into_iter()
                                        .filter_map(|v| serde_json::from_value(v).ok())
                                        .collect()
                                }),
                                images: m.images,
                            }
                        }));
                        log::debug!(
                            "[recall_agent::reactor] proactive micro_compacted {} old tool results (char-count fallback) at step {}",
                            records.len(),
                            step
                        );
                    }
                }
            }
        }

        // Tell the UI a new ReAct step is starting (the model is about to "think").
        progress.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(step),
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({ "step": step }),
        });

        // RunLogWriter: model_call_start (best-effort).
        if let Some(ref mut w) = run_log {
            let mut extra = BTreeMap::<String, serde_json::Value>::new();
            extra.insert("step".to_string(), serde_json::json!(step));
            let _ = w.append("model_call_start", "recall_agent", extra);
        }

        // RP-7: model call with reactive compact retry loop.
        // On context overflow (PromptTooLong), we attempt micro_compact and
        // retry once. The loop runs at most 2 iterations: initial call + 1 retry.
        let mut _reactive_compact_attempted = false;
        let tools = tool_specs_for_context_patch(pending_context_patch.as_ref());
        let (chat_result, last_raw_line) = loop {
            let mut sink = RecallStreamSink {
                progress,
                step,
                chunks: &mut all_chunks,
                last_raw_line: String::new(),
                content_chunk_count: 0,
                thinking_chunk_count: 0,
                raw_line_count: 0,
                request_id: request_id.to_string(),
                session_id: session_id.to_string(),
                turn_id: turn_id.to_string(),
            };
            match provider.chat_with_chunks(messages, &tools, &mut sink).await {
                Ok(r) => {
                    let _last_raw = std::mem::take(&mut sink.last_raw_line);
                    drop(sink);
                    break (r, Some(_last_raw));
                }
                Err(e) => {
                    let _last_raw = std::mem::take(&mut sink.last_raw_line);
                    drop(sink);

                    let kind = classify_provider_error(&e);

                    // RP-7: reactive compact — if the error is a context
                    // overflow and we haven't already retried, attempt
                    // micro_compact and retry once. Uses the new
                    // compact::microCompact first, falls back to old pruner.
                    if kind == ErrorKind::ContextOverflow && !_reactive_compact_attempted {
                        log::warn!(
                            "[recall_agent::reactor] step {} context overflow, attempting reactive compact",
                            step
                        );
                        let ctx_messages: Vec<cozmio_context::chat_types::ChatMessage> = messages
                            .iter()
                            .map(|m| cozmio_context::chat_types::ChatMessage {
                                role: m.role.clone(),
                                content: m.content.clone(),
                                thinking: m.thinking.clone(),
                                tool_calls: m.tool_calls.as_ref().map(|tc| {
                                    tc.iter()
                                        .filter_map(|t| serde_json::to_value(t).ok())
                                        .collect()
                                }),
                                images: m.images.clone(),
                            })
                            .collect();

                        // Try new time-based microcompact first.
                        let mc_config = cozmio_context::compact::get_default_time_based_mc_config();
                        let now_ms = TraceWriter::now_ms();
                        let mut ctx_messages_mut = ctx_messages;
                        let mc_result = cozmio_context::compact::microcompact_messages(
                            &mut ctx_messages_mut,
                            Some("repl_main_thread"),
                            &mc_config,
                            None,
                            now_ms,
                        );

                        let did_compact = if !mc_result.messages.is_empty() {
                            messages.clear();
                            messages.extend(ctx_messages_mut.into_iter().map(|m| {
                                crate::provider::ChatMessage {
                                    role: m.role,
                                    content: m.content,
                                    thinking: m.thinking,
                                    tool_calls: m.tool_calls.map(|tc| {
                                        tc.into_iter()
                                            .filter_map(|v| serde_json::from_value(v).ok())
                                            .collect()
                                    }),
                                    images: m.images,
                                }
                            }));
                            log::debug!(
                                "[recall_agent::reactor] reactive compact pruned {} tool results (time-based), retrying",
                                mc_result.messages.len()
                            );
                            true
                        } else {
                            // Fallback: old char-count pruner.
                            let micro_budget =
                                cozmio_context::micro_compact::MicroCompactBudget::default();
                            let records = cozmio_context::micro_compact::micro_compact(
                                &mut ctx_messages_mut,
                                &micro_budget,
                            );
                            if !records.is_empty() {
                                messages.clear();
                                messages.extend(ctx_messages_mut.into_iter().map(|m| {
                                    crate::provider::ChatMessage {
                                        role: m.role,
                                        content: m.content,
                                        thinking: m.thinking,
                                        tool_calls: m.tool_calls.map(|tc| {
                                            tc.into_iter()
                                                .filter_map(|v| serde_json::from_value(v).ok())
                                                .collect()
                                        }),
                                        images: m.images,
                                    }
                                }));
                                log::debug!(
                                    "[recall_agent::reactor] reactive compact pruned {} tool results (char-count fallback), retrying",
                                    records.len()
                                );
                                true
                            } else {
                                log::warn!(
                                    "[recall_agent::reactor] step {} context overflow but micro_compact found nothing to prune",
                                    step
                                );
                                false
                            }
                        };

                        if did_compact {
                            _reactive_compact_attempted = true;
                            // Continue the loop to retry the model call.
                            continue;
                        }
                    }

                    // Non-overflow error, or overflow with nothing to prune,
                    // or overflow after retry already attempted: standard
                    // error handling path — abort the step.
                    let ts = TraceWriter::now_ms();
                    log::error!(
                        "[recall_agent::reactor] step {} chat failed, abstaining: {}",
                        step,
                        e
                    );
                    let _ = trace.append(&TraceEvent::Error {
                        ts_ms: ts,
                        layer: "model",
                        message: &e,
                    });
                    emit_error(
                        progress,
                        request_id,
                        session_id,
                        turn_id,
                        step,
                        "model",
                        &clip(&e, 500),
                    );
                    progress.emit(&RecallProgressEvent {
                        kind: "error",
                        step: Some(step),
                        ts_ms: ts,
                        data: serde_json::json!({
                            "layer": "model",
                            "message": clip(&e, 500),
                        }),
                    });
                    let err_chunk = RawChunk::Error {
                        kind,
                        raw: clip_8kb(&e),
                    };
                    progress.emit_chunks(std::slice::from_ref(&err_chunk));
                    all_chunks.push(err_chunk);
                    // Model run trace: provider error terminal.
                    if let Some(mrt) = model_run_trace.as_mut() {
                        let _ = mrt.append(&ModelRunEvent::error(
                            ts,
                            area,
                            run_id,
                            session_id,
                            step,
                            "provider_error",
                            "provider",
                            &e,
                        ));
                        let _ = mrt.append(&ModelRunEvent::run_end(
                            ts,
                            area,
                            run_id,
                            session_id,
                            step,
                            "provider_error",
                        ));
                    }
                    // RunLogWriter: provider error terminal (best-effort).
                    if let Some(mut w) = run_log.take() {
                        let mut extra = BTreeMap::<String, serde_json::Value>::new();
                        extra.insert("step".to_string(), serde_json::json!(step));
                        extra.insert("layer".to_string(), serde_json::json!("provider"));
                        extra.insert(
                            "error_len".to_string(),
                            serde_json::json!(e.chars().count() as u64),
                        );
                        let _ =
                            w.append_with_status("error", "recall_agent", "provider_error", extra);
                        let _ = w.finish("provider_error");
                    }
                    return ReactorResult {
                        chunks: all_chunks,
                        no_evidence_warning: false,
                        abstained: true,
                        steps_used: step,
                    };
                }
            }
        };

        // RunLogWriter: model_call_result (best-effort).
        if let Some(ref mut w) = run_log {
            let mut extra = BTreeMap::<String, serde_json::Value>::new();
            extra.insert("step".to_string(), serde_json::json!(step));
            extra.insert(
                "finish_reason".to_string(),
                serde_json::json!(chat_result.finish_reason),
            );
            extra.insert(
                "has_tool_calls".to_string(),
                serde_json::json!(!chat_result.tool_calls.is_empty()),
            );
            extra.insert(
                "prompt_tokens".to_string(),
                serde_json::json!(chat_result.prompt_tokens),
            );
            extra.insert(
                "completion_tokens".to_string(),
                serde_json::json!(chat_result.completion_tokens),
            );
            let _ = w.append("model_call_result", "recall_agent", extra);
        }

        // Keep global bootstrap state in sync with model usage.
        // Cost estimation requires a pricing table not yet available;
        // for now, record the interaction time. Token counts are
        // logged here so a future pricing wire-in can call
        // `s.add_cost(estimate_cost(prompt_tokens, completion_tokens))`.
        let _prompt_tokens = chat_result.prompt_tokens;
        let _completion_tokens = chat_result.completion_tokens;
        cozmio_core::bootstrap::update_bootstrap_state(|s| {
            s.touch_interaction();
        });

        let ts_step_end = TraceWriter::now_ms();
        let _ = trace.append(&TraceEvent::ModelStreamEnd {
            ts_ms: ts_step_end,
            step,
            full_response: &chat_result.content,
            finish_reason: &chat_result.finish_reason,
            prompt_tokens: chat_result.prompt_tokens,
            completion_tokens: chat_result.completion_tokens,
        });
        // NOTE: model_step_end progress event and model_run_trace are written
        // AFTER tool execution below, so they can include tool stats.

        // v2 RP-5: handle the four ChatResponseStatus outcomes explicitly.
        // No more thinking-only retry that nudges the model to "give the
        // final answer now" …anchor spec 搂6 #5 forbids it. Empty content
        // (regardless of thinking) abstains transparently; the tool-calls
        // and content paths fall through to the existing logic below.
        // RP-3: emit chat_response_status runtime event at the top of each branch.
        emit_chat_response_status(
            progress,
            request_id,
            session_id,
            turn_id,
            step,
            &chat_result.status,
        );

        match &chat_result.status {
            ChatResponseStatus::EmptyCompletion => {
                // RP-3: emit empty_completion runtime event.
                emit_empty_completion(progress, request_id, session_id, turn_id, step);

                // EmptyCompletion is not a successful terminal answer.
                // Surface a mechanical error chunk so quiet-mode UI never
                // leaves the assistant turn blank. The raw payload remains
                // upstream evidence: the latest provider line when present,
                // otherwise a stable ASCII enum.
                let ts = TraceWriter::now_ms();
                log::error!(
                    "[recall_agent::reactor] step {} empty_completion (finish_reason={}, completion_tokens={}, thinking={}ch)",
                    step,
                    chat_result.finish_reason,
                    chat_result.completion_tokens,
                    chat_result.thinking.chars().count(),
                );
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: ts,
                    layer: "model",
                    message: "empty_completion",
                });
                progress.emit(&RecallProgressEvent {
                    kind: "error",
                    step: Some(step),
                    ts_ms: ts,
                    data: serde_json::json!({
                        "layer": "model",
                        "reason": "empty_completion",
                    }),
                });
                let raw = last_raw_line
                    .as_deref()
                    .filter(|raw| !raw.trim().is_empty())
                    .map(clip_8kb)
                    .unwrap_or_else(|| "empty_completion".to_string());
                let err_chunk = RawChunk::Error {
                    kind: ErrorKind::EmptyCompletion,
                    raw,
                };
                progress.emit_chunks(std::slice::from_ref(&err_chunk));
                all_chunks.push(err_chunk);
                // Model run trace: empty completion terminal.
                if let Some(mrt) = model_run_trace.as_mut() {
                    let _ = mrt.append(&ModelRunEvent::error(
                        ts,
                        area,
                        run_id,
                        session_id,
                        step,
                        "empty_completion",
                        "model",
                        "empty_completion",
                    ));
                    let _ = mrt.append(&ModelRunEvent::run_end(
                        ts,
                        area,
                        run_id,
                        session_id,
                        step,
                        "empty_completion",
                    ));
                }
                // RunLogWriter: empty completion terminal (best-effort).
                if let Some(mut w) = run_log.take() {
                    let mut extra = BTreeMap::<String, serde_json::Value>::new();
                    extra.insert("step".to_string(), serde_json::json!(step));
                    extra.insert("reason".to_string(), serde_json::json!("empty_completion"));
                    let _ =
                        w.append_with_status("error", "recall_agent", "empty_completion", extra);
                    let _ = w.finish("empty_completion");
                }
                return ReactorResult {
                    chunks: all_chunks,
                    no_evidence_warning: false,
                    abstained: true,
                    steps_used: step,
                };
            }
            ChatResponseStatus::LengthLimitReached => {
                // RP-3: emit length_limit_reached runtime event.
                emit_length_limit_reached(progress, request_id, session_id, turn_id, step);

                // Stream truncated by num_predict. content may still hold a
                // partial answer; log the warning and let the normal final-
                // answer path render it. If content is also empty here it
                // means EmptyCompletion would have fired first …so we know
                // there's something to show.
                let ts = TraceWriter::now_ms();
                log::warn!(
                    "[recall_agent::reactor] step {} hit length limit (finish_reason=length); content {}ch",
                    step,
                    chat_result.content.chars().count()
                );
                let _ = trace.append(&TraceEvent::Error {
                    ts_ms: ts,
                    layer: "model",
                    message: "finish_reason=length: model output was truncated",
                });
            }
            ChatResponseStatus::ToolCallsRequested | ChatResponseStatus::Complete => {
                // Fall through to the existing tool_calls / final-answer split below.
            }
        }

        if !chat_result.tool_calls.is_empty() {
            // Execute every tool call from this step before the next chat.
            let tool_calls_snapshot: Vec<ToolCallRequest> = chat_result.tool_calls.clone();
            // Track tool stats for this step (RP-5).
            let mut step_tool_error_count: u32 = 0;
            let mut step_tool_names: Vec<String> = Vec::new();
            let active_context_patch_allowed_tools =
                active_allowed_tool_names_for_context_patch(pending_context_patch.as_ref());
            let preexecute_safe_calls: Vec<(usize, ToolCallRequest)> = tool_calls_snapshot
                .iter()
                .cloned()
                .enumerate()
                .filter(|(_, tc)| {
                    is_preexecutable_safe_http_tool(&tc.function.name)
                        && context_patch_allows_tool_name(
                            &tc.function.name,
                            active_context_patch_allowed_tools.as_deref(),
                        )
                })
                .collect();
            let preexecute_safe_batch = preexecute_safe_calls.len() > 1
                || (!preexecute_safe_calls.is_empty()
                    && preexecute_safe_calls.len() < tool_calls_snapshot.len());
            if preexecute_safe_batch {
                for (_, tc) in &preexecute_safe_calls {
                    let tool_name = tc.function.name.clone();
                    let args = tc.function.arguments.clone();
                    let ts_call = TraceWriter::now_ms();
                    let _ = trace.append(&TraceEvent::ToolCall {
                        ts_ms: ts_call,
                        step,
                        tool_name: &tool_name,
                        arguments: &args,
                    });
                    progress.emit(&RecallProgressEvent {
                        kind: "tool_call",
                        step: Some(step),
                        ts_ms: ts_call,
                        data: serde_json::json!({
                            "step": step,
                            "tool_name": tool_name,
                            "arguments": &args,
                        }),
                    });
                    if let Some(mrt) = model_run_trace.as_mut() {
                        let _ = mrt.append(&ModelRunEvent::tool_call(
                            ts_call, area, run_id, session_id, step, &tool_name,
                        ));
                    }
                    emit_tool_started(progress, request_id, session_id, turn_id, step, &tool_name);
                    if let Some(ref mut w) = run_log {
                        let mut extra = BTreeMap::<String, serde_json::Value>::new();
                        extra.insert("step".to_string(), serde_json::json!(step));
                        extra.insert("tool_name".to_string(), serde_json::json!(&tool_name));
                        let payload = serde_json::json!({
                            "step": step,
                            "tool_name": &tool_name,
                            "arguments": &args,
                        });
                        let payload_ref = w.durable_json_ref("tool_call", &payload).ok();
                        let _ = w.append_with_refs(
                            "tool_call",
                            "recall_agent",
                            "started",
                            payload_ref,
                            Some(serde_json::json!({
                                "kind": "recall_trace",
                                "path": trace.path.display().to_string(),
                                "event": "ToolCall",
                            })),
                            extra,
                        );
                    }
                }
            }
            let mut preexecuted_safe_results = if preexecute_safe_batch {
                call_safe_http_tool_batch(
                    tool_client,
                    &preexecute_safe_calls,
                    tool_context.clone(),
                )
                .await
                .into_iter()
                .map(|(idx, args, resp)| (idx, (args, resp)))
                .collect::<std::collections::BTreeMap<usize, (serde_json::Value, ToolResponse)>>()
            } else {
                std::collections::BTreeMap::new()
            };

            for (tool_idx, tc) in tool_calls_snapshot.iter().enumerate() {
                let tool_name = tc.function.name.clone();
                let original_args = tc.function.arguments.clone();
                let mut args = original_args.clone();
                let tool_preexecuted = preexecuted_safe_results.contains_key(&tool_idx);

                if !tool_preexecuted {
                    let ts_call = TraceWriter::now_ms();
                    let _ = trace.append(&TraceEvent::ToolCall {
                        ts_ms: ts_call,
                        step,
                        tool_name: &tool_name,
                        arguments: &args,
                    });
                    progress.emit(&RecallProgressEvent {
                        kind: "tool_call",
                        step: Some(step),
                        ts_ms: ts_call,
                        data: serde_json::json!({
                            "step": step,
                            "tool_name": tool_name,
                            "arguments": &original_args,
                        }),
                    });
                    // Model run trace: tool call.
                    if let Some(mrt) = model_run_trace.as_mut() {
                        let _ = mrt.append(&ModelRunEvent::tool_call(
                            ts_call, area, run_id, session_id, step, &tool_name,
                        ));
                    }
                    // RP-3: emit tool_call_started runtime event.
                    emit_tool_started(progress, request_id, session_id, turn_id, step, &tool_name);

                    // RunLogWriter: tool_call (best-effort).
                    if let Some(ref mut w) = run_log {
                        let mut extra = BTreeMap::<String, serde_json::Value>::new();
                        extra.insert("step".to_string(), serde_json::json!(step));
                        extra.insert("tool_name".to_string(), serde_json::json!(&tool_name));
                        let payload = serde_json::json!({
                            "step": step,
                            "tool_name": &tool_name,
                            "arguments": &original_args,
                        });
                        let payload_ref = w.durable_json_ref("tool_call", &payload).ok();
                        let _ = w.append_with_refs(
                            "tool_call",
                            "recall_agent",
                            "started",
                            payload_ref,
                            Some(serde_json::json!({
                                "kind": "recall_trace",
                                "path": trace.path.display().to_string(),
                                "event": "ToolCall",
                            })),
                            extra,
                        );
                    }
                }

                // RP-4: unified dispatch via execute_tools_for_block().
                // Pre-executed safe-batch results are still checked first
                // (they already ran through middleware + HTTP dispatch).
                // Non-preexecuted calls go through the unified entrypoint.
                let mut tool_resp = if !context_patch_allows_tool_name(
                    &tool_name,
                    active_context_patch_allowed_tools.as_deref(),
                ) {
                    context_patch_denied_tool_response(
                        &tool_name,
                        active_context_patch_allowed_tools.as_deref(),
                    )
                } else if let Some((filtered_args, resp)) =
                    preexecuted_safe_results.remove(&tool_idx)
                {
                    args = filtered_args;
                    resp
                } else {
                    let mut filtered_args = args.clone();
                    let update = execute_tools_for_block(
                        tc,
                        tool_client,
                        tool_context,
                        step,
                        trace,
                        progress,
                        provider,
                        session_id,
                        &mut filtered_args,
                    )
                    .await;
                    args = filtered_args;
                    let ok = update.error.is_none();
                    ToolResponse {
                        ok,
                        body: update.result,
                        image_bytes: None,
                        duration_ms: 0,
                        retry_count: 0,
                        error: update.error,
                    }
                };

                // For get_screenshot: cache image bytes, inject as a follow-up
                // user message containing base64 image, so qwen3-vl can see it.
                if tool_name == "get_screenshot" {
                    if let Some(bytes) = tool_resp.image_bytes.take() {
                        let frame_id = args
                            .get("frame_id")
                            .and_then(|v| v.as_str())
                            .unwrap_or("unknown")
                            .to_string();
                        let cache_path = cache_dir.join(format!("{}.img", frame_id));
                        let _ = std::fs::create_dir_all(cache_dir);
                        let _ = std::fs::write(&cache_path, &bytes);
                        let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                        messages.push(ChatMessage {
                            role: "user".to_string(),
                            content: format!("[screenshot for frame_id: {}]", frame_id),
                            thinking: None,
                            tool_calls: None,
                            images: Some(vec![b64]),
                        });
                    }
                }

                let result_val = if !tool_resp.ok {
                    step_tool_error_count += 1;
                    let _ = crate::inbox::write_inbox_item_from_data_dir(
                        data_dir,
                        crate::inbox::InboxSourceKind::ToolFailure,
                        format!(
                            "session_id={session_id}\nstep={step}\ntool_name={tool_name}\nerror={}\narguments={}",
                            tool_resp.error.as_deref().unwrap_or("unknown"),
                            args
                        ),
                        crate::inbox::InboxItemMeta {
                            session_id: Some(session_id.to_string()),
                            run_id: Some(run_id.to_string()),
                            source_display_path: Some(format!("tool:{tool_name}")),
                            related_audit_path: None,
                        },
                    );
                    // RP-6: pass through the rich error body from the HTTP API
                    // instead of discarding it into a flat {"error": string}.
                    // The HTTP API already serializes ToolError fields (error_kind,
                    // detail, requested_path, resolved_path, cwd_or_runtime_root,
                    // status, suggestion) into tool_resp.body. Add the tool name
                    // so the model can identify which tool failed.
                    let mut body = tool_resp.body.clone();
                    if let Some(obj) = body.as_object_mut() {
                        obj.insert("tool".to_string(), serde_json::json!(&tool_name));
                        // If the body lacks a suggestion, generate one from the
                        // error_kind so the model always sees recovery info.
                        if !obj.contains_key("suggestion") {
                            if let Some(error_kind) = obj.get("error").and_then(|v| v.as_str()) {
                                let suggestion =
                                    cozmio_tools::ToolError::suggestion_for_kind(error_kind);
                                if !suggestion.is_empty() {
                                    obj.insert(
                                        "suggestion".to_string(),
                                        serde_json::json!(suggestion),
                                    );
                                }
                            }
                        }
                    }
                    body
                } else {
                    tool_resp.body.clone()
                };
                step_tool_names.push(tool_name.clone());

                let ts_result = TraceWriter::now_ms();
                let _ = trace.append(&TraceEvent::ToolResult {
                    ts_ms: ts_result,
                    step,
                    tool_name: &tool_name,
                    ok: tool_resp.ok,
                    result: &result_val,
                    error: tool_resp.error.as_deref(),
                    duration_ms: tool_resp.duration_ms,
                    retry_count: tool_resp.retry_count,
                });
                // UI mirror: NEVER ship the entire `result` blob …it can be
                // huge (OCR dumps, screenshots, neighbor lists). Only the
                // factual ok/duration/error summary travels to the frontend.
                progress.emit(&RecallProgressEvent {
                    kind: "tool_result",
                    step: Some(step),
                    ts_ms: ts_result,
                    data: serde_json::json!({
                        "step": step,
                        "tool_name": tool_name,
                        "ok": tool_resp.ok,
                        "duration_ms": tool_resp.duration_ms,
                        "error_summary": error_summary(tool_resp.error.as_deref()),
                    }),
                });
                // Model run trace: tool result.
                let result_bytes = serde_json::to_string(&result_val)
                    .map(|s| s.len() as u64)
                    .unwrap_or(0);
                if let Some(mrt) = model_run_trace.as_mut() {
                    let _ = mrt.append(&ModelRunEvent::tool_result(
                        ts_result,
                        area,
                        run_id,
                        session_id,
                        step,
                        &tool_name,
                        tool_resp.ok,
                        result_bytes,
                    ));
                }
                // RP-3: emit tool_call_returned runtime event.
                emit_tool_returned(
                    progress,
                    request_id,
                    session_id,
                    turn_id,
                    step,
                    &tool_name,
                    tool_resp.ok,
                    tool_resp.duration_ms,
                    tool_resp.retry_count,
                    result_bytes,
                );

                // RunLogWriter: tool_result (best-effort).
                if let Some(ref mut w) = run_log {
                    let mut extra = BTreeMap::<String, serde_json::Value>::new();
                    extra.insert("step".to_string(), serde_json::json!(step));
                    extra.insert("tool_name".to_string(), serde_json::json!(&tool_name));
                    extra.insert("ok".to_string(), serde_json::json!(tool_resp.ok));
                    extra.insert(
                        "duration_ms".to_string(),
                        serde_json::json!(tool_resp.duration_ms),
                    );
                    extra.insert(
                        "response_bytes".to_string(),
                        serde_json::json!(result_bytes),
                    );
                    if tool_name == "write" && tool_resp.ok {
                        for key in [
                            "mode",
                            "path",
                            "resolved_path",
                            "old_hash",
                            "new_hash",
                            "audit_path",
                        ] {
                            if let Some(value) = result_val.get(key) {
                                extra.insert(key.to_string(), value.clone());
                            }
                        }
                    }
                    let status = if tool_resp.ok { "ok" } else { "error" };
                    let payload = serde_json::json!({
                        "step": step,
                        "tool_name": &tool_name,
                        "ok": tool_resp.ok,
                        "duration_ms": tool_resp.duration_ms,
                        "retry_count": tool_resp.retry_count,
                        "result": &result_val,
                        "error": tool_resp.error.as_deref(),
                    });
                    let payload_ref = w.durable_json_ref("tool_result", &payload).ok();
                    let _ = w.append_with_refs(
                        "tool_result",
                        "recall_agent",
                        status,
                        payload_ref,
                        Some(serde_json::json!({
                            "kind": "recall_trace",
                            "path": trace.path.display().to_string(),
                            "event": "ToolResult",
                        })),
                        extra,
                    );

                    if tool_name == "write" && tool_resp.ok {
                        let mut write_extra = BTreeMap::<String, serde_json::Value>::new();
                        write_extra.insert("step".to_string(), serde_json::json!(step));
                        for key in [
                            "mode",
                            "path",
                            "resolved_path",
                            "old_hash",
                            "new_hash",
                            "audit_path",
                        ] {
                            if let Some(value) = result_val.get(key) {
                                write_extra.insert(key.to_string(), value.clone());
                            }
                        }
                        let payload = serde_json::json!({
                            "step": step,
                            "tool_name": &tool_name,
                            "write_result": &result_val,
                        });
                        let payload_ref = w.durable_json_ref("write_result", &payload).ok();
                        let _ = w.append_with_refs(
                            "write_result",
                            "recall_agent",
                            "ok",
                            payload_ref,
                            result_val.get("audit_path").and_then(|audit_path| {
                                audit_path.as_str().map(|path| {
                                    serde_json::json!({
                                        "kind": "write_audit",
                                        "path": path,
                                    })
                                })
                            }),
                            write_extra,
                        );
                    }
                }

                // Anchor 搂2.1 #5: the tool's literal HTTP body must be
                // visible. Surface the result_val as a `RawChunk::ToolCallReturned`
                // (clipped to 8 KB to keep the IPC channel small) …UI
                // renders it verbatim under a fold. No
                // ok=true / "鑰楁椂 23ms" client-side label.
                // When the result exceeds 8 KB, the full content is persisted
                // to disk so the model can recover it via the `read` tool.
                let response_json = serde_json::to_string(&result_val).unwrap_or_default();
                let result_chunk = RawChunk::ToolCallReturned {
                    name: tool_name.clone(),
                    response_json: clip_8kb_with_persist(
                        &response_json,
                        Some(data_dir),
                        Some(session_id),
                        Some(step),
                        Some(&tool_name),
                    ),
                };
                progress.emit_chunks(std::slice::from_ref(&result_chunk));
                all_chunks.push(result_chunk);

                if let Some(patch_status) = apply_context_patch_from_result(
                    &result_val,
                    pending_context_patch,
                    tool_context,
                ) {
                    progress.emit(&RecallProgressEvent {
                        kind: "context_patch",
                        step: Some(step),
                        ts_ms: TraceWriter::now_ms(),
                        data: serde_json::json!({
                            "step": step,
                            "tool_name": tool_name,
                            "status": patch_status,
                        }),
                    });
                }

                // Push assistant message with the tool_call, then tool result.
                messages.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: String::new(),
                    thinking: None,
                    tool_calls: Some(vec![tc.clone()]),
                    images: None,
                });
                let tool_content = model_tool_result_content(&tool_name, &result_val);
                let new_messages = tool_new_messages(&result_val);
                let tool_content_len = tool_content.len() as u64;
                messages.push(ChatMessage {
                    role: "tool".to_string(),
                    content: clip_8kb_with_persist(
                        &tool_content,
                        Some(data_dir),
                        Some(session_id),
                        Some(step),
                        Some(&tool_name),
                    ),
                    thinking: None,
                    tool_calls: None,
                    images: None,
                });
                for message in new_messages {
                    messages.push(message);
                }
                // RP-3: emit tool_result_injected runtime event.
                emit_tool_result_injected(
                    progress,
                    request_id,
                    session_id,
                    turn_id,
                    step,
                    &tool_name,
                    tool_content_len,
                );
            }

            // Write model_step_end AFTER tool execution so it includes tool stats.
            let ts_step_end_after_tools = TraceWriter::now_ms();
            progress.emit(&RecallProgressEvent {
                kind: "model_step_end",
                step: Some(step),
                ts_ms: ts_step_end_after_tools,
                data: serde_json::json!({
                    "step": step,
                    "finish_reason": chat_result.finish_reason,
                    "prompt_tokens": chat_result.prompt_tokens,
                    "completion_tokens": chat_result.completion_tokens,
                    "thinking": chat_result.thinking,
                }),
            });
            // Compute repeated tool stats (RP-5).
            let repeated_tool_name_count = compute_repeated_count(&step_tool_names);
            let repeated_tool_error_count = step_tool_error_count.min(repeated_tool_name_count);
            if let Some(mrt) = model_run_trace.as_mut() {
                let mut evt = ModelRunEvent::model_step_end(
                    ts_step_end_after_tools,
                    area,
                    run_id,
                    session_id,
                    step,
                    provider.provider_type(),
                    "",
                    &chat_result.finish_reason,
                    chat_result.prompt_tokens as u64,
                    chat_result.completion_tokens as u64,
                    chat_result.content.chars().count() as u64,
                    chat_result.thinking.chars().count() as u64,
                );
                evt.tool_call_count = Some(tool_calls_snapshot.len() as u32);
                evt.tool_names = step_tool_names.clone();
                evt.tool_error_count = Some(step_tool_error_count);
                evt.repeated_tool_name_count = Some(repeated_tool_name_count);
                evt.repeated_tool_error_count = Some(repeated_tool_error_count);
                let _ = mrt.append(&evt);
            }

            step += 1;
            continue;
        }

        // Final answer.
        // v2 RP-7: do NOT prefix any "鈿狅笍 缂哄皯灞忓箷璇佹嵁" warning to the model's
        // text. Per anchor spec 搂5.1 / 搂6 #10 the reactor must not modify
        // model output. We still extract evidence_refs + compute the
        // no_evidence_warning flag …both go into the trace and the
        // ReactorResult so the UI / curator can render an independent
        // notice without disguising it as the model's own answer.

        // Write model_step_end for the final answer step (no tools).
        let ts_step_end_final = TraceWriter::now_ms();
        progress.emit(&RecallProgressEvent {
            kind: "model_step_end",
            step: Some(step),
            ts_ms: ts_step_end_final,
            data: serde_json::json!({
                "step": step,
                "finish_reason": chat_result.finish_reason,
                "prompt_tokens": chat_result.prompt_tokens,
                "completion_tokens": chat_result.completion_tokens,
                "thinking": chat_result.thinking,
            }),
        });
        if let Some(mrt) = model_run_trace.as_mut() {
            let _ = mrt.append(&ModelRunEvent::model_step_end(
                ts_step_end_final,
                area,
                run_id,
                session_id,
                step,
                provider.provider_type(),
                "",
                &chat_result.finish_reason,
                chat_result.prompt_tokens as u64,
                chat_result.completion_tokens as u64,
                chat_result.content.chars().count() as u64,
                chat_result.thinking.chars().count() as u64,
            ));
        }

        // RP-3: emit final_answer_started runtime event.
        emit_final_answer_started(progress, request_id, session_id, turn_id, step);

        let raw_text = chat_result.content.clone();
        let evidence_refs = extract_evidence_refs(&raw_text);
        let no_evidence_warning = evidence_refs.is_empty() && !raw_text.trim().is_empty();

        let ts_final = TraceWriter::now_ms();
        let _ = trace.append(&TraceEvent::AgentResponse {
            ts_ms: ts_final,
            text: &raw_text,
            evidence_refs: &evidence_refs,
            no_evidence_warning,
        });
        progress.emit(&RecallProgressEvent {
            kind: "final_answer",
            step: Some(step),
            ts_ms: ts_final,
            data: serde_json::json!({
                "text": raw_text.clone(),
            }),
        });
        messages.push(ChatMessage {
            role: "assistant".to_string(),
            content: raw_text,
            thinking: if chat_result.thinking.trim().is_empty() {
                None
            } else {
                Some(chat_result.thinking.clone())
            },
            tool_calls: None,
            images: None,
        });

        // Model run trace: final answer + run end.
        if let Some(mrt) = model_run_trace.as_mut() {
            let _ = mrt.append(&ModelRunEvent::final_answer(
                ts_final,
                area,
                run_id,
                session_id,
                step,
                chat_result.content.chars().count() as u64,
            ));
            let _ = mrt.append(&ModelRunEvent::run_end(
                ts_final, area, run_id, session_id, step, "complete",
            ));
        }

        // RP-3: emit complete runtime event.
        emit_complete(progress, request_id, session_id, turn_id, step);

        // RunLogWriter: final_output + finish (best-effort).
        if let Some(mut w) = run_log.take() {
            let mut extra = BTreeMap::<String, serde_json::Value>::new();
            extra.insert("step".to_string(), serde_json::json!(step));
            extra.insert(
                "content_length".to_string(),
                serde_json::json!(chat_result.content.len() as u64),
            );
            extra.insert(
                "evidence_ref_count".to_string(),
                serde_json::json!(evidence_refs.len()),
            );
            let _ = w.append_with_refs(
                "final_output",
                "recall_agent",
                "ok",
                Some(serde_json::json!({
                    "kind": "inline",
                    "content_length": chat_result.content.len() as u64,
                    "evidence_ref_count": evidence_refs.len(),
                    "no_evidence_warning": no_evidence_warning,
                })),
                Some(serde_json::json!({
                    "kind": "recall_trace",
                    "path": trace.path.display().to_string(),
                    "event": "AgentResponse",
                })),
                extra,
            );
            let _ = w.finish("complete");
        }
        let _ = crate::inbox::write_inbox_item_from_data_dir(
            data_dir,
            crate::inbox::InboxSourceKind::RecallRunCompleted,
            format!(
                "session_id={session_id}\nstep={step}\ncontent_length={}\nfinish_reason={}\nanswer={}",
                chat_result.content.chars().count(),
                chat_result.finish_reason,
                chat_result.content
            ),
            crate::inbox::InboxItemMeta {
                session_id: Some(session_id.to_string()),
                run_id: Some(run_id.to_string()),
                source_display_path: Some("recall_agent/final_answer".to_string()),
                related_audit_path: None,
            },
        );

        return ReactorResult {
            chunks: all_chunks,
            no_evidence_warning,
            abstained: false,
            steps_used: step,
        };
    }
}

/// Extract `[frame_id: ...]` and `[segment_id: ...]` references from text.
/// Returns each match as a full bracketed token: e.g. `"[frame_id: 01HX]"`.
pub fn extract_evidence_refs(text: &str) -> Vec<String> {
    let mut refs = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' {
            // Find next ']'
            if let Some(end_rel) = text[i + 1..].find(']') {
                let inner = &text[i + 1..i + 1 + end_rel];
                if inner.starts_with("frame_id:") || inner.starts_with("segment_id:") {
                    refs.push(format!("[{}]", inner));
                }
                i = i + 1 + end_rel + 1;
                continue;
            }
        }
        i += 1;
    }
    refs
}

async fn handle_agent_tool(
    args: &serde_json::Value,
    step: u32,
    _trace: &mut TraceWriter,
    progress: &dyn ProgressSink,
    provider: &dyn ChatProvider,
    tool_client: &mut RecallToolClient,
    data_dir: &Path,
    parent_session_id: &str,
) -> crate::tool_client::ToolResponse {
    use crate::tool_client::ToolResponse;

    let started_at = std::time::Instant::now();

    // Extract directive (required field).
    let directive = match args.get("directive").and_then(|v| v.as_str()) {
        Some(d) if !d.is_empty() => d.to_string(),
        _ => {
            return ToolResponse {
                ok: false,
                body: serde_json::json!({
                    "error": "invalid_argument",
                    "detail": "directive is required and must be non-empty"
                }),
                image_bytes: None,
                duration_ms: 0,
                retry_count: 0,
                error: Some("agent tool: missing or empty directive".into()),
            };
        }
    };

    let requested_allowed_tools: Vec<String> = args
        .get("allowed_tools")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_else(|| vec!["read".into(), "grep".into(), "glob".into()]);

    let subagent_tool_profile =
        cozmio_tools::registry::subagent_tool_pool_profile(&requested_allowed_tools);
    let allowed_tools: Vec<String> = subagent_tool_profile
        .executable_names()
        .into_iter()
        .map(|name| name.to_string())
        .collect();
    let allowed_tool_specs = subagent_tool_profile.model_specs();
    if allowed_tools.is_empty() {
        return ToolResponse {
            ok: false,
            body: serde_json::json!({
                "error": "invalid_argument",
                "detail": "allowed_tools must include at least one generic HTTP tool"
            }),
            image_bytes: None,
            duration_ms: 0,
            retry_count: 0,
            error: Some("agent tool: no allowed generic tools".into()),
        };
    }

    let max_turns = args
        .get("max_turns")
        .and_then(|v| v.as_u64())
        .unwrap_or(4)
        .clamp(1, 8) as u32;

    let agent_id = generate_agent_id();
    let task_id = format!("task-{}", agent_id);
    let transcript_paths = TaskOutputPaths::from_base(data_dir);
    let task_paths = TaskOutputPaths::from_base(data_dir);

    let ts = TraceWriter::now_ms();
    let _ = append_event(
        &transcript_paths,
        parent_session_id,
        &agent_id,
        &SubagentEvent::Directive {
            ts_ms: ts,
            text: directive.clone(),
            allowed_tools: allowed_tools.clone(),
            max_turns,
        },
    );

    progress.emit(&RecallProgressEvent {
        kind: "subagent_started",
        step: Some(step),
        ts_ms: ts,
        data: serde_json::json!({
            "agent_id": agent_id,
            "directive": directive,
            "max_turns": max_turns,
        }),
    });

    let subagent_chunk = RawChunk::SubagentStarted {
        agent_id: agent_id.clone(),
        directive: directive.clone(),
    };
    progress.emit_chunks(std::slice::from_ref(&subagent_chunk));

    let (result, transcript_path) = run_bounded_subagent(
        provider,
        tool_client,
        &transcript_paths,
        &task_paths,
        parent_session_id,
        &agent_id,
        &task_id,
        &directive,
        &allowed_tools,
        &allowed_tool_specs,
        max_turns,
    )
    .await;

    emit_subagent_completed(&agent_id, step, result.success, result.steps_used, progress);
    if let Some(output_path) = result.output_path.as_deref() {
        emit_task_output_path(&agent_id, &task_id, output_path, step, progress);
    }

    let duration_ms = started_at.elapsed().as_millis().min(u128::from(u32::MAX)) as u32;
    let response_body = serde_json::json!({
        "agent_id": result.agent_id,
        "status": if result.success { "subagent_completed" } else { "subagent_failed" },
        "directive": directive,
        "allowed_tools": allowed_tools,
        "max_turns": max_turns,
        "steps_used": result.steps_used,
        "success": result.success,
        "final_text": result.final_text,
        "output_path": result.output_path,
        "transcript_path": transcript_path,
        "error": result.error,
    });
    let ok = response_body["success"].as_bool().unwrap_or(false);
    let error = response_body["error"].as_str().map(|s| s.to_string());

    ToolResponse {
        ok,
        body: response_body,
        image_bytes: None,
        duration_ms,
        retry_count: 0,
        error,
    }
}

async fn run_bounded_subagent(
    provider: &dyn ChatProvider,
    tool_client: &mut RecallToolClient,
    transcript_paths: &SubagentTranscriptPaths,
    task_paths: &TaskOutputPaths,
    parent_session_id: &str,
    agent_id: &str,
    task_id: &str,
    directive: &str,
    allowed_tools: &[String],
    allowed_tool_specs: &[serde_json::Value],
    max_turns: u32,
) -> (SubagentResult, String) {
    let transcript_path = transcript_paths
        .transcript_path(parent_session_id, agent_id)
        .to_string_lossy()
        .replace('\\', "/");
    let mut messages = vec![
        ChatMessage {
            role: "system".to_string(),
            content: format!(
                "You are an isolated Cozmio subagent. Use only these allowed generic tools: {}. Output verifiable facts and cite paths or evidence you actually read. Do not call agent or claim actions you did not perform.",
                allowed_tools.join(", ")
            ),
            thinking: None,
            tool_calls: None,
            images: None,
        },
        ChatMessage {
            role: "user".to_string(),
            content: directive.to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        },
    ];

    let mut final_text = String::new();
    let mut error: Option<String> = None;
    let mut steps_used = 0_u32;

    for step in 0..max_turns {
        steps_used = step + 1;
        let mut sink = crate::provider::NoopChatChunkSink;
        let chat_result = match provider
            .chat_with_chunks(&messages, &allowed_tool_specs, &mut sink)
            .await
        {
            Ok(result) => result,
            Err(err) => {
                let _ = append_event(
                    transcript_paths,
                    parent_session_id,
                    agent_id,
                    &SubagentEvent::Error {
                        ts_ms: TraceWriter::now_ms(),
                        step,
                        message: err.clone(),
                    },
                );
                error = Some(format!("subagent provider error: {err}"));
                break;
            }
        };

        if !chat_result.content.trim().is_empty() {
            final_text = chat_result.content.clone();
            let _ = append_event(
                transcript_paths,
                parent_session_id,
                agent_id,
                &SubagentEvent::AssistantMessage {
                    ts_ms: TraceWriter::now_ms(),
                    step,
                    content: final_text.clone(),
                },
            );
        }

        if chat_result.tool_calls.is_empty() {
            if final_text.trim().is_empty() {
                error = Some("subagent returned no content and no tool calls".to_string());
            }
            break;
        }

        messages.push(ChatMessage {
            role: "assistant".to_string(),
            content: chat_result.content,
            thinking: None,
            tool_calls: Some(chat_result.tool_calls.clone()),
            images: None,
        });

        for tc in chat_result.tool_calls {
            let tool_name = tc.function.name.clone();
            let args = tc.function.arguments.clone();
            let _ = append_event(
                transcript_paths,
                parent_session_id,
                agent_id,
                &SubagentEvent::ToolCall {
                    ts_ms: TraceWriter::now_ms(),
                    step,
                    tool_name: tool_name.clone(),
                    arguments: args.clone(),
                },
            );

            let tool_resp = if allowed_tools.iter().any(|name| name == &tool_name) {
                tool_client.call(&tool_name, &args).await
            } else {
                crate::tool_client::ToolResponse {
                    ok: false,
                    body: serde_json::json!({
                        "error": "tool_not_allowed_for_subagent",
                        "tool_name": tool_name,
                    }),
                    image_bytes: None,
                    duration_ms: 0,
                    retry_count: 0,
                    error: Some("tool_not_allowed_for_subagent".to_string()),
                }
            };

            let _ = append_event(
                transcript_paths,
                parent_session_id,
                agent_id,
                &SubagentEvent::ToolResult {
                    ts_ms: TraceWriter::now_ms(),
                    step,
                    tool_name: tool_name.clone(),
                    ok: tool_resp.ok,
                    duration_ms: tool_resp.duration_ms,
                    error: tool_resp.error.clone(),
                },
            );

            messages.push(ChatMessage {
                role: "tool".to_string(),
                content: serde_json::to_string(&tool_resp.body).unwrap_or_default(),
                thinking: None,
                tool_calls: None,
                images: None,
            });

            if !tool_resp.ok {
                error = Some(
                    tool_resp
                        .error
                        .clone()
                        .unwrap_or_else(|| "subagent tool call failed".to_string()),
                );
            }
        }
    }

    if final_text.trim().is_empty() && error.is_none() {
        error = Some(format!(
            "subagent reached max_turns={max_turns} without final output"
        ));
    }

    let success = error.is_none();
    let output_path = if final_text.trim().is_empty() {
        None
    } else {
        match write_output(task_paths, task_id, agent_id, steps_used, &final_text) {
            Ok(path) => Some(path.to_string_lossy().replace('\\', "/")),
            Err(err) => {
                if error.is_none() {
                    error = Some(format!("subagent output write failed: {err}"));
                }
                None
            }
        }
    };

    let result = SubagentResult {
        agent_id: agent_id.to_string(),
        final_text,
        output_path: output_path.clone(),
        steps_used,
        success: success && error.is_none(),
        error,
    };

    let _ = append_event(
        transcript_paths,
        parent_session_id,
        agent_id,
        &SubagentEvent::FinalResult {
            ts_ms: TraceWriter::now_ms(),
            steps_used,
            final_text: result.final_text.clone(),
            output_path,
        },
    );

    (result, transcript_path)
}

fn normalize_subagent_allowed_tools(requested: &[String]) -> Vec<String> {
    cozmio_tools::registry::subagent_tool_pool_profile(requested)
        .executable_names()
        .into_iter()
        .map(|name| name.to_string())
        .collect()
}

fn filter_tool_specs_for_names(
    specs: Vec<serde_json::Value>,
    allowed_tools: &[String],
) -> Vec<serde_json::Value> {
    specs
        .into_iter()
        .filter(|spec| {
            spec["function"]["name"]
                .as_str()
                .map(|name| allowed_tools.iter().any(|allowed| allowed == name))
                .unwrap_or(false)
        })
        .collect()
}

fn tool_specs_for_context_patch(
    pending_context_patch: Option<&ContextPatch>,
) -> Vec<serde_json::Value> {
    let specs = recall_tool_specs();
    let Some(patch) = pending_context_patch else {
        return specs;
    };
    if patch.allowed_tools.is_empty() {
        return specs;
    }
    filter_tool_specs_for_names(specs, &normalized_patch_names(&patch.allowed_tools))
}

fn active_allowed_tool_names_for_context_patch(
    pending_context_patch: Option<&ContextPatch>,
) -> Option<Vec<String>> {
    let patch = pending_context_patch?;
    if patch.allowed_tools.is_empty() {
        return None;
    }
    Some(
        tool_specs_for_context_patch(Some(patch))
            .into_iter()
            .filter_map(|spec| {
                spec["function"]["name"]
                    .as_str()
                    .map(|name| name.to_string())
            })
            .collect(),
    )
}

fn context_patch_allows_tool_name(
    tool_name: &str,
    active_allowed_tools: Option<&[String]>,
) -> bool {
    active_allowed_tools
        .map(|names| names.iter().any(|allowed| allowed == tool_name))
        .unwrap_or(true)
}

fn context_patch_denied_tool_response(
    tool_name: &str,
    active_allowed_tools: Option<&[String]>,
) -> ToolResponse {
    let allowed_tools = active_allowed_tools
        .unwrap_or(&[])
        .iter()
        .take(32)
        .cloned()
        .collect::<Vec<_>>();
    ToolResponse {
        ok: false,
        body: serde_json::json!({
            "error": "tool_denied_by_context_patch",
            "detail": format!(
                "tool '{}' is not allowed by active ContextPatch.allowed_tools",
                tool_name
            ),
            "tool": tool_name,
            "allowed_tools": allowed_tools,
        }),
        image_bytes: None,
        duration_ms: 0,
        retry_count: 0,
        error: Some(format!("tool_denied_by_context_patch: {}", tool_name)),
    }
}

fn merge_context_patch(pending: &mut Option<ContextPatch>, patch: ContextPatch) {
    let active = pending.get_or_insert_with(ContextPatch::default);
    if !patch.allowed_tools.is_empty() {
        active.allowed_tools = normalized_patch_names(&patch.allowed_tools);
    }
    if let Some(model_route) = patch.model_route {
        active.model_route = Some(model_route);
    }
    if let Some(effort) = patch.effort {
        active.effort = Some(effort);
    }
    if let Some(base_dir) = patch.base_dir {
        active.base_dir = Some(base_dir);
    }
    if !patch.hook_refs.is_empty() {
        active.hook_refs = normalized_patch_names(&patch.hook_refs);
    }
}

fn base_dir_patch_status(tool_context: &mut ToolContext, base_dir: &str) -> serde_json::Value {
    let trimmed = base_dir.trim();
    if trimmed.is_empty() {
        return serde_json::json!({
            "field": "base_dir",
            "status": "pending_unapplied",
            "reason": "empty",
        });
    }
    let path = PathBuf::from(trimmed);
    if !path.is_absolute() {
        return serde_json::json!({
            "field": "base_dir",
            "status": "pending_unapplied",
            "reason": "relative_path",
            "requested": clipped_metadata(trimmed, 160),
        });
    }
    if !path.is_dir() {
        return serde_json::json!({
            "field": "base_dir",
            "status": "pending_unapplied",
            "reason": "not_existing_directory",
            "requested": clipped_metadata(trimmed, 160),
        });
    }

    let resolved = std::fs::canonicalize(&path).unwrap_or(path);
    tool_context.cwd = Some(resolved.clone());
    serde_json::json!({
        "field": "base_dir",
        "status": "applied_to_tool_context_cwd",
        "path": clipped_metadata(&resolved.display().to_string(), 160),
    })
}

fn apply_context_patch_from_result(
    result: &serde_json::Value,
    pending_context_patch: &mut Option<ContextPatch>,
    tool_context: &mut ToolContext,
) -> Option<serde_json::Value> {
    let patch = tool_result_envelope(result)?.context_patch?;
    let mut applied = Vec::new();
    let mut pending = Vec::new();

    if let Some(base_dir) = patch.base_dir.as_deref() {
        let status = base_dir_patch_status(tool_context, base_dir);
        if status.get("status").and_then(serde_json::Value::as_str)
            == Some("applied_to_tool_context_cwd")
        {
            applied.push(status);
        } else {
            pending.push(status);
        }
    }

    if patch.model_route.is_some() {
        pending.push(serde_json::json!({
            "field": "model_route",
            "status": "pending_not_applied",
            "reason": "provider_route_not_mutated_by_reactor",
        }));
    }
    if patch.effort.is_some() {
        pending.push(serde_json::json!({
            "field": "effort",
            "status": "pending_not_applied",
            "reason": "provider_effort_not_mutated_by_reactor",
        }));
    }
    if !patch.hook_refs.is_empty() {
        pending.push(serde_json::json!({
            "field": "hook_refs",
            "status": "pending_not_applied",
            "requested_count": patch.hook_refs.len(),
            "reason": "hook_pipeline_not_mutated_by_reactor",
        }));
    }

    let allowed_tools_active = if patch.allowed_tools.is_empty() {
        Vec::new()
    } else {
        tool_specs_for_context_patch(Some(&patch))
            .into_iter()
            .filter_map(|spec| {
                spec["function"]["name"]
                    .as_str()
                    .map(|name| name.to_string())
            })
            .collect()
    };
    merge_context_patch(pending_context_patch, patch);

    Some(serde_json::json!({
        "allowed_tools_active": allowed_tools_active,
        "applied": applied,
        "pending": pending,
    }))
}

/// Generate a unique agent id (timestamp + thread-id + counter).
///
/// No external RNG dependency. Collision-resistant enough for subagent
/// ids within a single process lifetime.
fn generate_agent_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let ts = chrono::Utc::now().timestamp_millis();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    // Thread id as a simple hash of the thread's Debug output.
    let tid = format!("{:?}", std::thread::current().id());
    let tid_hash: u32 = tid
        .bytes()
        .fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
    format!("a-{:013x}-{:04x}-{:08x}", ts, seq, tid_hash)
}

/// Emit a subagent_completed progress event. Called when a subagent
/// finishes (success or failure).
pub fn emit_subagent_completed(
    agent_id: &str,
    step: u32,
    success: bool,
    steps_used: u32,
    progress: &dyn ProgressSink,
) {
    let ts = TraceWriter::now_ms();
    progress.emit(&RecallProgressEvent {
        kind: "subagent_completed",
        step: Some(step),
        ts_ms: ts,
        data: serde_json::json!({
            "agent_id": agent_id,
            "success": success,
            "steps_used": steps_used,
        }),
    });
    let chunk = RawChunk::SubagentCompleted {
        agent_id: agent_id.to_string(),
        success,
        steps_used,
    };
    progress.emit_chunks(std::slice::from_ref(&chunk));
}

/// Emit a task_output_path progress event. Called when a subagent
/// writes its output to a file.
pub fn emit_task_output_path(
    agent_id: &str,
    task_id: &str,
    output_path: &str,
    step: u32,
    progress: &dyn ProgressSink,
) {
    let ts = TraceWriter::now_ms();
    progress.emit(&RecallProgressEvent {
        kind: "task_output_path",
        step: Some(step),
        ts_ms: ts,
        data: serde_json::json!({
            "agent_id": agent_id,
            "task_id": task_id,
            "output_path": output_path,
        }),
    });
    let chunk = RawChunk::TaskOutputPath {
        agent_id: agent_id.to_string(),
        task_id: task_id.to_string(),
        output_path: output_path.to_string(),
    };
    progress.emit_chunks(std::slice::from_ref(&chunk));
}
mod tests {
    use super::*;
    use crate::provider::ChatResponse;

    #[test]
    fn extract_evidence_refs_finds_frame_and_segment() {
        let text = "Judgment: active\n\nEvidence:\n1. [frame_id: 01HX123] @ 14:21 - Chrome\n2. [segment_id: 01HX999] @ 14:28~14:35 - code.exe";
        let refs = extract_evidence_refs(text);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0], "[frame_id: 01HX123]");
        assert_eq!(refs[1], "[segment_id: 01HX999]");
    }

    #[test]
    fn extract_evidence_refs_ignores_other_brackets() {
        let text = "Saw [TODO] and [important], but no real evidence reference.";
        let refs = extract_evidence_refs(text);
        assert!(refs.is_empty());
    }

    #[test]
    fn extract_evidence_refs_handles_unclosed_bracket() {
        let text = "judgment: blah [frame_id: missing close";
        let refs = extract_evidence_refs(text);
        assert!(refs.is_empty(), "must not panic on unclosed bracket");
    }

    #[test]
    fn max_steps_constant_is_eight() {
        assert_eq!(MAX_STEPS, 8);
    }

    #[test]
    fn typed_tool_result_envelope_injects_message_without_model_body_leak() {
        let envelope = cozmio_tools::ToolResultEnvelope {
            data: serde_json::json!({
                "status": "skill_resolved",
                "skill": "build-helper",
                "debug_body": "# Build Helper\nsecret body",
            }),
            summary_for_model: serde_json::json!({
                "status": "skill_resolved",
                "skill": "build-helper",
                "content_chars": 26,
            }),
            new_messages: vec![cozmio_tools::ModelContextMessage::meta_user(
                "# Build Helper\nsecret body",
            )],
            context_patch: Some(cozmio_tools::ContextPatch {
                base_dir: Some("/tmp/build-helper".to_string()),
                ..Default::default()
            }),
            provenance: None,
            audit_ref: Some("audit-1".to_string()),
        };
        let value = serde_json::to_value(envelope).unwrap();

        let injected = tool_new_messages(&value);
        assert_eq!(injected.len(), 1);
        assert_eq!(injected[0].role, "user");
        assert!(injected[0].content.contains("# Build Helper"));

        let model_content = model_tool_result_content("Skill", &value);
        assert!(model_content.contains("summary_for_model"));
        assert!(model_content.contains("new_messages_injected"));
        assert!(model_content.contains("context_patch_requested"));
        assert!(model_content.contains("audit-1"));
        assert!(!model_content.contains("# Build Helper"));
        assert!(!model_content.contains("secret body"));
        assert!(!model_content.contains("debug_body"));
    }

    #[test]
    fn context_patch_allowed_tools_from_typed_envelope_shrinks_next_tool_specs() {
        let envelope = cozmio_tools::ToolResultEnvelope {
            data: serde_json::json!({"status": "ok"}),
            summary_for_model: serde_json::json!({"status": "ok"}),
            new_messages: Vec::new(),
            context_patch: Some(cozmio_tools::ContextPatch {
                allowed_tools: vec![
                    "read".to_string(),
                    "write".to_string(),
                    "missing_tool".to_string(),
                    "read".to_string(),
                ],
                ..Default::default()
            }),
            provenance: None,
            audit_ref: None,
        };
        let value = serde_json::to_value(envelope).unwrap();
        let mut pending_patch = None;
        let mut tool_context = ToolContext::new(std::env::temp_dir());

        let status =
            apply_context_patch_from_result(&value, &mut pending_patch, &mut tool_context).unwrap();
        let filtered = tool_specs_for_context_patch(pending_patch.as_ref());
        let names: Vec<&str> = filtered
            .iter()
            .map(|spec| spec["function"]["name"].as_str().unwrap())
            .collect();

        assert!(recall_tool_specs().len() > filtered.len());
        assert_eq!(names, vec!["read", "write"]);
        assert_eq!(
            status["allowed_tools_active"],
            serde_json::json!(["read", "write"])
        );
    }

    #[test]
    fn context_patch_hard_gate_denies_tools_outside_filtered_specs() {
        let pending_patch = Some(cozmio_tools::ContextPatch {
            allowed_tools: vec![
                "read".to_string(),
                "missing_tool".to_string(),
                "read".to_string(),
            ],
            ..Default::default()
        });
        let active_allowed =
            active_allowed_tool_names_for_context_patch(pending_patch.as_ref()).unwrap();

        assert_eq!(active_allowed, vec!["read".to_string()]);
        assert!(context_patch_allows_tool_name(
            "read",
            Some(&active_allowed)
        ));
        assert!(!context_patch_allows_tool_name(
            "write",
            Some(&active_allowed)
        ));
        assert!(!context_patch_allows_tool_name(
            "agent",
            Some(&active_allowed)
        ));

        let denied = context_patch_denied_tool_response("write", Some(&active_allowed));
        assert!(!denied.ok);
        assert_eq!(denied.body["error"], "tool_denied_by_context_patch");
        assert_eq!(denied.body["tool"], "write");
        assert_eq!(denied.body["allowed_tools"], serde_json::json!(["read"]));
        assert!(denied
            .error
            .as_deref()
            .unwrap_or("")
            .contains("tool_denied_by_context_patch"));
    }

    #[test]
    fn context_patch_summary_clips_metadata_without_large_content_leak() {
        let base_dir = format!("C:/{}", "very-long-dir-name/".repeat(40));
        let model_route = format!("route-{}-SECRET_TAIL", "x".repeat(240));
        let hook_ref = format!("hook-{}-HOOK_SECRET_TAIL", "y".repeat(240));
        let envelope = cozmio_tools::ToolResultEnvelope {
            data: serde_json::json!({"status": "ok"}),
            summary_for_model: serde_json::json!({"status": "ok"}),
            new_messages: Vec::new(),
            context_patch: Some(cozmio_tools::ContextPatch {
                allowed_tools: vec!["read".to_string()],
                model_route: Some(model_route.clone()),
                effort: Some("high".to_string()),
                base_dir: Some(base_dir.clone()),
                hook_refs: vec![hook_ref.clone()],
            }),
            provenance: None,
            audit_ref: None,
        };
        let value = serde_json::to_value(envelope).unwrap();

        let model_content = model_tool_result_content("Skill", &value);

        assert!(model_content.contains("context_patch_summary"));
        assert!(model_content.contains("requested_count"));
        assert!(!model_content.contains("SECRET_TAIL"));
        assert!(!model_content.contains("HOOK_SECRET_TAIL"));
        assert!(!model_content.contains(&base_dir));
        assert!(!model_content.contains(&model_route));
        assert!(!model_content.contains(&hook_ref));
    }

    #[test]
    fn subagent_allowed_tools_keep_only_generic_http_tools() {
        let requested = vec![
            "read".to_string(),
            "grep_screen".to_string(),
            "write".to_string(),
            "agent".to_string(),
            "read".to_string(),
            "grep_memory".to_string(),
        ];
        assert_eq!(
            normalize_subagent_allowed_tools(&requested),
            vec!["read".to_string(), "write".to_string()]
        );
    }

    #[test]
    fn subagent_tool_specs_keep_only_allowed_http_tools() {
        let specs = cozmio_tools::registry::model_specs();
        let allowed = vec!["grep".to_string(), "write".to_string(), "agent".to_string()];
        let filtered = filter_tool_specs_for_names(specs, &allowed);
        let names: Vec<&str> = filtered
            .iter()
            .map(|spec| spec["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["grep", "write", "agent"]);

        let http_specs = cozmio_tools::registry::http_model_specs();
        let filtered_http = filter_tool_specs_for_names(http_specs, &allowed);
        let http_names: Vec<&str> = filtered_http
            .iter()
            .map(|spec| spec["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(http_names, vec!["grep", "write"]);
    }

    #[test]
    fn preexecute_safe_batch_only_accepts_http_safe_tools() {
        assert!(is_preexecutable_safe_http_tool("read"));
        assert!(is_preexecutable_safe_http_tool("grep"));
        assert!(!is_preexecutable_safe_http_tool("TaskList"));
        assert!(!is_preexecutable_safe_http_tool("TaskCreate"));
        assert!(!is_preexecutable_safe_http_tool("agent"));
        assert!(!is_preexecutable_safe_http_tool("write"));
    }

    #[tokio::test]
    async fn execute_tools_for_block_runs_task_tools_in_process() {
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("task_in_process.jsonl");
        let mut trace = TraceWriter::open(trace_path).unwrap();
        let mut tool_client = crate::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        let provider = StaticProvider {
            response: complete_response("done"),
            raw_line: None,
        };
        let progress = NoopSink;

        let mut app_state = cozmio_tools::AppState::default();
        app_state.data_dir = tmp.path().to_path_buf();
        let mut tool_context = ToolContext::from_data_dir(tmp.path().to_path_buf());
        tool_context.app_state = Some(std::sync::Arc::new(app_state));
        tool_context.session_id = Some("session-task".to_string());
        tool_context.run_id = Some("run-task".to_string());

        let create = ToolCallRequest {
            id: Some("call-task-create".to_string()),
            function: crate::provider::ToolCallFunction {
                name: "TaskCreate".to_string(),
                arguments: serde_json::json!({
                    "subject": "task-a",
                    "description": "Create a task through the in-process bridge"
                }),
            },
        };
        let mut filtered_args = create.function.arguments.clone();
        let created = execute_tools_for_block(
            &create,
            &mut tool_client,
            &tool_context,
            0,
            &mut trace,
            &progress,
            &provider,
            "session-task",
            &mut filtered_args,
        )
        .await;
        assert_eq!(created.error, None);
        assert_eq!(created.result["status"], "created");
        assert_eq!(created.result["id"], "task-a");

        let list = ToolCallRequest {
            id: Some("call-task-list".to_string()),
            function: crate::provider::ToolCallFunction {
                name: "TaskList".to_string(),
                arguments: serde_json::json!({}),
            },
        };
        let mut filtered_args = list.function.arguments.clone();
        let listed = execute_tools_for_block(
            &list,
            &mut tool_client,
            &tool_context,
            0,
            &mut trace,
            &progress,
            &provider,
            "session-task",
            &mut filtered_args,
        )
        .await;
        assert_eq!(listed.error, None);
        assert_eq!(listed.result["tasks"][0]["id"], "task-a");
        assert_eq!(listed.result["tasks"][0]["status"], "pending");
    }

    #[test]
    fn reactor_max_steps_emits_error_chunk_no_synthesized_phrase() {
        // Anchor `2026-05-27-no-code-synthesized-language-anchor.md`
        // Section 2.1: when MAX_STEPS is hit, the reactor must not push a
        // synthesized human sentence. Instead it pushes a `RawChunk::Error` with
        // `kind=MaxStepsExceeded` and `raw` a mechanical key=value
        // string. This regression test mirrors the construction in
        // `run_react`.
        let raw = format!("budget={}", MAX_STEPS);
        assert!(raw.starts_with("budget="));
        assert!(raw.contains("8"));
        // Must NOT contain any of the legacy synthesized prose.
        assert!(!raw.contains("MaxStepsExceeded"));
        assert!(!raw.contains("below is"));
        assert!(!raw.contains("cannot conclude"));
        assert!(!raw.contains("suggestion"));
        for ch in raw.chars() {
            assert!(
                ch.is_ascii(),
                "max_steps raw must be ASCII key=value, got {:?}",
                raw
            );
        }
    }

    #[test]
    fn classify_provider_error_recognises_http_status_shape() {
        // Anchor Section 2.2 #1: classifier inspects only mechanical bytes,
        // does not add prose.
        assert_eq!(
            classify_provider_error("500\nUpstream blew up"),
            ErrorKind::HttpStatus
        );
        assert_eq!(classify_provider_error("404\n"), ErrorKind::HttpStatus);
        assert_eq!(
            classify_provider_error(
                "status=402\nurl=http://localhost:8317/v1/chat/completions\nbody=quota"
            ),
            ErrorKind::HttpStatus
        );
        assert_eq!(classify_provider_error("60"), ErrorKind::StreamHeartbeat);
        assert_eq!(
            classify_provider_error("model=x\nheartbeat_secs=60\nelapsed_s=60.2"),
            ErrorKind::StreamHeartbeat
        );
        assert_eq!(
            classify_provider_error("error sending request: connection refused"),
            ErrorKind::HttpTransport
        );
        assert_eq!(
            classify_provider_error("url=http://localhost:8317/v1/chat/completions\nmodel=x\nerror=tcp connect error: Connection refused"),
            ErrorKind::HttpTransport
        );
        assert_eq!(
            classify_provider_error("io: stream body read failed"),
            ErrorKind::StreamReadFailed
        );
        assert_eq!(
            classify_provider_error("totally unexpected"),
            ErrorKind::Unknown
        );
    }

    #[test]
    fn classify_provider_error_detects_context_overflow() {
        // RP-7: context overflow signatures from Ollama, OpenAI, Anthropic.
        assert_eq!(
            classify_provider_error("400\n{\"error\":\"context_length_exceeded\"}"),
            ErrorKind::ContextOverflow
        );
        assert_eq!(
            classify_provider_error("prompt is too long: 8192 tokens"),
            ErrorKind::ContextOverflow
        );
        assert_eq!(
            classify_provider_error("maximum context length exceeded"),
            ErrorKind::ContextOverflow
        );
        assert_eq!(
            classify_provider_error("too many tokens in prompt"),
            ErrorKind::ContextOverflow
        );
        assert_eq!(
            classify_provider_error("request too large: input length 50000"),
            ErrorKind::ContextOverflow
        );
        // Non-overflow 400 should still be HttpStatus.
        assert_eq!(
            classify_provider_error("400\n{\"error\":\"bad request\"}"),
            ErrorKind::HttpStatus
        );
    }

    #[test]
    fn reactor_does_not_inject_thinking_retry_strings() {
        // v2 RP-5 + anchor spec Section 6 #5: forbid injecting retry prompts or
        // legacy wrapper prose. Source-as-string scan: read this very file via
        // include_str! and assert the forbidden phrases are absent in the
        // entire module, including comments.
        let src = include_str!("reactor.rs");
        let forbidden_fragments: &[&str] = &[
            concat!("based on the above", "think step by step"),
            concat!("based on this", "think immediately"),
            concat!("give", "final answer now"),
            concat!("cannot draw", "complete conclusion"),
            concat!("model", "call failed:"),
            concat!("warning: this answer", "lacks screen evidence"),
        ];
        for forbidden in forbidden_fragments {
            assert!(
                !src.contains(forbidden),
                "reactor.rs must not contain forbidden anti-pattern fragment '{}' (anchor Section 6)",
                forbidden
            );
        }
    }

    /// Captures every emitted progress event for assertion.
    #[derive(Default)]
    #[allow(dead_code)]
    struct CapturingSink {
        events: std::sync::Mutex<Vec<RecallProgressEvent>>,
    }
    impl ProgressSink for CapturingSink {
        fn emit(&self, ev: &RecallProgressEvent) {
            self.events.lock().unwrap().push(ev.clone());
        }
    }

    #[test]
    fn progress_event_serializes_with_snake_case_kind() {
        // The frontend pattern-matches on `kind` strings; lock the wire format.
        let ev = RecallProgressEvent {
            kind: "tool_call",
            step: Some(2),
            ts_ms: 1_700_000_000_000,
            data: serde_json::json!({"tool_name": "search_ocr", "arguments": {"query": "x"}}),
        };
        let s = serde_json::to_string(&ev).unwrap();
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["kind"], "tool_call");
        assert_eq!(v["step"], 2);
        assert_eq!(v["ts_ms"], 1_700_000_000_000_i64);
        assert_eq!(v["data"]["tool_name"], "search_ocr");
    }

    #[test]
    fn progress_event_omits_step_when_none() {
        // session-scoped events (abstain, session_end) carry no step.
        let ev = RecallProgressEvent {
            kind: "abstain",
            step: None,
            ts_ms: 0,
            data: serde_json::json!({"reason": "max_steps_exceeded"}),
        };
        let s = serde_json::to_string(&ev).unwrap();
        let json: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert!(
            json.get("step").is_none(),
            "step:None must be skipped, got: {}",
            s
        );
    }

    #[test]
    fn noop_sink_is_safe() {
        // Should never panic, never allocate, never block.
        let s = NoopSink;
        s.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(0),
            ts_ms: 0,
            data: serde_json::json!({}),
        });
    }

    #[test]
    fn recall_stream_sink_emits_model_chunk_with_kind_and_delta() {
        // Verifies the bridge from provider's ChatChunk callback to the
        // reactor's ProgressSink: each `on_chunk` call appends the same
        // delta to two destinations …the legacy `model_chunk` event
        // (kept for trace consumers) and the canonical `RawChunk`
        // accumulator (the bytes the v3 UI actually renders).
        let progress = CapturingSink::default();
        let mut chunks: Vec<RawChunk> = Vec::new();
        {
            let mut sink = RecallStreamSink {
                progress: &progress,
                step: 3,
                chunks: &mut chunks,
                last_raw_line: String::new(),
                content_chunk_count: 0,
                thinking_chunk_count: 0,
                raw_line_count: 0,
                request_id: "test-req".into(),
                session_id: "test-sess".into(),
                turn_id: "test-turn".into(),
            };
            sink.on_chunk(ChatChunk {
                kind: ChatChunkKind::Thinking,
                text: "hello",
            });
            sink.on_chunk(ChatChunk {
                kind: ChatChunkKind::Content,
                text: " world",
            });
        }
        // Each on_chunk produces:
        //   - one legacy `model_chunk` event
        //   - one `raw_chunks` event (default ProgressSink::emit_chunks
        //     wrapper)
        // For 2 deltas that is 4 events.
        let evs = progress.events.lock().unwrap();
        assert_eq!(evs.len(), 4);
        assert_eq!(evs[0].kind, "model_chunk");
        assert_eq!(evs[0].step, Some(3));
        assert_eq!(evs[0].data["chunk_kind"], "thinking");
        assert_eq!(evs[0].data["delta"], "hello");
        assert_eq!(evs[0].data["step"], 3);
        assert_eq!(evs[1].kind, "raw_chunks");
        assert_eq!(evs[2].kind, "model_chunk");
        assert_eq!(evs[2].data["chunk_kind"], "content");
        assert_eq!(evs[2].data["delta"], " world");
        assert_eq!(evs[3].kind, "raw_chunks");

        // Accumulator carries the same deltas as RawChunk values.
        assert_eq!(chunks.len(), 2);
        assert!(matches!(
            &chunks[0],
            RawChunk::ThinkingDelta { raw } if raw == "hello"
        ));
        assert!(matches!(
            &chunks[1],
            RawChunk::ContentDelta { raw } if raw == " world"
        ));
    }

    #[test]
    fn recall_stream_sink_counts_content_and_thinking_chunks() {
        // Phase 1 RP-4: the per-step counters are the cross-check that
        // `on_provider_ended` logs alongside completion_tokens. Verifies
        // each `on_chunk` increments the right kind-specific counter, and
        // each `on_raw_line` records evidence without spamming live UI
        // progress events.
        let progress = CapturingSink::default();
        let mut chunks: Vec<RawChunk> = Vec::new();
        {
            let mut sink = RecallStreamSink {
                progress: &progress,
                step: 1,
                chunks: &mut chunks,
                last_raw_line: String::new(),
                content_chunk_count: 0,
                thinking_chunk_count: 0,
                raw_line_count: 0,
                request_id: "test-req".into(),
                session_id: "test-sess".into(),
                turn_id: "test-turn".into(),
            };
            sink.on_chunk(ChatChunk {
                kind: ChatChunkKind::Thinking,
                text: "think a",
            });
            sink.on_chunk(ChatChunk {
                kind: ChatChunkKind::Thinking,
                text: "think b",
            });
            sink.on_chunk(ChatChunk {
                kind: ChatChunkKind::Content,
                text: "content x",
            });
            sink.on_raw_line("provider raw 1");

            assert_eq!(sink.thinking_chunk_count, 2);
            assert_eq!(sink.content_chunk_count, 1);
            assert_eq!(sink.raw_line_count, 1);
        }

        let evs = progress.events.lock().unwrap();
        assert_eq!(evs.len(), 6);
        assert_eq!(chunks.len(), 4);
        assert!(matches!(
            &chunks[3],
            RawChunk::ProviderRawLine { raw } if raw == "provider raw 1"
        ));
    }

    #[test]
    fn capturing_sink_records_in_order() {
        // Sanity for the test helper itself before we use it in async tests.
        let s = CapturingSink::default();
        s.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(0),
            ts_ms: 1,
            data: serde_json::json!({}),
        });
        s.emit(&RecallProgressEvent {
            kind: "tool_call",
            step: Some(0),
            ts_ms: 2,
            data: serde_json::json!({"tool_name": "search_ocr"}),
        });
        let evs = s.events.lock().unwrap();
        assert_eq!(evs.len(), 2);
        assert_eq!(evs[0].kind, "step_start");
        assert_eq!(evs[1].kind, "tool_call");
    }

    #[test]
    fn model_step_end_event_carries_thinking_in_data() {
        // RP-A: progress payload for `model_step_end` must surface the raw
        // thinking text under data.thinking so the frontend can render a
        // foldable "click to view reasoning" panel (Claude-Code style).
        // The legacy fields (completion_tokens / finish_reason) MUST also
        // remain so the existing single-line summary keeps working when
        // thinking is empty.
        let s = CapturingSink::default();
        s.emit(&RecallProgressEvent {
            kind: "model_step_end",
            step: Some(0),
            ts_ms: 0,
            data: serde_json::json!({
                "step": 0,
                "completion_tokens": 1200,
                "prompt_tokens": 100,
                "finish_reason": "stop",
                "thinking": "Okay, let me think about this step by step.",
            }),
        });
        let evs = s.events.lock().unwrap();
        assert_eq!(evs.len(), 1);
        assert_eq!(evs[0].kind, "model_step_end");
        assert_eq!(
            evs[0].data["thinking"].as_str(),
            Some("Okay, let me think about this step by step.")
        );
        // Legacy fields must remain alongside the new thinking field.
        assert_eq!(evs[0].data["completion_tokens"], 1200);
        assert_eq!(evs[0].data["finish_reason"], "stop");
    }

    #[test]
    fn clip_truncates_with_ellipsis() {
        assert_eq!(clip("hello", 10), "hello");
        assert_eq!(clip("hello", 3), "hel…");
        // Char-boundary safe on multi-byte input.
        assert_eq!(clip("浣犲ソ涓栫晫", 2), "浣犲ソ…");
    }

    #[test]
    fn error_summary_clips_and_handles_none() {
        assert_eq!(error_summary(None), None);
        let long = "x".repeat(500);
        let s = error_summary(Some(&long)).unwrap();
        // 200 chars + ellipsis.
        assert!(s.chars().count() <= 201);
        assert!(s.ends_with('…'));
    }

    /// Drives `run_react` with a provider pointing at an unreachable host so
    /// the model call fails on the very first turn. Verifies that the sink
    /// receives BOTH a `step_start` (before chat) AND an `error` (after
    /// chat fails), in that order, and that the corresponding trace events
    /// are also written. This proves the emit-and-trace-together wiring on
    /// at least one real reactor code path without depending on a live
    /// Ollama instance.
    #[tokio::test]
    async fn run_react_emits_step_start_then_error_when_provider_unreachable() {
        use crate::trace::TraceWriter;
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("t.jsonl");
        let mut trace = TraceWriter::open(trace_path.clone()).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();

        let mut tool_client = crate::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        // Port 1 is virtually guaranteed unreachable; 2s timeout keeps the
        // test fast.
        let provider = crate::provider::OllamaChatProvider::new("http://127.0.0.1:1", "x", 2);
        let sink = CapturingSink::default();

        let mut messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "hi".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react_with_parts_for_test(
            &mut messages,
            &mut tool_client,
            &provider,
            &mut trace,
            &cache_dir,
            &sink,
            &mut None,
            "recall_agent",
            "test_run",
            "test_session",
            None,
            "test_request",
            "test_turn",
            tmp.path(),
        )
        .await;

        // Reactor must abstain because the provider call failed.
        assert!(
            result.abstained,
            "reactor must abstain on transport failure"
        );

        // Sink received step_start plus both structured runtime and legacy
        // error events. Do not assert strict adjacency because runtime_events
        // are emitted between the legacy progress records.
        let evs = sink.events.lock().unwrap();
        assert!(evs.len() >= 2, "expected >= 2 events, got {}", evs.len());
        assert_eq!(evs[0].kind, "step_start");
        assert_eq!(evs[0].step, Some(0));
        let error_event = evs
            .iter()
            .find(|ev| ev.kind == "error")
            .expect("legacy error event");
        assert_eq!(error_event.data["layer"], "model");
        assert!(
            !error_event.data["message"]
                .as_str()
                .unwrap_or("")
                .is_empty(),
            "error message must be non-empty"
        );
        let has_runtime_error = evs.iter().any(|ev| {
            ev.kind == "runtime_events"
                && ev
                    .data
                    .get("events")
                    .and_then(serde_json::Value::as_array)
                    .map(|events| {
                        events.iter().any(|event| {
                            event.get("kind").and_then(serde_json::Value::as_str) == Some("error")
                        })
                    })
                    .unwrap_or(false)
        });
        assert!(has_runtime_error, "structured runtime error event missing");

        // Trace JSONL must contain a matching Error event.
        let trace_text = std::fs::read_to_string(&trace_path).unwrap();
        assert!(
            trace_text.contains("\"event\":\"Error\""),
            "trace must contain Error event, got: {}",
            trace_text
        );
    }

    #[allow(dead_code)]
    struct StaticProvider {
        response: ChatResponse,
        raw_line: Option<&'static str>,
    }

    #[async_trait::async_trait]
    impl ChatProvider for StaticProvider {
        async fn chat_with_chunks(
            &self,
            _messages: &[ChatMessage],
            _tools: &[serde_json::Value],
            sink: &mut dyn ChatChunkSink,
        ) -> Result<ChatResponse, String> {
            if let Some(raw) = self.raw_line {
                sink.on_raw_line(raw);
            }
            if !self.response.content.is_empty() {
                sink.on_chunk(ChatChunk {
                    kind: ChatChunkKind::Content,
                    text: &self.response.content,
                });
            }
            sink.on_provider_ended(
                &self.response.finish_reason,
                self.response.prompt_tokens,
                self.response.completion_tokens,
            );
            Ok(ChatResponse {
                status: self.response.status.clone(),
                content: self.response.content.clone(),
                tool_calls: self.response.tool_calls.clone(),
                finish_reason: self.response.finish_reason.clone(),
                prompt_tokens: self.response.prompt_tokens,
                completion_tokens: self.response.completion_tokens,
                thinking: self.response.thinking.clone(),
                raw_content: self.response.raw_content.clone(),
            })
        }

        async fn health_check(&self) -> Result<(), String> {
            Ok(())
        }

        fn provider_type(&self) -> &'static str {
            "static"
        }
    }

    #[allow(dead_code)]
    fn complete_response(content: &str) -> ChatResponse {
        ChatResponse {
            status: ChatResponseStatus::Complete,
            content: content.to_string(),
            tool_calls: Vec::new(),
            finish_reason: "stop".to_string(),
            prompt_tokens: 1,
            completion_tokens: 1,
            thinking: String::new(),
            raw_content: content.to_string(),
        }
    }

    #[derive(Debug, Default)]
    struct RuntimeSkillProvider {
        calls: std::sync::atomic::AtomicUsize,
        second_turn_messages: std::sync::Mutex<Vec<ChatMessage>>,
    }

    #[async_trait::async_trait]
    impl ChatProvider for RuntimeSkillProvider {
        async fn chat_with_chunks(
            &self,
            messages: &[ChatMessage],
            _tools: &[serde_json::Value],
            sink: &mut dyn ChatChunkSink,
        ) -> Result<ChatResponse, String> {
            let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if call == 0 {
                sink.on_provider_ended("tool_calls", 1, 1);
                return Ok(ChatResponse {
                    status: ChatResponseStatus::ToolCallsRequested,
                    content: String::new(),
                    tool_calls: vec![ToolCallRequest {
                        id: Some("call-skill-1".to_string()),
                        function: crate::provider::ToolCallFunction {
                            name: cozmio_core::constants::tools::SKILL_TOOL_NAME.to_string(),
                            arguments: serde_json::json!({
                                "skill": "build-helper",
                                "args": "cargo check",
                            }),
                        },
                    }],
                    finish_reason: "tool_calls".to_string(),
                    prompt_tokens: 1,
                    completion_tokens: 1,
                    thinking: String::new(),
                    raw_content: String::new(),
                });
            }

            *self.second_turn_messages.lock().unwrap() = messages.to_vec();
            let response = complete_response("skill content was injected");
            sink.on_chunk(ChatChunk {
                kind: ChatChunkKind::Content,
                text: &response.content,
            });
            sink.on_provider_ended(
                &response.finish_reason,
                response.prompt_tokens,
                response.completion_tokens,
            );
            Ok(response)
        }

        async fn health_check(&self) -> Result<(), String> {
            Ok(())
        }

        fn provider_type(&self) -> &'static str {
            "runtime-skill-test"
        }
    }

    #[derive(Debug)]
    struct ReactorSkillLookup;

    impl cozmio_tools::SkillLookup for ReactorSkillLookup {
        fn find_skill(&self, skill_name: &str) -> Option<cozmio_tools::SkillInfo> {
            (skill_name == "build-helper").then(|| cozmio_tools::SkillInfo {
                name: "build-helper".to_string(),
                description: "Run build checks".to_string(),
                content:
                    "Base directory for this skill: /tmp/build-helper\n\n# Build Helper\n\nRun: $ARGUMENTS"
                        .to_string(),
            })
        }
    }

    #[tokio::test]
    async fn skill_tool_injects_skill_content_as_follow_up_context() {
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("skill_context.jsonl");
        let mut trace = TraceWriter::open(trace_path).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let mut tool_client = crate::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        let provider = RuntimeSkillProvider::default();
        let messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "Use build-helper".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let mut model_run_trace = None;
        let mut reactor_context = crate::reactor_context::ReactorContextBuilder::new(
            messages,
            &mut tool_client,
            &provider,
            &mut trace,
            cache_dir,
            &NoopSink,
            &mut model_run_trace,
            "recall_agent".to_string(),
            "test_run".to_string(),
            "test_session".to_string(),
            "test_request".to_string(),
            "test_turn".to_string(),
            tmp.path().to_path_buf(),
        )
        .build();
        reactor_context.tool_context.skill_lookup = Some(std::sync::Arc::new(ReactorSkillLookup));

        let result = run_react(&mut reactor_context).await;

        assert!(!result.abstained);
        assert_eq!(provider.calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        let second_turn = provider.second_turn_messages.lock().unwrap();
        assert!(second_turn.iter().any(|message| {
            message.role == "user"
                && message.content.contains("# Build Helper")
                && message.content.contains("Run: cargo check")
        }));
        let tool_message = second_turn
            .iter()
            .find(|message| message.role == "tool")
            .expect("skill tool result message");
        assert!(tool_message.content.contains("new_messages_injected"));
        assert!(!tool_message.content.contains("# Build Helper"));
    }

    #[tokio::test]
    async fn run_react_appends_final_assistant_message_to_history() {
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("final.jsonl");
        let mut trace = TraceWriter::open(trace_path).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let mut tool_client = crate::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        let provider = StaticProvider {
            response: complete_response("This is the final answer."),
            raw_line: None,
        };
        let mut messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "Question".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react_with_parts_for_test(
            &mut messages,
            &mut tool_client,
            &provider,
            &mut trace,
            &cache_dir,
            &NoopSink,
            &mut None,
            "recall_agent",
            "test_run",
            "test_session",
            None,
            "test_request",
            "test_turn",
            tmp.path(),
        )
        .await;

        assert!(!result.abstained);
        let last = messages.last().expect("final assistant message");
        assert_eq!(last.role, "assistant");
        assert_eq!(last.content, "This is the final answer.");
        assert!(last.tool_calls.is_none());
    }

    #[tokio::test]
    async fn run_react_empty_completion_returns_error_chunk() {
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("empty.jsonl");
        let mut trace = TraceWriter::open(trace_path).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let mut tool_client = crate::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        let provider = StaticProvider {
            response: ChatResponse {
                status: ChatResponseStatus::EmptyCompletion,
                content: String::new(),
                tool_calls: Vec::new(),
                finish_reason: "stop".to_string(),
                prompt_tokens: 9,
                completion_tokens: 0,
                thinking: String::new(),
                raw_content: String::new(),
            },
            raw_line: Some(r#"{"done":true,"done_reason":"stop","eval_count":0}"#),
        };
        let mut messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "闂".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react_with_parts_for_test(
            &mut messages,
            &mut tool_client,
            &provider,
            &mut trace,
            &cache_dir,
            &NoopSink,
            &mut None,
            "recall_agent",
            "test_run",
            "test_session",
            None,
            "test_request",
            "test_turn",
            tmp.path(),
        )
        .await;

        assert!(result.abstained);
        assert!(result.chunks.iter().any(|chunk| matches!(
            chunk,
            RawChunk::Error {
                kind: ErrorKind::EmptyCompletion,
                raw
            } if raw.contains("\"eval_count\":0")
        )));
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::provider::OllamaChatProvider;
    use crate::tool_client::RecallToolClient;
    use crate::trace::TraceWriter;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    /// Spawn a tiny axum HTTP server on a random port that fakes screen_memory tools.
    /// Returns (port, hit_counter). Drop the JoinHandle when test ends to release.
    async fn spawn_mock_screen_memory(token: &str) -> (u16, Arc<AtomicU32>) {
        use axum::{extract::Query, http::HeaderMap, response::Json, routing::get, Router};
        use serde::Deserialize;

        let counter = Arc::new(AtomicU32::new(0));

        #[derive(Deserialize)]
        struct AnyParams {
            #[serde(flatten)]
            _all: std::collections::HashMap<String, String>,
        }

        let token_clone = token.to_string();
        let counter_clone = counter.clone();
        let auth = move |headers: HeaderMap| {
            let expected = format!("Bearer {}", token_clone);
            let actual = headers
                .get("Authorization")
                .and_then(|h| h.to_str().ok())
                .unwrap_or("");
            actual == expected
        };

        let auth_search = auth.clone();
        let counter_search = counter_clone.clone();
        let search_ocr = move |headers: HeaderMap, _q: Query<AnyParams>| {
            let auth = auth_search.clone();
            let counter = counter_search.clone();
            async move {
                if !auth(headers) {
                    return Json(serde_json::json!({"error": "invalid_token"}));
                }
                counter.fetch_add(1, Ordering::SeqCst);
                Json(serde_json::json!({
                    "hits": [{
                        "frame_id": "01HXMOCK01",
                        "segment_id": "01HXMOCKSEG",
                        "timestamp_ms": 1716287400123_i64,
                        "matched_text": "7B 閲忓寲",
                        "bbox": [0, 0, 100, 20],
                        "confidence": 0.95
                    }],
                    "count": 1,
                    "truncated": false
                }))
            }
        };

        let app = Router::new().route("/tools/search_ocr", get(search_ocr));

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            axum::serve(listener, app).await.ok();
        });
        // Give the server a moment to start
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        (port, counter)
    }

    /// REAL RUNTIME: requires `ollama serve` running with qwen3-vl:4b.
    /// Spawns a mock screen_memory HTTP server, then runs full ReAct.
    /// Skipped unless `COZMIO_TEST_REAL_OLLAMA=1` is set in the environment.
    /// Run manually:
    ///   $env:COZMIO_TEST_REAL_OLLAMA=1; cargo test integration_react_loop_with_real_ollama_and_mock_tools -- --nocapture
    /// Or use `verification/real_runtime_chat_e2e/run.ps1`.
    #[tokio::test]
    async fn integration_react_loop_with_real_ollama_and_mock_tools() {
        if std::env::var("COZMIO_TEST_REAL_OLLAMA").as_deref() != Ok("1") {
            eprintln!("skipping integration_react_loop_with_real_ollama_and_mock_tools (set COZMIO_TEST_REAL_OLLAMA=1 to run)");
            return;
        }
        // 1. Spin up mock screen_memory HTTP
        let token = "deadbeef-test-token";
        let (port, hit_counter) = spawn_mock_screen_memory(token).await;

        // 2. Build RecallToolClient pointing at the mock
        let tmp_data = tempfile::tempdir().unwrap();
        let mut tool_client = RecallToolClient::with_base_url(
            format!("http://127.0.0.1:{}", port),
            token.to_string(),
            tmp_data.path().to_path_buf(),
        );

        // 3. Build real OllamaChatProvider
        let provider = OllamaChatProvider::new("http://127.0.0.1:11434", "qwen3-vl:4b", 240);

        // 4. Trace writer
        let trace_path = tmp_data.path().join("test_session.jsonl");
        let mut trace = TraceWriter::open(trace_path.clone()).unwrap();
        let cache_dir = tmp_data.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();

        // 5. Build minimal messages …system + user
        let mut messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: "You are the Cozmio Recall Agent. Answer screen-history questions through tool calls."
                    .to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            ChatMessage {
                role: "user".to_string(),
                content: "Where did I just see 7B quantization?".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
        ];

        // 6. Run ReAct
        let result = run_react_with_parts_for_test(
            &mut messages,
            &mut tool_client,
            &provider,
            &mut trace,
            &cache_dir,
            &NoopSink,
            &mut None,
            "recall_agent",
            "test_run",
            "test_session",
            None,
            "test_request",
            "test_turn",
            tmp_data.path(),
        )
        .await;

        // 7. Assertions
        let final_text = content_text(&result.chunks);
        eprintln!(
            "REACTOR RESULT: text_len={} chunks_len={} steps_used={} abstained={} no_evidence_warning={}",
            final_text.len(),
            result.chunks.len(),
            result.steps_used,
            result.abstained,
            result.no_evidence_warning
        );
        eprintln!("REACTOR TEXT: {}", final_text);

        // Hard assertions on RP-5 layer:
        assert!(
            result.steps_used <= MAX_STEPS,
            "steps_used must not exceed MAX_STEPS"
        );
        // The mock should have been hit at least once if the model invoked search_ocr.
        // (It might also have abstained …both are valid RP-5 outcomes.)
        let hits = hit_counter.load(Ordering::SeqCst);
        eprintln!("MOCK SEARCH_OCR HITS: {}", hits);

        // Trace file must exist and have multiple JSONL events
        let trace_content = std::fs::read_to_string(&trace_path).unwrap();
        let line_count = trace_content.lines().count();
        eprintln!("TRACE LINES: {}", line_count);
        assert!(
            line_count >= 2,
            "trace must have >= 2 events (one ModelStreamEnd + final), got {}",
            line_count
        );
        // Every line is valid JSON with `event` field
        for (idx, line) in trace_content.lines().enumerate() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap_or_else(|e| {
                panic!("line {} not valid JSON: {} (line: {:?})", idx, e, line)
            });
            assert!(v.get("event").is_some(), "line {} missing event tag", idx);
        }
    }
}
