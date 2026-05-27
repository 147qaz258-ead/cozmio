use crate::claude_code_observer::{ClaudeCodeHookEvent, ClaudeCodeObserverStatus, TranscriptLine};
use crate::commands::{ExecutionSession, ProgressEvent};
use crate::trace_ledger::TraceEvent;
use crate::ui_state::RelayExecutionInfo;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SourceRef {
    pub source_type: String,
    pub locator: String,
    pub timestamp: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorCapability {
    pub name: String,
    pub available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ExecutorConnectionStatus {
    Unknown,
    NotConnected,
    Idle,
    Running,
    WaitingForPermission,
    Failed,
    Completed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorAdapterInfo {
    pub id: String,
    pub display_name: String,
    pub kind: String,
    pub capabilities: Vec<ExecutorCapability>,
    pub connection_status: ExecutorConnectionStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorSession {
    pub cozmio_session_id: String,
    pub executor_id: String,
    pub provider_session_id: String,
    pub trace_id: Option<String>,
    pub task_summary: Option<String>,
    pub status: String,
    pub started_at: Option<i64>,
    pub updated_at: Option<i64>,
    pub source_ref: Option<SourceRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ExecutorEvent {
    pub event_id: String,
    pub cozmio_session_id: String,
    pub executor_id: String,
    pub provider_session_id: String,
    pub trace_id: String,
    pub timestamp: i64,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub severity: String,
    pub raw_ref: Option<SourceRef>,
}

const ALLOWED_EVENT_KINDS: &[&str] = &[
    "session_started",
    "session_ended",
    "assistant_message",
    "tool_call",
    "tool_result",
    "stdout",
    "stderr",
    "file_changed",
    "permission_requested",
    "permission_denied",
    "artifact_created",
    "verification_started",
    "verification_result",
    "error",
];

const FORBIDDEN_EVENT_KIND_TERMS: &[&str] = &[
    "stuck",
    "wrong_direction",
    "high_value",
    "confused",
    "task_stage",
    "user_intent",
    "semantic",
];

pub fn validate_executor_event_kind(kind: &str) -> Result<(), String> {
    let normalized = kind.trim();
    let lower = normalized.to_ascii_lowercase();
    if FORBIDDEN_EVENT_KIND_TERMS
        .iter()
        .any(|term| lower.contains(term))
    {
        return Err(format!(
            "semantic executor event kind rejected: {normalized}"
        ));
    }
    if !ALLOWED_EVENT_KINDS.contains(&normalized) {
        return Err(format!("unsupported executor event kind: {normalized}"));
    }
    Ok(())
}

pub fn default_adapter_infos(
    relay_execution: Option<&RelayExecutionInfo>,
    claude_status: &ClaudeCodeObserverStatus,
) -> Vec<ExecutorAdapterInfo> {
    vec![
        ExecutorAdapterInfo {
            id: String::from("relay"),
            display_name: String::from("Relay"),
            kind: String::from("dispatch"),
            capabilities: vec![
                capability("dispatch_session", true),
                capability("interrupt_session", true),
                capability("stream_progress", true),
            ],
            connection_status: relay_connection_status(relay_execution),
        },
        ExecutorAdapterInfo {
            id: String::from("claude-code"),
            display_name: String::from("Claude Code"),
            kind: String::from("local_executor"),
            capabilities: vec![
                capability("hook_ingest", claude_status.connected),
                capability("transcript_ref", claude_status.last_event.is_some()),
                capability("tool_events", claude_status.connected),
            ],
            connection_status: claude_connection_status(claude_status),
        },
    ]
}

pub fn build_session_from_execution(session: &ExecutionSession) -> ExecutorSession {
    ExecutorSession {
        cozmio_session_id: session.session_id.clone(),
        executor_id: String::from("relay"),
        provider_session_id: session.session_id.clone(),
        trace_id: session.trace_id.clone(),
        task_summary: Some(session.task_summary.clone()),
        status: session_status_from_label(&session.status).to_string(),
        started_at: Some(session.started_at),
        updated_at: session.ended_at.or(Some(session.started_at)),
        source_ref: Some(SourceRef {
            source_type: String::from("action_log"),
            locator: format!("session_id={}", session.session_id),
            timestamp: Some(session.started_at),
        }),
    }
}

pub fn claude_sessions_from_status(status: &ClaudeCodeObserverStatus) -> Vec<ExecutorSession> {
    let mut by_session = std::collections::BTreeMap::<String, Vec<&ClaudeCodeHookEvent>>::new();
    for event in &status.event_history {
        by_session
            .entry(event.session_id.clone())
            .or_default()
            .push(event);
    }

    by_session
        .into_iter()
        .filter_map(|(session_id, mut events)| {
            events.sort_by(|a, b| a.received_at.cmp(&b.received_at));
            let first = events.first()?;
            let last = events.last()?;
            Some(ExecutorSession {
                cozmio_session_id: session_id.clone(),
                executor_id: String::from("claude-code"),
                provider_session_id: session_id,
                trace_id: Some(last.session_id.clone()),
                task_summary: Some(format!("Claude Code {}", last.hook_event_name)),
                status: claude_session_status_from_event(&last.hook_event_name).to_string(),
                started_at: Some(first.received_at),
                updated_at: Some(last.received_at),
                source_ref: Some(SourceRef {
                    source_type: String::from("hook_event"),
                    locator: last.transcript_path.clone(),
                    timestamp: Some(last.received_at),
                }),
            })
        })
        .collect()
}

pub fn events_for_session(
    session: Option<&ExecutionSession>,
    progress: &[ProgressEvent],
    trace_events: &[TraceEvent],
    claude_status: ClaudeCodeObserverStatus,
) -> Vec<ExecutorEvent> {
    let mut events = Vec::new();
    if let Some(session) = session {
        for (index, progress_event) in progress.iter().enumerate() {
            if let Ok(event) = relay_progress_to_event(session, progress_event, index) {
                events.push(event);
            }
        }
    }
    events.extend(
        trace_events
            .iter()
            .enumerate()
            .filter_map(|(index, event)| trace_event_to_executor_event(event, index)),
    );
    events.extend(
        crate::archive::legacy_executor_layer::executor_adapter::claude_status_to_events(
            &claude_status,
        ),
    );
    if let Some(session) = session {
        let session_id = session.session_id.as_str();
        let trace_id = session.trace_id.as_deref().unwrap_or("");
        events.retain(|event| {
            event.cozmio_session_id == session_id
                || event.provider_session_id == session_id
                || (!trace_id.is_empty()
                    && (event.trace_id == trace_id || event.provider_session_id == trace_id))
        });
    }
    events.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));
    events
}

pub fn claude_events_for_session(
    status: &ClaudeCodeObserverStatus,
    provider_session_id: &str,
) -> Vec<ExecutorEvent> {
    let mut events: Vec<ExecutorEvent> = status
        .event_history
        .iter()
        .enumerate()
        .filter(|(_, event)| event.session_id == provider_session_id)
        .filter_map(|(index, event)| {
            let (kind, _, _) = claude_hook_common_event_single(event, status);
            if validate_executor_event_kind(kind).is_err() {
                return None;
            }
            Some(claude_hook_event_to_executor_event(event, status, index))
        })
        .collect();

    let transcript_path = status
        .event_history
        .iter()
        .rev()
        .find(|event| event.session_id == provider_session_id)
        .map(|event| event.transcript_path.clone())
        .filter(|path| !path.trim().is_empty());

    if let Some(path) = transcript_path {
        if let Ok(lines) = crate::claude_code_observer::read_transcript_lines(&path, 200) {
            events.extend(transcript_lines_to_events(
                provider_session_id,
                &path,
                &lines,
            ));
        }
    }

    events.sort_by(|a, b| {
        a.timestamp
            .cmp(&b.timestamp)
            .then(a.event_id.cmp(&b.event_id))
    });
    events
}

pub fn transcript_lines_to_events(
    provider_session_id: &str,
    transcript_path: &str,
    lines: &[TranscriptLine],
) -> Vec<ExecutorEvent> {
    lines
        .iter()
        .filter_map(|line| {
            let (kind, title, body) =
                crate::claude_code_observer::transcript_line_to_executor_parts(
                    line,
                    provider_session_id,
                );
            if validate_executor_event_kind(&kind).is_err() {
                return None;
            }
            Some(ExecutorEvent {
                event_id: format!(
                    "claude-code:{provider_session_id}:transcript:{}",
                    line.line_number
                ),
                cozmio_session_id: provider_session_id.to_string(),
                executor_id: String::from("claude-code"),
                provider_session_id: provider_session_id.to_string(),
                trace_id: provider_session_id.to_string(),
                timestamp: line.timestamp.unwrap_or(line.line_number as i64),
                kind,
                title,
                body,
                severity: String::from("info"),
                raw_ref: Some(SourceRef {
                    source_type: String::from("transcript_jsonl"),
                    locator: format!("{transcript_path}:{}", line.line_number + 1),
                    timestamp: line.timestamp,
                }),
            })
        })
        .collect()
}

pub fn relay_progress_to_event(
    session: &ExecutionSession,
    progress: &ProgressEvent,
    index: usize,
) -> Result<ExecutorEvent, String> {
    let kind = match progress.event_type.as_str() {
        "dispatching" | "running" | "progress" => "stdout",
        "completed" => "session_ended",
        "failed" | "error" => "error",
        _ => "stdout",
    };
    validate_executor_event_kind(kind)?;
    Ok(ExecutorEvent {
        event_id: format!("relay:{}:progress:{index}", session.session_id),
        cozmio_session_id: session.session_id.clone(),
        executor_id: String::from("relay"),
        provider_session_id: session.session_id.clone(),
        trace_id: session.trace_id.clone().unwrap_or_default(),
        timestamp: progress.timestamp,
        kind: kind.to_string(),
        title: relay_event_title(kind),
        body: progress.message.clone(),
        severity: severity_from_label(&progress.status_label),
        raw_ref: Some(SourceRef {
            source_type: String::from("action_log"),
            locator: format!("session_id={}", session.session_id),
            timestamp: Some(progress.timestamp),
        }),
    })
}

pub fn trace_event_to_executor_event(event: &TraceEvent, index: usize) -> Option<ExecutorEvent> {
    let session_id = event.session_id.clone()?;
    let (executor_id, kind, title) = match event.event_kind.as_str() {
        "relay_dispatch" => ("relay", "session_started", "Relay dispatch"),
        "relay_progress" => ("relay", "stdout", "Relay progress"),
        "relay_result" => ("relay", "session_ended", "Relay result"),
        "relay_error" => ("relay", "error", "Relay error"),
        "claude_code_hook" => ("claude-code", "assistant_message", "Claude Code hook"),
        _ => return None,
    };
    validate_executor_event_kind(kind).ok()?;
    Some(ExecutorEvent {
        event_id: format!("trace:{}:{index}", event.timestamp),
        cozmio_session_id: session_id.clone(),
        executor_id: executor_id.to_string(),
        provider_session_id: session_id,
        trace_id: event.trace_id.clone().unwrap_or_default(),
        timestamp: event.timestamp,
        kind: kind.to_string(),
        title: title.to_string(),
        body: event.detail.clone().unwrap_or_default(),
        severity: if kind == "error" {
            String::from("error")
        } else {
            String::from("info")
        },
        raw_ref: Some(SourceRef {
            source_type: String::from("trace_event"),
            locator: format!("event_kind={}", event.event_kind),
            timestamp: Some(event.timestamp),
        }),
    })
}

pub fn claude_status_to_events(status: &ClaudeCodeObserverStatus) -> Vec<ExecutorEvent> {
    if status.event_history.is_empty() {
        return Vec::new();
    }
    status
        .event_history
        .iter()
        .enumerate()
        .filter_map(|(index, event)| {
            let (kind, _, _) = claude_hook_common_event_single(event, status);
            if validate_executor_event_kind(kind).is_err() {
                return None;
            }
            Some(claude_hook_event_to_executor_event(event, status, index))
        })
        .collect()
}

fn capability(name: &str, available: bool) -> ExecutorCapability {
    ExecutorCapability {
        name: name.to_string(),
        available,
    }
}

fn relay_connection_status(
    relay_execution: Option<&RelayExecutionInfo>,
) -> ExecutorConnectionStatus {
    relay_execution
        .map(|execution| status_from_label(&execution.relay_status))
        .unwrap_or(ExecutorConnectionStatus::Unknown)
}

fn claude_connection_status(status: &ClaudeCodeObserverStatus) -> ExecutorConnectionStatus {
    if status.error.is_some() {
        ExecutorConnectionStatus::Failed
    } else if status.connected {
        if let Some(last_event) = &status.last_event {
            match last_event.hook_event_name.as_str() {
                "Stop" | "SessionEnd" | "SubagentStop" | "TaskCompleted" => {
                    ExecutorConnectionStatus::Completed
                }
                "SessionStart" | "UserPromptSubmit" | "PreToolUse" | "PostToolUse" => {
                    ExecutorConnectionStatus::Running
                }
                _ => ExecutorConnectionStatus::Idle,
            }
        } else {
            ExecutorConnectionStatus::Idle
        }
    } else {
        ExecutorConnectionStatus::NotConnected
    }
}

fn status_from_label(label: &str) -> ExecutorConnectionStatus {
    match label {
        "connecting" | "dispatching" | "running" | "interrupting" => {
            ExecutorConnectionStatus::Running
        }
        "waiting" => ExecutorConnectionStatus::WaitingForPermission,
        "completed" | "done" => ExecutorConnectionStatus::Completed,
        "failed" | "error" | "connect_error" | "dispatch_error" | "subscription_error"
        | "interrupt_error" | "relay_unavailable" => ExecutorConnectionStatus::Failed,
        "idle" => ExecutorConnectionStatus::Idle,
        _ => ExecutorConnectionStatus::Unknown,
    }
}

fn session_status_from_label(label: &str) -> &'static str {
    match label {
        "connecting" | "dispatching" | "running" | "interrupting" => "running",
        "waiting" => "waiting_for_permission",
        "completed" | "done" => "completed",
        "failed" | "error" | "connect_error" | "dispatch_error" | "subscription_error"
        | "interrupt_error" | "relay_unavailable" => "failed",
        "idle" => "idle",
        "pending" => "pending",
        _ => "unknown",
    }
}

fn claude_session_status_from_event(hook_event_name: &str) -> &'static str {
    match hook_event_name {
        "Stop" | "SessionEnd" | "SubagentStop" | "TaskCompleted" => "completed",
        "SessionStart" | "UserPromptSubmit" | "PreToolUse" | "PostToolUse" => "running",
        _ => "idle",
    }
}

fn severity_from_label(label: &str) -> String {
    match label {
        "error" | "failed" => String::from("error"),
        "warn" | "warning" => String::from("warning"),
        _ => String::from("info"),
    }
}

fn relay_event_title(kind: &str) -> String {
    match kind {
        "session_ended" => String::from("Relay session ended"),
        "error" => String::from("Relay error"),
        _ => String::from("Relay progress"),
    }
}

fn claude_hook_event_to_executor_event(
    event: &ClaudeCodeHookEvent,
    status: &ClaudeCodeObserverStatus,
    index: usize,
) -> ExecutorEvent {
    let (kind, title, body) = claude_hook_common_event_single(event, status);
    ExecutorEvent {
        event_id: format!("claude-code:{}:{index}", event.session_id),
        cozmio_session_id: event.session_id.clone(),
        executor_id: String::from("claude-code"),
        provider_session_id: event.session_id.clone(),
        trace_id: event.session_id.clone(),
        timestamp: event.received_at,
        kind: kind.to_string(),
        title,
        body,
        severity: if status.error.is_some() {
            String::from("error")
        } else {
            String::from("info")
        },
        raw_ref: Some(SourceRef {
            source_type: String::from("hook_event"),
            locator: event.transcript_path.clone(),
            timestamp: Some(event.received_at),
        }),
    }
}

fn claude_hook_common_event_single(
    event: &ClaudeCodeHookEvent,
    _status: &ClaudeCodeObserverStatus,
) -> (&'static str, String, String) {
    let body = event
        .last_assistant_message
        .clone()
        .unwrap_or_else(|| format!("Hook event received: {}", event.hook_event_name));
    match event.hook_event_name.as_str() {
        "SessionStart" => (
            "session_started",
            String::from("Claude Code session started"),
            body,
        ),
        "UserPromptSubmit" => (
            "assistant_message",
            String::from("Claude Code user prompt"),
            body,
        ),
        "PreToolUse" => ("tool_call", String::from("Claude Code tool call"), body),
        "PostToolUse" => ("tool_result", String::from("Claude Code tool result"), body),
        "Stop" | "SessionEnd" | "SubagentStop" | "TaskCompleted" => (
            "session_ended",
            String::from("Claude Code session ended"),
            body,
        ),
        "PreCompact" => ("stdout", String::from("Claude Code compact"), body),
        _ => (
            "assistant_message",
            String::from("Claude Code hook event"),
            body,
        ),
    }
}

// ---------------------------------------------------------------------------
// Memory suggestion extraction (RP-EMS1/RP-EMS2)
// ---------------------------------------------------------------------------

const MEMORY_SUGGESTION_MARKERS: &[&str] = &["Cozmio 记忆建议：", "Cozmio Memory Suggestion:"];

/// Extracted memory suggestion from terminal executor text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct MemorySuggestionDto {
    pub raw_text: String,
    pub session_id: Option<String>,
    pub executor_id: Option<String>,
    pub provider: Option<String>,
    pub trace_id: Option<String>,
    pub event_id: Option<String>,
}

