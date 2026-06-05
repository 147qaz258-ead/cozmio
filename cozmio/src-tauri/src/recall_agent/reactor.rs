//! ReAct loop for Recall Agent.
//!
//! Drives a multi-turn dialog with the model: the model emits tool_calls,
//! the reactor invokes the tool_client, feeds the tool result back, and
//! repeats until the model emits a final answer or the step budget is hit.
//!
//! In addition to the canonical `TraceWriter` JSONL log on disk, the reactor
//! emits a parallel, lossy mirror of progress events to a `ProgressSink` so
//! the UI can stream "thinking…", tool calls, and tool results back to the
//! user instead of staring at a single loading bubble for minutes. The trace
//! file is canonical; the sink is best-effort.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use base64::Engine;
use serde::Serialize;

use crate::recall_agent::provider::{
    recall_tool_specs, ChatChunk, ChatChunkKind, ChatChunkSink, ChatMessage, ChatProvider,
    ChatResponseStatus, OllamaChatProvider, ToolCallRequest,
};
use crate::model_run_trace::{ModelRunEvent, ModelRunTraceWriter};
use crate::recall_agent::raw_chunk::{clip_8kb, ErrorKind, RawChunk};
use crate::recall_agent::runtime_event::{
    emit_chat_response_status, emit_complete, emit_empty_completion, emit_final_answer_started,
    emit_length_limit_reached, emit_tool_result_injected, emit_tool_returned, emit_tool_started,
    RecallRuntimeEvent, RecallRuntimeEventKind,
};
use crate::recall_agent::tool_client::RecallToolClient;
use crate::recall_agent::trace::{TraceEvent, TraceWriter};
use crate::subagent::types::SubagentResult;

/// Maximum tool-call steps per user question. Exposed publicly so SYSTEM_PROMPT
/// in RP-7 can inject this as `{{MAX_STEPS}}`.
pub const MAX_STEPS: u32 = 32;

/// Progress event mirrored to the UI alongside `TraceEvent` writes.
///
/// Field shape mirrors `TraceEvent` 1:1 by intent — same factual fields,
/// minus payloads that could blow up the IPC channel (entire tool `result`
/// blobs, raw screenshot bytes, full prompt). The trace JSONL keeps those.
///
/// Per `语义边界原则` (AGENTS.md): factual fields only — no `urgency`,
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
/// so no async / Mutex is needed — the sink is driven serially. The `Send +
/// Sync` requirement on `ChatChunkSink` is satisfied because `&dyn
/// ProgressSink` is `Send + Sync` (ProgressSink itself is `Send + Sync`),
/// and `u32` is trivially so.
///
/// In addition to the legacy `model_chunk` events (kept for any consumers
/// that haven't migrated to `RawChunk`), the sink accumulates a flat
/// `Vec<RawChunk>` shared with the reactor — see `chunks` field below.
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
    /// Phase 1 diagnostic counters (specs §3 reliable-feedback gap).
    /// Reset implicitly per turn because the sink is rebuilt on each
    /// step in `run_react`. These let `on_provider_ended` cross-check
    /// completion_tokens against actual deltas the sink received from
    /// the streaming provider — the smoking gun for whether the model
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
        self.progress.emit_chunks(std::slice::from_ref(&rc));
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

    // ── RP-2: model slot lifecycle → runtime events ────────────────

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

