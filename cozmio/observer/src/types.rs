use serde::{Deserialize, Serialize};

pub const MAX_CLAUDE_EVENTS: usize = 500;

/// Maximum number of lines to import from a single transcript file per pass.
pub const MAX_IMPORT_LINES: usize = 200;

/// Maximum number of Claude Code session links to retain on disk.
pub const MAX_SESSION_LINKS: usize = 500;

/// Maximum characters kept from any single message content field.
pub const MAX_MESSAGE_CHARS: usize = 2000;

/// Maximum age (seconds) for a trace event to be considered for auto-linking.
pub const AUTO_LINK_MAX_AGE_SECS: i64 = 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClaudeCodeHookEvent {
    pub session_id: String,
    pub hook_event_name: String,
    pub cwd: String,
    pub transcript_path: String,
    pub permission_mode: Option<String>,
    pub last_assistant_message: Option<String>,
    pub received_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClaudeCodeObserverStatus {
    pub connected: bool,
    pub last_event: Option<ClaudeCodeHookEvent>,
    pub event_history: Vec<ClaudeCodeHookEvent>,
    pub error: Option<String>,
}

/// A persisted link record between a Claude Code session and a Cozmio trace.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionLink {
    pub claude_session_id: String,
    pub cozmio_trace_id: String,
    pub link_method: String,
    pub linked_at: i64,
}

/// Per-session import state, tracking how far we have read into a transcript
/// JSONL file so that repeated imports only process new lines.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TranscriptImportState {
    pub claude_session_id: String,
    pub transcript_path: String,
    /// Line-based offset: the number of lines already processed.
    pub last_imported_offset: usize,
    pub last_imported_at: Option<i64>,
    /// `"not_started"` | `"imported"` | `"partial"` | `"failed"`
    pub import_status: String,
    pub error_text: Option<String>,
}

/// A single parsed line from a Claude Code transcript JSONL, classified
/// mechanically into one of the allowed event types.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TranscriptLine {
    /// 0-based line number within the transcript file.
    pub line_number: usize,
    /// Mechanical classification: user_message, assistant_message, tool_use,
    /// tool_result, system_event, unknown.
    pub event_type: String,
    pub role: Option<String>,
    /// Content body (truncated and redacted).
    pub content: String,
    pub timestamp: Option<i64>,
    /// Original `"type"` field from the JSONL object.
    pub raw_type: Option<String>,
}