/// Scan terminal executor text for a memory suggestion marker.
/// Returns the raw text from marker to end if found, else None.
/// Does not parse bullets, classify meaning, or rewrite.
pub fn extract_memory_suggestion(text: &str) -> Option<String> {
    for marker in MEMORY_SUGGESTION_MARKERS {
        if let Some(pos) = text.find(marker) {
            let raw = &text[pos..];
            if !raw.is_empty() {
                return Some(raw.to_string());
            }
        }
    }
    None
}

/// Build a MemorySuggestionDto from an ExecutorEvent if it contains a suggestion.
pub fn build_suggestion_dto_from_event(event: &ExecutorEvent) -> Option<MemorySuggestionDto> {
    let raw_text = extract_memory_suggestion(&event.body)?;
    Some(MemorySuggestionDto {
        raw_text,
        session_id: Some(event.cozmio_session_id.clone()),
        executor_id: Some(event.executor_id.clone()),
        provider: Some(event.provider_session_id.clone()),
        trace_id: Some(event.trace_id.clone()),
        event_id: Some(event.event_id.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_hook_event(
        hook_event_name: &str,
        session_id: &str,
        received_at: i64,
    ) -> ClaudeCodeHookEvent {
        ClaudeCodeHookEvent {
            session_id: String::from(session_id),
            hook_event_name: String::from(hook_event_name),
            cwd: String::from("D:/C_Projects/Agent/cozmio"),
            transcript_path: String::from("D:/C_Projects/Agent/cozmio/transcript.jsonl"),
            permission_mode: Some(String::from("default")),
            last_assistant_message: Some(format!("message from {hook_event_name}")),
            received_at,
        }
    }

    fn status_with_history(events: Vec<ClaudeCodeHookEvent>) -> ClaudeCodeObserverStatus {
        let last_event = events.last().cloned();
        let connected = true;
        ClaudeCodeObserverStatus {
            connected,
            last_event,
            event_history: events,
            error: None,
        }
    }

    #[test]
    fn executor_event_whitelist_rejects_semantic_kinds() {
        assert!(validate_executor_event_kind("stdout").is_ok());
        assert!(validate_executor_event_kind("tool_call").is_ok());
        assert!(validate_executor_event_kind("stuck").is_err());
        assert!(validate_executor_event_kind("wrong_direction").is_err());
        assert!(validate_executor_event_kind("high_value").is_err());
        assert!(validate_executor_event_kind("confused").is_err());
        assert!(validate_executor_event_kind("task_stage").is_err());
        assert!(validate_executor_event_kind("user_intent").is_err());
        assert!(validate_executor_event_kind("semantic").is_err());
    }

    #[test]
    fn relay_progress_maps_to_normalized_event() {
        let session = ExecutionSession {
            session_id: String::from("relay-session-1"),
            trace_id: Some(String::from("trace-1")),
            started_at: 10,
            ended_at: None,
            task_summary: String::from("task"),
            status: String::from("running"),
            progress_count: 1,
            result_summary: None,
        };
        let progress = ProgressEvent {
            timestamp: 11,
            event_type: String::from("running"),
            status_label: String::from("info"),
            message: String::from("executing command"),
        };

        let event = relay_progress_to_event(&session, &progress, 0).unwrap();

        assert_eq!(event.executor_id, "relay");
        assert_eq!(event.kind, "stdout");
        assert_eq!(event.provider_session_id, "relay-session-1");
        assert_eq!(event.trace_id, "trace-1");
    }

    #[test]
    fn claude_hook_status_maps_to_normalized_event() {
        let status =
            status_with_history(vec![make_hook_event("PreToolUse", "claude-session-1", 20)]);

        let events = claude_status_to_events(&status);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].executor_id, "claude-code");
        assert_eq!(events[0].kind, "tool_call");
        assert_eq!(events[0].body, "message from PreToolUse");
        assert_eq!(
            events[0].raw_ref.as_ref().unwrap().source_type,
            "hook_event"
        );
    }

    #[test]
    fn session_start_maps_to_session_started() {
        let status = status_with_history(vec![make_hook_event("SessionStart", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "session_started");
    }

    #[test]
    fn user_prompt_submit_maps_to_assistant_message() {
        let status = status_with_history(vec![make_hook_event("UserPromptSubmit", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "assistant_message");
    }

    #[test]
    fn pre_tool_use_maps_to_tool_call() {
        let status = status_with_history(vec![make_hook_event("PreToolUse", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "tool_call");
    }

    #[test]
    fn post_tool_use_maps_to_tool_result() {
        let status = status_with_history(vec![make_hook_event("PostToolUse", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "tool_result");
    }

    #[test]
    fn stop_maps_to_session_ended() {
        let status = status_with_history(vec![make_hook_event("Stop", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "session_ended");
    }

    #[test]
    fn session_end_maps_to_session_ended() {
        let status = status_with_history(vec![make_hook_event("SessionEnd", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "session_ended");
    }

    #[test]
    fn pre_compact_maps_to_stdout() {
        let status = status_with_history(vec![make_hook_event("PreCompact", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "stdout");
    }

    #[test]
    fn subagent_stop_maps_to_session_ended() {
        let status = status_with_history(vec![make_hook_event("SubagentStop", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "session_ended");
    }

    #[test]
    fn task_completed_maps_to_session_ended() {
        let status = status_with_history(vec![make_hook_event("TaskCompleted", "s1", 1)]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "session_ended");
    }

    #[test]
    fn event_history_maps_all_events() {
        let status = status_with_history(vec![
            make_hook_event("SessionStart", "s1", 1),
            make_hook_event("UserPromptSubmit", "s1", 2),
            make_hook_event("PreToolUse", "s1", 3),
            make_hook_event("PostToolUse", "s1", 4),
            make_hook_event("Stop", "s1", 5),
        ]);
        let events = claude_status_to_events(&status);
        assert_eq!(events.len(), 5);
        assert_eq!(events[0].kind, "session_started");
        assert_eq!(events[1].kind, "assistant_message");
        assert_eq!(events[2].kind, "tool_call");
        assert_eq!(events[3].kind, "tool_result");
        assert_eq!(events[4].kind, "session_ended");
        // Verify chronological order
        assert!(events[0].timestamp < events[1].timestamp);
        assert!(events[1].timestamp < events[2].timestamp);
    }

    #[test]
    fn claude_status_creates_normalized_session() {
        let status = status_with_history(vec![
            make_hook_event("SessionStart", "claude-session-1", 10),
            make_hook_event("PreToolUse", "claude-session-1", 12),
        ]);

        let sessions = claude_sessions_from_status(&status);

        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].executor_id, "claude-code");
        assert_eq!(sessions[0].provider_session_id, "claude-session-1");
        assert_eq!(sessions[0].status, "running");
        assert_eq!(sessions[0].started_at, Some(10));
        assert_eq!(sessions[0].updated_at, Some(12));
    }

    #[test]
    fn transcript_lines_map_to_executor_events() {
        let lines = vec![TranscriptLine {
            line_number: 4,
            event_type: String::from("tool_result"),
            role: None,
            content: String::from("command output"),
            timestamp: Some(30),
            raw_type: Some(String::from("tool_result")),
        }];

        let events =
            transcript_lines_to_events("claude-session-1", "D:/tmp/transcript.jsonl", &lines);

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].executor_id, "claude-code");
        assert_eq!(events[0].kind, "tool_result");
        assert_eq!(events[0].body, "command output");
        assert_eq!(
            events[0].raw_ref.as_ref().unwrap().source_type,
            "transcript_jsonl"
        );
    }

    #[test]
    fn claude_connection_status_running_on_active_event() {
        let status = status_with_history(vec![make_hook_event("PreToolUse", "s1", 1)]);
        assert_eq!(
            claude_connection_status(&status),
            ExecutorConnectionStatus::Running
        );
    }

    #[test]
    fn claude_connection_status_completed_on_stop() {
        let status = status_with_history(vec![make_hook_event("Stop", "s1", 1)]);
        assert_eq!(
            claude_connection_status(&status),
            ExecutorConnectionStatus::Completed
        );
    }

    #[test]
    fn claude_connection_status_not_connected_when_disconnected() {
        let status = ClaudeCodeObserverStatus {
            connected: false,
            last_event: None,
            event_history: Vec::new(),
            error: None,
        };
        assert_eq!(
            claude_connection_status(&status),
            ExecutorConnectionStatus::NotConnected
        );
    }

    #[test]
    fn claude_connection_status_failed_on_error() {
        let status = ClaudeCodeObserverStatus {
            connected: true,
            last_event: None,
            event_history: Vec::new(),
            error: Some(String::from("lock poisoned")),
        };
        assert_eq!(
            claude_connection_status(&status),
            ExecutorConnectionStatus::Failed
        );
    }

    #[test]
    fn all_mapped_event_kinds_are_in_allowed_whitelist() {
        let mapped_kinds = vec![
            "session_started",
            "assistant_message",
            "tool_call",
            "tool_result",
            "session_ended",
            "stdout",
        ];
        for kind in mapped_kinds {
            assert!(
                validate_executor_event_kind(kind).is_ok(),
                "Mapped kind '{kind}' not in ALLOWED_EVENT_KINDS"
            );
        }
    }

    #[test]
    fn empty_history_returns_empty_events() {
        let status = ClaudeCodeObserverStatus {
            connected: true,
            last_event: None,
            event_history: Vec::new(),
            error: None,
        };
        let events = claude_status_to_events(&status);
        assert!(events.is_empty());
    }

    // --- Memory suggestion extraction tests ---

    #[test]
    fn extract_chinese_marker() {
        let text = "任务完成。\nCozmio 记忆建议：用户偏好使用 cargo test 而不是 cargo nextest";
        let result = extract_memory_suggestion(text);
        assert_eq!(
            result,
            Some("Cozmio 记忆建议：用户偏好使用 cargo test 而不是 cargo nextest".to_string())
        );
    }

    #[test]
    fn extract_english_marker() {
        let text = "Done.\nCozmio Memory Suggestion: User prefers dark mode";
        let result = extract_memory_suggestion(text);
        assert_eq!(
            result,
            Some("Cozmio Memory Suggestion: User prefers dark mode".to_string())
        );
    }

    #[test]
    fn extract_no_marker_returns_none() {
        let text = "Just a normal executor response with no suggestion";
        assert_eq!(extract_memory_suggestion(text), None);
    }

    #[test]
    fn extract_preserves_multiline_after_marker() {
        let text = "summary\nCozmio 记忆建议：第一行\n第二行\n第三行";
        let result = extract_memory_suggestion(text).unwrap();
        assert!(result.contains("第一行"));
        assert!(result.contains("第二行"));
        assert!(result.contains("第三行"));
    }

    #[test]
    fn extract_preserves_marker_to_end_verbatim() {
        let text = "Done.\nCozmio Memory Suggestion: keep trailing newline\n";
        assert_eq!(
            extract_memory_suggestion(text),
            Some("Cozmio Memory Suggestion: keep trailing newline\n".to_string())
        );
    }

    #[test]
    fn build_suggestion_dto_from_event_with_marker() {
        let event = ExecutorEvent {
            event_id: "ev1".into(),
            cozmio_session_id: "sess1".into(),
            executor_id: "relay".into(),
            provider_session_id: "prov1".into(),
            trace_id: "tr1".into(),
            timestamp: 100,
            kind: "stdout".into(),
            title: "t".into(),
            body: "Done.\nCozmio Memory Suggestion: remember this".into(),
            severity: "info".into(),
            raw_ref: None,
        };
        let dto = build_suggestion_dto_from_event(&event);
        assert!(dto.is_some());
        let dto = dto.unwrap();
        assert_eq!(dto.raw_text, "Cozmio Memory Suggestion: remember this");
        assert_eq!(dto.session_id, Some("sess1".into()));
        assert_eq!(dto.trace_id, Some("tr1".into()));
    }

    #[test]
    fn build_suggestion_dto_from_event_without_marker() {
        let event = ExecutorEvent {
            event_id: "ev2".into(),
            cozmio_session_id: "sess2".into(),
            executor_id: "relay".into(),
            provider_session_id: "prov2".into(),
            trace_id: "tr2".into(),
            timestamp: 200,
            kind: "stdout".into(),
            title: "t".into(),
            body: "No suggestion here".into(),
            severity: "info".into(),
            raw_ref: None,
        };
        assert!(build_suggestion_dto_from_event(&event).is_none());
    }
}