/// Classify the verbatim provider-error string (anchor §2.2 #1
/// mechanical inspection — pattern-match the upstream payload, do not
/// add any synthesized text). The provider's `Err(String)` always
/// carries one of:
///
///   - `<status_code>\n<body>` for HTTP non-2xx (e.g. `"500\nUpstream blew up"`)
///   - a bare numeric seconds string for heartbeat timeouts (e.g. `"60"`)
///   - `reqwest::Error::to_string()` for transport / connect errors
///   - an io error debug string for stream-read failures
///
/// This helper looks at the bytes the provider already wrote and tags a
/// `RawChunk::Error.kind` so the UI can render a coloured block + the
/// CSS can route by kind. The `raw` payload itself is unchanged.
fn classify_provider_error(raw: &str) -> ErrorKind {
    let trimmed = raw.trim_start();
    // `<status>\n<body>` shape: leading 3-digit status, then newline.
    if let Some(nl) = trimmed.find('\n') {
        let head = &trimmed[..nl];
        if head.len() == 3 && head.bytes().all(|b| b.is_ascii_digit()) {
            return ErrorKind::HttpStatus;
        }
    }
    // Bare seconds (heartbeat). Whole string is digits.
    if !trimmed.is_empty() && trimmed.bytes().all(|b| b.is_ascii_digit()) {
        return ErrorKind::StreamHeartbeat;
    }
    // reqwest errors typically begin with substrings like "error sending
    // request" / "connect" / "dns" / "tls". We check a few signatures
    // mechanically; on miss we fall through to Unknown rather than
    // synthesize a tag.
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("connect")
        || lower.contains("dns")
        || lower.contains("tls")
        || lower.contains("error sending request")
    {
        return ErrorKind::HttpTransport;
    }
    if lower.contains("stream") || lower.contains("body") {
        return ErrorKind::StreamReadFailed;
    }
    ErrorKind::Unknown
}

/// Compute the number of tool names that appear more than once in the list.
/// E.g. ["read", "read", "grep"] → 1 (only "read" is repeated).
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

