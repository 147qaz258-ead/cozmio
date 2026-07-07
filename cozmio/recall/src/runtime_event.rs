//! Runtime event payload for recall agent progress tracking.
//!
//! Extends the existing `RecallProgressEvent` with structured runtime event
//! kinds that carry request_id, session_id, and turn_id for end-to-end tracing
//! from frontend to backend.

use serde::Serialize;

use crate::provider::ChatResponseStatus;
use crate::reactor::ProgressSink;
use crate::trace::TraceWriter;

/// Emit a `chat_response_status` runtime event.
pub fn emit_chat_response_status(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
    status: &ChatResponseStatus,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::ChatResponseStatus,
        step: Some(step),
        data: serde_json::json!({ "status": format!("{:?}", status).to_lowercase() }),
    }]);
}

/// Emit a `tool_call_started` runtime event.
pub fn emit_tool_started(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
    name: &str,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::ToolCallStarted,
        step: Some(step),
        data: serde_json::json!({ "tool_name": name }),
    }]);
}

/// Emit a `tool_call_returned` runtime event.
pub fn emit_tool_returned(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
    name: &str,
    ok: bool,
    elapsed_ms: u32,
    retry_count: u32,
    response_bytes: u64,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::ToolCallReturned,
        step: Some(step),
        data: serde_json::json!({
            "tool_name": name,
            "ok": ok,
            "elapsed_ms": elapsed_ms,
            "retry_count": retry_count,
            "response_bytes": response_bytes,
        }),
    }]);
}

/// Emit a `tool_result_injected` runtime event.
pub fn emit_tool_result_injected(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
    name: &str,
    response_bytes: u64,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::ToolResultInjected,
        step: Some(step),
        data: serde_json::json!({
            "tool_name": name,
            "response_bytes": response_bytes,
        }),
    }]);
}

/// Emit a `final_answer_started` runtime event.
pub fn emit_final_answer_started(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::FinalAnswerStarted,
        step: Some(step),
        data: serde_json::json!({}),
    }]);
}

/// Emit a `complete` runtime event.
pub fn emit_complete(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::Complete,
        step: Some(step),
        data: serde_json::json!({}),
    }]);
}

/// Emit a `length_limit_reached` runtime event.
pub fn emit_length_limit_reached(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::LengthLimitReached,
        step: Some(step),
        data: serde_json::json!({}),
    }]);
}

/// Emit an `empty_completion` runtime event.
pub fn emit_empty_completion(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::EmptyCompletion,
        step: Some(step),
        data: serde_json::json!({}),
    }]);
}

/// Emit a diagnostic when a `/name args` input reached the backend runtime
/// slash resolver but no skill context was injected.
pub fn emit_runtime_slash_unresolved(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    command_name: &str,
    args_chars: usize,
    reason: &str,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::RuntimeSlashUnresolved,
        step: None,
        data: serde_json::json!({
            "command_name": command_name,
            "args_chars": args_chars,
            "reason": reason,
        }),
    }]);
}

/// Emit a structured runtime `error` event.
pub fn emit_error(
    progress: &dyn ProgressSink,
    request_id: &str,
    session_id: &str,
    turn_id: &str,
    step: u32,
    layer: &str,
    message: &str,
) {
    progress.emit_runtime_events(&[RecallRuntimeEvent {
        request_id: request_id.to_string(),
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        ts_ms: TraceWriter::now_ms(),
        kind: RecallRuntimeEventKind::Error,
        step: Some(step),
        data: serde_json::json!({
            "layer": layer,
            "message": message,
        }),
    }]);
}

/// Structured runtime event payload with request/session/turn identifiers.
///
/// This is the canonical progress event shape that the frontend should
/// use for new consumers. The existing `RecallProgressEvent` remains for
/// backward compatibility with legacy `kind` string matching.
#[derive(Debug, Clone, Serialize)]
pub struct RecallRuntimeEvent {
    pub request_id: String,
    pub session_id: String,
    pub turn_id: String,
    pub ts_ms: i64,
    pub kind: RecallRuntimeEventKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
    pub data: serde_json::Value,
}

/// Discriminated runtime event kinds.
///
/// `rename_all = "snake_case"` matches the existing wire format convention
/// used by `RecallProgressEvent.kind` strings.
#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RecallRuntimeEventKind {
    TurnCreated,
    Queued,
    ModelSlotWaitStarted,
    ModelSlotAcquired,
    ModelSlotReleased,
    ProviderRequestStarted,
    ProviderRawLine,
    ThinkingDelta,
    ContentDelta,
    ProviderEnded,
    ChatResponseStatus,
    ToolCallStarted,
    ToolCallReturned,
    ToolResultInjected,
    FinalAnswerStarted,
    Complete,
    EmptyCompletion,
    LengthLimitReached,
    RuntimeSlashUnresolved,
    Error,
    CancelRequested,
    CancelObserved,
}