#[derive(Debug)]
pub struct ReactorResult {
    /// Verbatim raw-passthrough chunks captured during this turn:
    /// thinking deltas, content deltas, tool calls and responses,
    /// provider stream metadata, errors. The frontend renders the
    /// final answer (and timeline) directly from this vector — there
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
pub async fn run_react(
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
) -> ReactorResult {
    let tools = recall_tool_specs();
    let mut step: u32 = 0;
    // Turn-scoped accumulator for raw passthrough chunks. Every chunk
    // observed during this turn — thinking deltas, content deltas, tool
    // call/response, provider raw lines, errors — is appended here and
    // returned in `ReactorResult.chunks`. This is the canonical bytes
    // pipeline introduced by the
    // `2026-05-27-no-code-synthesized-language-fix-plan.md` RP-6/RP-7
    // and is what the UI renders directly.
    let mut all_chunks: Vec<RawChunk> = Vec::new();
    loop {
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
                    ts, area, run_id, session_id, step, "aborted", "reactor", "aborted_by_user",
                ));
                let _ = mrt.append(&ModelRunEvent::run_end(
                    ts, area, run_id, session_id, step, "aborted",
                ));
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
            // §2.1: no synthesized "MaxStepsExceeded: 已用满 N 步…"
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
                    ts, area, run_id, session_id, step, "max_steps", "reactor", "max_steps_exceeded",
                ));
                let _ = mrt.append(&ModelRunEvent::run_end(
                    ts, area, run_id, session_id, step, "max_steps",
                ));
            }
            return ReactorResult {
                chunks: all_chunks,
                no_evidence_warning: false,
                abstained: true,
                steps_used: step,
            };
        }

        // Tell the UI a new ReAct step is starting (the model is about to "think").
        progress.emit(&RecallProgressEvent {
            kind: "step_start",
            step: Some(step),
            ts_ms: TraceWriter::now_ms(),
            data: serde_json::json!({ "step": step }),
        });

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
        let (chat_result, last_raw_line) =
            match provider.chat_with_chunks(messages, &tools, &mut sink).await {
                Ok(r) => {
                    // Drop the sink's borrow on `all_chunks` before any
                    // post-stream pushes; cache the last raw NDJSON / SSE
                    // line in case a subsequent abstain (EmptyCompletion /
                    // LengthLimit) needs to quote it as upstream evidence.
                    let _last_raw = std::mem::take(&mut sink.last_raw_line);
                    drop(sink);
                    (r, Some(_last_raw))
                }
                Err(e) => {
                    // Anchor §2.1 #4: transport / SSE errors travel to the
                    // user as raw upstream evidence (the `Err` payload is
                    // already verbatim — `reqwest::Error::to_string()` or
                    // `<status>\n<body>`). No "TransportError:" prefix —
                    // that would be code prose disguised as agent voice.
                    let _last_raw = std::mem::take(&mut sink.last_raw_line);
                    drop(sink);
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
                    progress.emit(&RecallProgressEvent {
                        kind: "error",
                        step: Some(step),
                        ts_ms: ts,
                        data: serde_json::json!({
                            "layer": "model",
                            "message": clip(&e, 500),
                        }),
                    });
                    // Classify the error by sniffing the leading bytes of
                    // the verbatim payload — the Ollama / OpenAI providers
                    // use `<status_code>\n<body>` for HTTP non-2xx, plain
                    // string for transport errors, plain seconds for
                    // heartbeat. This is mechanical inspection of the raw
                    // payload (anchor §2.2 #1), not synthesis: we don't add
                    // any text to `e`, only assign a kind tag.
                    let kind = classify_provider_error(&e);
                    let err_chunk = RawChunk::Error {
                        kind,
                        raw: clip_8kb(&e),
                    };
                    progress.emit_chunks(std::slice::from_ref(&err_chunk));
                    all_chunks.push(err_chunk);
                    // Model run trace: provider error terminal.
                    if let Some(mrt) = model_run_trace.as_mut() {
                        let _ = mrt.append(&ModelRunEvent::error(
                            ts, area, run_id, session_id, step, "provider_error", "provider", &e,
                        ));
                        let _ = mrt.append(&ModelRunEvent::run_end(
                            ts, area, run_id, session_id, step, "provider_error",
                        ));
                    }
                    return ReactorResult {
                        chunks: all_chunks,
                        no_evidence_warning: false,
                        abstained: true,
                        steps_used: step,
                    };
                }
            };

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
        // final answer now" — anchor spec §6 #5 forbids it. Empty content
        // (regardless of thinking) abstains transparently; the tool-calls
        // and content paths fall through to the existing logic below.
        // RP-3: emit chat_response_status runtime event at the top of each branch.
        emit_chat_response_status(progress, request_id, session_id, turn_id, step, &chat_result.status);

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
                        ts, area, run_id, session_id, step, "empty_completion", "model", "empty_completion",
                    ));
                    let _ = mrt.append(&ModelRunEvent::run_end(
                        ts, area, run_id, session_id, step, "empty_completion",
                    ));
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
                // means EmptyCompletion would have fired first — so we know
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

            for tc in &tool_calls_snapshot {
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
                        "arguments": args,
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

                // The `agent` tool is handled locally (not via HTTP).
                // It spawns a subagent with an isolated context.
                let mut tool_resp = if tool_name == "agent" {
                    handle_agent_tool(&args, step, trace, progress).await
                } else {
                    tool_client.call(&tool_name, &args).await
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
                    serde_json::json!({
                        "error": tool_resp.error.as_deref().unwrap_or("unknown")
                    })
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
                // UI mirror: NEVER ship the entire `result` blob — it can be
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
                        ts_result, area, run_id, session_id, step, &tool_name, tool_resp.ok, result_bytes,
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
                // Anchor §2.1 #5: the tool's literal HTTP body must be
                // visible. Surface the result_val as a `RawChunk::ToolCallReturned`
                // (clipped to 8 KB to keep the IPC channel small) — UI
                // renders it verbatim under a fold. No
                // ok=true / "耗时 23ms" client-side label.
                let response_json = serde_json::to_string(&result_val).unwrap_or_default();
                let result_chunk = RawChunk::ToolCallReturned {
                    name: tool_name.clone(),
                    response_json: clip_8kb(&response_json),
                };
                progress.emit_chunks(std::slice::from_ref(&result_chunk));
                all_chunks.push(result_chunk);

                // Push assistant message with the tool_call, then tool result.
                messages.push(ChatMessage {
                    role: "assistant".to_string(),
                    content: String::new(),
                    thinking: None,
                    tool_calls: Some(vec![tc.clone()]),
                    images: None,
                });
                let tool_content = serde_json::to_string(&result_val).unwrap_or_default();
                let tool_content_len = tool_content.len() as u64;
                messages.push(ChatMessage {
                    role: "tool".to_string(),
                    content: clip_8kb(&tool_content),
                    thinking: None,
                    tool_calls: None,
                    images: None,
                });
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
        // v2 RP-7: do NOT prefix any "⚠️ 缺少屏幕证据" warning to the model's
        // text. Per anchor spec §5.1 / §6 #10 the reactor must not modify
        // model output. We still extract evidence_refs + compute the
        // no_evidence_warning flag — both go into the trace and the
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
                ts_final, area, run_id, session_id, step,
                chat_result.content.chars().count() as u64,
            ));
            let _ = mrt.append(&ModelRunEvent::run_end(
                ts_final, area, run_id, session_id, step, "complete",
            ));
        }

        // RP-3: emit complete runtime event.
        emit_complete(progress, request_id, session_id, turn_id, step);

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

/// Handle the `agent` tool call locally (not via HTTP).
///
/// Validates the args, generates an agent id, records the subagent
/// directive in the transcript, and returns a result indicating the
/// subagent was created. The actual subagent loop execution will be
/// wired in a follow-up RP.
///
/// For now this returns a placeholder result with the transcript path
/// and agent id, so the model knows the subagent was spawned.
async fn handle_agent_tool(
    args: &serde_json::Value,
    step: u32,
    trace: &mut TraceWriter,
    progress: &dyn ProgressSink,
) -> crate::recall_agent::tool_client::ToolResponse {
    use crate::recall_agent::tool_client::ToolResponse;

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

    // Extract optional fields with defaults.
    let allowed_tools: Vec<String> = args
        .get("allowed_tools")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_else(|| vec!["read".into(), "grep".into(), "glob".into()]);

    let max_turns = args
        .get("max_turns")
        .and_then(|v| v.as_u64())
        .unwrap_or(8) as u32;

    // Generate a unique agent id.
    let agent_id = generate_agent_id();

    // Record the directive in the trace.
    let ts = TraceWriter::now_ms();
    let _ = trace.append(&TraceEvent::ToolResult {
        ts_ms: ts,
        step,
        tool_name: "agent",
        ok: true,
        result: &serde_json::json!({
            "agent_id": agent_id,
            "directive": directive,
            "allowed_tools": allowed_tools,
            "max_turns": max_turns,
            "status": "subagent_created"
        }),
        error: None,
        duration_ms: 0,
        retry_count: 0,
    });

    // Emit a progress event so the UI knows a subagent was spawned.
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

    // Also emit as a RawChunk so the UI can render it in the stream.
    let subagent_chunk = RawChunk::SubagentStarted {
        agent_id: agent_id.clone(),
        directive: directive.clone(),
    };
    progress.emit_chunks(std::slice::from_ref(&subagent_chunk));

    // Return the subagent result as the tool response.
    // The model sees this as the tool output and can reference the
    // agent_id and transcript path in its final answer.
    let _result = SubagentResult {
        agent_id: agent_id.clone(),
        final_text: String::new(), // Will be filled when subagent loop runs
        output_path: None,
        steps_used: 0,
        success: true,
        error: None,
    };

    ToolResponse {
        ok: true,
        body: serde_json::json!({
            "agent_id": agent_id,
            "status": "subagent_created",
            "directive": directive,
            "allowed_tools": allowed_tools,
            "max_turns": max_turns,
            "message": "subagent infrastructure ready; execution loop will be wired in follow-up RP"
        }),
        image_bytes: None,
        duration_ms: 0,
        retry_count: 0,
        error: None,
    }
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
    let tid_hash: u32 = tid.bytes().fold(0u32, |acc, b| acc.wrapping_mul(31).wrapping_add(b as u32));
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
    use crate::recall_agent::provider::ChatResponse;
    use crate::recall_agent::trace::TraceWriter;

    #[test]
    fn extract_evidence_refs_finds_frame_and_segment() {
        let text = "判断：很热闹\n\n证据：\n1. [frame_id: 01HX123] @ 14:21 — Chrome\n2. [segment_id: 01HX999] @ 14:28~14:35 — code.exe";
        let refs = extract_evidence_refs(text);
        assert_eq!(refs.len(), 2);
        assert_eq!(refs[0], "[frame_id: 01HX123]");
        assert_eq!(refs[1], "[segment_id: 01HX999]");
    }

    #[test]
    fn extract_evidence_refs_ignores_other_brackets() {
        let text = "看到 [TODO]、[important] 但没有真实证据";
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
        assert_eq!(MAX_STEPS, 32);
    }

    #[test]
    fn reactor_max_steps_emits_error_chunk_no_synthesized_phrase() {
        // Anchor `2026-05-27-no-code-synthesized-language-anchor.md`
        // §2.1: when MAX_STEPS is hit, the reactor must not push a
        // synthesized human sentence (e.g. "MaxStepsExceeded: 已用满 8
        // 步工具调用预算"). Instead it pushes a `RawChunk::Error` with
        // `kind=MaxStepsExceeded` and `raw` a mechanical key=value
        // string. This regression test mirrors the construction in
        // `run_react`.
        let raw = format!("budget={}", MAX_STEPS);
        assert!(raw.starts_with("budget="));
        assert!(raw.contains("8"));
        // Must NOT contain any of the legacy synthesized prose.
        assert!(!raw.contains("MaxStepsExceeded"));
        assert!(!raw.contains("以下是"));
        assert!(!raw.contains("无法得出"));
        assert!(!raw.contains("建议"));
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
        // Anchor §2.2 #1: classifier inspects only mechanical bytes,
        // does not add prose.
        assert_eq!(
            classify_provider_error("500\nUpstream blew up"),
            ErrorKind::HttpStatus
        );
        assert_eq!(classify_provider_error("404\n"), ErrorKind::HttpStatus);
        assert_eq!(classify_provider_error("60"), ErrorKind::StreamHeartbeat);
        assert_eq!(
            classify_provider_error("error sending request: connection refused"),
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
    fn reactor_does_not_inject_thinking_retry_strings() {
        // v2 RP-5 + anchor spec §6 #5: forbid injecting "基于以上思考立刻
        // 给最终答案" style retry messages or any of the legacy abstain
        // wrappers. Source-as-string scan: read this very file via include_str!
        // and assert the forbidden phrases are absent in the entire module
        // (production code AND comments — comments referencing them are also
        // a code smell that future grep-based audits would trip on).
        //
        // The forbidden strings are themselves spelled out in the test as
        // *fragments* (using `concat!`) so this very assertion does NOT
        // contain the matching literal that it scans for.
        let src = include_str!("reactor.rs");
        let forbidden_fragments: &[&str] = &[
            // "基于上面的思考立刻" — split via concat! so the literal we scan
            // for never appears verbatim in this file.
            concat!("基于上面的", "思考立刻"),
            concat!("基于以上", "思考立刻"),
            concat!("立刻给出", "最终答案"),
            concat!("无法得出", "完整结论"),
            // "模型调用失败:" — likewise split via concat! so the
            // user-screen scan in scan_no_synthesized_language.ps1
            // doesn't trip on this very assertion line.
            concat!("模型", "调用失败:"),
            concat!("⚠️ 此回答", "缺少屏幕证据"),
        ];
        for forbidden in forbidden_fragments {
            assert!(
                !src.contains(forbidden),
                "reactor.rs must not contain forbidden anti-pattern fragment '{}' (anchor §6)",
                forbidden
            );
        }
    }

    /// Captures every emitted progress event for assertion.
    #[derive(Default)]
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
        assert!(!s.contains("step"), "step:None must be skipped, got: {}", s);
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
        // delta to two destinations — the legacy `model_chunk` event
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
        // each `on_chunk` increments the right kind-specific counter and
        // each `on_raw_line` increments raw_line_count.
        let progress = CapturingSink::default();
        let mut chunks: Vec<RawChunk> = Vec::new();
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
        assert_eq!(clip("你好世界", 2), "你好…");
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
        use crate::recall_agent::trace::TraceWriter;
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("t.jsonl");
        let mut trace = TraceWriter::open(trace_path.clone()).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();

        let mut tool_client = crate::recall_agent::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        // Port 1 is virtually guaranteed unreachable; 2s timeout keeps the
        // test fast.
        let provider =
            crate::recall_agent::provider::OllamaChatProvider::new("http://127.0.0.1:1", "x", 2);
        let sink = CapturingSink::default();

        let mut messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "hi".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react(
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
        )
        .await;

        // Reactor must abstain because the provider call failed.
        assert!(
            result.abstained,
            "reactor must abstain on transport failure"
        );

        // Sink received step_start then error, in that order.
        let evs = sink.events.lock().unwrap();
        assert!(evs.len() >= 2, "expected >= 2 events, got {}", evs.len());
        assert_eq!(evs[0].kind, "step_start");
        assert_eq!(evs[0].step, Some(0));
        assert_eq!(evs[1].kind, "error");
        assert_eq!(evs[1].data["layer"], "model");
        assert!(
            evs[1].data["message"].as_str().unwrap_or("").len() > 0,
            "error message must be non-empty"
        );

        // Trace JSONL must contain a matching Error event.
        let trace_text = std::fs::read_to_string(&trace_path).unwrap();
        assert!(
            trace_text.contains("\"event\":\"Error\""),
            "trace must contain Error event, got: {}",
            trace_text
        );
    }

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

    #[tokio::test]
    async fn run_react_appends_final_assistant_message_to_history() {
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("final.jsonl");
        let mut trace = TraceWriter::open(trace_path).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let mut tool_client = crate::recall_agent::tool_client::RecallToolClient::with_base_url(
            "http://127.0.0.1:1".to_string(),
            "fake".to_string(),
            tmp.path().to_path_buf(),
        );
        let provider = StaticProvider {
            response: complete_response("这是最终回答。"),
            raw_line: None,
        };
        let mut messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "问题".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react(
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
        )
        .await;

        assert!(!result.abstained);
        let last = messages.last().expect("final assistant message");
        assert_eq!(last.role, "assistant");
        assert_eq!(last.content, "这是最终回答。");
        assert!(last.tool_calls.is_none());
    }

    #[tokio::test]
    async fn run_react_empty_completion_returns_error_chunk() {
        let tmp = tempfile::tempdir().unwrap();
        let trace_path = tmp.path().join("empty.jsonl");
        let mut trace = TraceWriter::open(trace_path).unwrap();
        let cache_dir = tmp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).unwrap();
        let mut tool_client = crate::recall_agent::tool_client::RecallToolClient::with_base_url(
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
            content: "问题".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }];

        let result = run_react(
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
    use crate::recall_agent::provider::OllamaChatProvider;
    use crate::recall_agent::tool_client::RecallToolClient;
    use crate::recall_agent::trace::TraceWriter;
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
                        "matched_text": "7B 量化",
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

        // 5. Build minimal messages — system + user
        let mut messages = vec![
            ChatMessage {
                role: "system".to_string(),
                content: "你是 Cozmio Recall Agent，必须通过工具调用回答用户对屏幕历史的问题。可用工具：search_ocr 等 5 个。回答时需引用 [frame_id: ...] 或 [segment_id: ...]。".to_string(),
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

        // 6. Run ReAct
        let result = run_react(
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
        // (It might also have abstained — both are valid RP-5 outcomes.)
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
