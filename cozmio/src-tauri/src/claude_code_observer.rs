use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{OnceLock, RwLock};

const MAX_CLAUDE_EVENTS: usize = 500;

/// Maximum number of lines to import from a single transcript file per pass.
const MAX_IMPORT_LINES: usize = 200;

/// Maximum number of Claude Code session links to retain on disk.
const MAX_SESSION_LINKS: usize = 500;

/// Maximum characters kept from any single message content field.
const MAX_MESSAGE_CHARS: usize = 2000;

/// Maximum age (seconds) for a trace event to be considered for auto-linking.
const AUTO_LINK_MAX_AGE_SECS: i64 = 3600;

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

/// Returns the path to the claude-code-events JSONL file.
///
/// If the `COZMIO_CLAUDE_EVENTS_DIR` environment variable is set (used in tests),
/// the file is placed under that directory instead of the default data dir.
fn claude_events_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_CLAUDE_EVENTS_DIR") {
        return PathBuf::from(dir).join("claude-code-events.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("claude-code-events")
        .join("claude-code-events.jsonl")
}

/// Load events from the JSONL file on disk. Returns an empty Vec on any error.
fn load_events_from_disk() -> Vec<ClaudeCodeHookEvent> {
    let path = claude_events_path();
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let reader = BufReader::new(file);
    let mut events = Vec::new();
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(event) = serde_json::from_str::<ClaudeCodeHookEvent>(trimmed) {
            events.push(event);
        }
    }
    if events.len() > MAX_CLAUDE_EVENTS {
        let drop_count = events.len() - MAX_CLAUDE_EVENTS;
        events.drain(0..drop_count);
    }
    events
}

/// Append a single event line to the JSONL file on disk.
fn append_event_to_disk(event: &ClaudeCodeHookEvent) -> Result<(), String> {
    let path = claude_events_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create claude-code-events directory: {e}"))?;
    }
    let json =
        serde_json::to_string(event).map_err(|e| format!("JSON serialization failed: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("failed to open claude-code-events.jsonl: {e}"))?;
    writeln!(file, "{}", json).map_err(|e| format!("failed to write claude code event: {e}"))?;
    Ok(())
}

/// Rewrite the JSONL file with the current in-memory events (for truncation).
fn rewrite_disk_events(events: &[ClaudeCodeHookEvent]) -> Result<(), String> {
    let path = claude_events_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create claude-code-events directory: {e}"))?;
    }
    let mut content = String::new();
    for event in events {
        let json =
            serde_json::to_string(event).map_err(|e| format!("JSON serialization failed: {e}"))?;
        content.push_str(&json);
        content.push('\n');
    }
    fs::write(&path, content)
        .map_err(|e| format!("failed to rewrite claude-code-events.jsonl: {e}"))?;
    Ok(())
}

fn status_store() -> &'static RwLock<ClaudeCodeObserverStatus> {
    static STATUS: OnceLock<RwLock<ClaudeCodeObserverStatus>> = OnceLock::new();
    STATUS.get_or_init(|| {
        let history = load_events_from_disk();
        let last = history.last().cloned();
        let connected = last.is_some();
        RwLock::new(ClaudeCodeObserverStatus {
            connected,
            last_event: last,
            event_history: history,
            error: None,
        })
    })
}

pub fn ingest_hook_json(payload: serde_json::Value) -> Result<ClaudeCodeObserverStatus, String> {
    let event = parse_hook_event(payload)?;
    let linked_trace = ensure_trace_link_for_event(&event);
    let trace_id = linked_trace.as_deref().unwrap_or(&event.session_id);

    crate::trace_ledger::append_factual_event(
        "claude_code_hook",
        Some(trace_id),
        Some(&event.session_id),
        "claude_code_observer",
        None,
        None,
        Some(&event.hook_event_name),
    );

    let mut status = status_store()
        .write()
        .map_err(|_| String::from("claude observer lock poisoned"))?;
    status.connected = true;
    status.error = None;
    status.last_event = Some(event.clone());
    status.event_history.push(event.clone());

    // Persist to disk
    if status.event_history.len() > MAX_CLAUDE_EVENTS {
        let drop_count = status.event_history.len() - MAX_CLAUDE_EVENTS;
        status.event_history.drain(0..drop_count);
        rewrite_disk_events(&status.event_history)?;
    } else {
        append_event_to_disk(&event)?;
    }

    // Count session_ended events for post-executor consolidation trigger
    if matches!(
        event.hook_event_name.as_str(),
        "Stop" | "SessionEnd" | "SubagentStop" | "TaskCompleted"
    ) {
        crate::commands::notify_executor_session_ended();
    }

    Ok(status.clone())
}

/// Read a JSON hook event from stdin and ingest it into the observer store.
///
/// Reads all of stdin until EOF, parses the content as JSON, and delegates to
/// `ingest_hook_json`. Returns the updated observer status on success.
///
/// # Errors
/// Returns an error if stdin cannot be read, the JSON is malformed, or
/// required fields are missing / fail validation.
pub fn read_and_ingest_hook_from_stdin() -> Result<ClaudeCodeObserverStatus, String> {
    read_and_ingest_hook_from_reader(&mut std::io::stdin())
}

/// Core implementation that reads JSON from any `Read` source and ingests it.
/// Separated from `read_and_ingest_hook_from_stdin` for testability.
fn read_and_ingest_hook_from_reader(
    reader: &mut impl Read,
) -> Result<ClaudeCodeObserverStatus, String> {
    let mut buf = String::new();
    reader
        .read_to_string(&mut buf)
        .map_err(|e| format!("failed to read input: {e}"))?;

    let trimmed = buf.trim();
    if trimmed.is_empty() {
        return Err(String::from("input is empty, expected JSON hook event"));
    }

    let payload: serde_json::Value =
        serde_json::from_str(trimmed).map_err(|e| format!("invalid JSON: {e}"))?;

    ingest_hook_json(payload)
}

/// Query hook events filtered by session_id. Returns all events if session_id is None.
pub fn list_hook_events(session_id: Option<&str>) -> Result<Vec<ClaudeCodeHookEvent>, String> {
    let status = status_store()
        .read()
        .map_err(|_| String::from("claude observer lock poisoned"))?;
    Ok(status
        .event_history
        .iter()
        .filter(|event| match session_id {
            Some(sid) => event.session_id == sid,
            None => true,
        })
        .cloned()
        .collect())
}

pub fn current_status() -> ClaudeCodeObserverStatus {
    status_store()
        .read()
        .map(|status| status.clone())
        .unwrap_or(ClaudeCodeObserverStatus {
            connected: false,
            last_event: None,
            event_history: Vec::new(),
            error: Some(String::from("claude observer lock poisoned")),
        })
}

fn parse_hook_event(payload: serde_json::Value) -> Result<ClaudeCodeHookEvent, String> {
    let session_id = required_string(&payload, "session_id")?;
    let hook_event_name = required_string(&payload, "hook_event_name")?;
    let cwd = required_string(&payload, "cwd")?;
    let transcript_path = required_string(&payload, "transcript_path")?;

    reject_path_traversal("cwd", &cwd)?;
    reject_path_traversal("transcript_path", &transcript_path)?;

    let permission_mode = optional_string(&payload, "permission_mode");
    let last_assistant_message = optional_string(&payload, "last_assistant_message")
        .or_else(|| optional_string(&payload, "last_response"));

    Ok(ClaudeCodeHookEvent {
        session_id,
        hook_event_name,
        cwd,
        transcript_path,
        permission_mode,
        last_assistant_message,
        received_at: chrono::Utc::now().timestamp(),
    })
}

fn required_string(payload: &serde_json::Value, key: &str) -> Result<String, String> {
    let value = payload
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| format!("missing required hook field: {key}"))?;
    Ok(value.to_string())
}

fn optional_string(payload: &serde_json::Value, key: &str) -> Option<String> {
    payload
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn reject_path_traversal(label: &str, path: &str) -> Result<(), String> {
    let parsed = Path::new(path);
    if parsed
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err(format!("{label} contains path traversal"));
    }
    Ok(())
}

// ── Session Linkage ─────────────────────────────────────────────────────────
//
// Maps Claude Code session_id -> Cozmio trace_id, enabling cross-system
// traceability. Links are stored in-memory and persisted to a JSONL file.

/// A persisted link record between a Claude Code session and a Cozmio trace.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SessionLink {
    pub claude_session_id: String,
    pub cozmio_trace_id: String,
    pub link_method: String,
    pub linked_at: i64,
}

fn session_links_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_SESSION_LINKS_DIR") {
        return PathBuf::from(dir).join("session-links.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("session-links")
        .join("session-links.jsonl")
}

fn session_link_store() -> &'static RwLock<HashMap<String, String>> {
    static STORE: OnceLock<RwLock<HashMap<String, String>>> = OnceLock::new();
    STORE.get_or_init(|| {
        let links = load_links_from_disk();
        let mut map = HashMap::new();
        for link in links {
            map.insert(link.claude_session_id, link.cozmio_trace_id);
        }
        RwLock::new(map)
    })
}

fn load_links_from_disk() -> Vec<SessionLink> {
    let path = session_links_path();
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(_) => return Vec::new(),
    };
    let reader = BufReader::new(file);
    let mut links = Vec::new();
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(link) = serde_json::from_str::<SessionLink>(trimmed) {
            links.push(link);
        }
    }
    if links.len() > MAX_SESSION_LINKS {
        let drop_count = links.len() - MAX_SESSION_LINKS;
        links.drain(0..drop_count);
        if let Err(error) = rewrite_links_to_disk(&links) {
            log::warn!("failed to truncate session-links.jsonl after load: {error}");
        }
    }
    links
}

fn append_link_to_disk(link: &SessionLink) -> Result<(), String> {
    let path = session_links_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create session-links directory: {e}"))?;
    }
    let json =
        serde_json::to_string(link).map_err(|e| format!("JSON serialization failed: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("failed to open session-links.jsonl: {e}"))?;
    writeln!(file, "{}", json).map_err(|e| format!("failed to write session link: {e}"))?;

    let links = load_links_from_disk();
    if links.len() >= MAX_SESSION_LINKS {
        rewrite_links_to_disk(&links)?;
    }
    Ok(())
}

fn rewrite_links_to_disk(links: &[SessionLink]) -> Result<(), String> {
    let path = session_links_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create session-links directory: {e}"))?;
    }
    let mut content = String::new();
    for link in links {
        let json =
            serde_json::to_string(link).map_err(|e| format!("JSON serialization failed: {e}"))?;
        content.push_str(&json);
        content.push('\n');
    }
    fs::write(&path, content).map_err(|e| format!("failed to rewrite session-links.jsonl: {e}"))?;
    Ok(())
}

/// Explicitly link a Claude Code session to a Cozmio trace.
///
/// Stores the mapping in-memory and persists to disk. Also records a
/// factual trace event for observability.
pub fn link_claude_session_to_cozmio_trace(
    claude_session_id: &str,
    cozmio_trace_id: &str,
) -> Result<(), String> {
    link_claude_session_to_cozmio_trace_with_method(claude_session_id, cozmio_trace_id, "manual")
}

fn link_claude_session_to_cozmio_trace_with_method(
    claude_session_id: &str,
    cozmio_trace_id: &str,
    link_method: &str,
) -> Result<(), String> {
    if claude_session_id.trim().is_empty() {
        return Err(String::from("claude_session_id is required"));
    }
    if cozmio_trace_id.trim().is_empty() {
        return Err(String::from("cozmio_trace_id is required"));
    }

    let link = SessionLink {
        claude_session_id: claude_session_id.to_string(),
        cozmio_trace_id: cozmio_trace_id.to_string(),
        link_method: link_method.to_string(),
        linked_at: chrono::Utc::now().timestamp(),
    };

    // Persist to disk first (fail fast if disk is broken)
    append_link_to_disk(&link)?;

    // Then update in-memory store
    let mut store = session_link_store()
        .write()
        .map_err(|_| String::from("session link store lock poisoned"))?;
    store.insert(claude_session_id.to_string(), cozmio_trace_id.to_string());

    // Record trace event for observability
    crate::trace_ledger::append_factual_event(
        "session_linked",
        Some(cozmio_trace_id),
        Some(claude_session_id),
        "session_linkage",
        None,
        None,
        Some(link_method),
    );

    Ok(())
}

fn ensure_trace_link_for_event(event: &ClaudeCodeHookEvent) -> Option<String> {
    if let Some(trace_id) = find_linked_trace(&event.session_id) {
        return Some(trace_id);
    }

    let trace_id = auto_link_by_cwd(&event.cwd)?;
    if let Err(error) =
        link_claude_session_to_cozmio_trace_with_method(&event.session_id, &trace_id, "auto_cwd")
    {
        log::warn!(
            "failed to persist cwd session link session_id={} trace_id={}: {}",
            event.session_id,
            trace_id,
            error
        );
    }
    Some(trace_id)
}

/// Look up the Cozmio trace_id linked to a given Claude Code session.
///
/// Returns `Some(trace_id)` if a link exists, `None` otherwise.
pub fn find_linked_trace(claude_session_id: &str) -> Option<String> {
    let store = session_link_store().read().ok()?;
    store.get(claude_session_id).cloned()
}

/// Attempt to automatically link a Claude Code session to a Cozmio trace
/// based on working directory.
///
/// Scans the trace ledger for recent `relay_dispatch` events and matches
/// the cwd's trailing directory name against the window_title of each event.
///
/// Returns `Some(trace_id)` if exactly one matching trace is found.
/// Returns `None` if no match or ambiguous (multiple matches).
pub fn auto_link_by_cwd(cwd: &str) -> Option<String> {
    let dir_name = Path::new(cwd)
        .file_name()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)?;
    if dir_name.is_empty() {
        return None;
    }

    let now = chrono::Utc::now().timestamp();
    let events = crate::trace_ledger::list_events(None).ok()?;

    // Collect unique trace_ids from recent relay_dispatch events where
    // the window_title contains the cwd's directory name.
    let mut matched_traces: HashSet<String> = HashSet::new();
    for event in &events {
        if event.event_kind != "relay_dispatch" {
            continue;
        }
        if now - event.timestamp > AUTO_LINK_MAX_AGE_SECS {
            continue;
        }
        let trace_id = match &event.trace_id {
            Some(id) => id.clone(),
            None => continue,
        };
        if let Some(ref title) = event.window_title {
            if title.to_ascii_lowercase().contains(&dir_name) {
                matched_traces.insert(trace_id);
            }
        }
    }

    // Only return a result when there's exactly one match (unambiguous)
    if matched_traces.len() == 1 {
        matched_traces.into_iter().next()
    } else {
        None
    }
}

// ── Transcript Import ───────────────────────────────────────────────────────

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

/// Allowed mechanical event types for transcript classification.
const ALLOWED_TRANSCRIPT_EVENT_TYPES: &[&str] = &[
    "user_message",
    "assistant_message",
    "tool_use",
    "tool_result",
    "system_event",
    "unknown",
];

/// Forbidden semantic classification terms. These must never appear in
/// the `event_type` field of a `TranscriptLine`.
const FORBIDDEN_TRANSCRIPT_TERMS: &[&str] = &[
    "stuck",
    "wrong_direction",
    "user_confused",
    "high_value_task",
    "task_stage",
];

/// Path to the JSONL file for transcript import states.
fn import_states_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_IMPORT_STATES_DIR") {
        return PathBuf::from(dir).join("import-states.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("claude-code-events")
        .join("import-states.jsonl")
}

/// Load import states from the JSONL file on disk.
fn load_import_states_from_disk() -> HashMap<String, TranscriptImportState> {
    let path = import_states_path();
    let file = match fs::File::open(&path) {
        Ok(f) => f,
        Err(_) => return HashMap::new(),
    };
    let reader = BufReader::new(file);
    let mut map = HashMap::new();
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(state) = serde_json::from_str::<TranscriptImportState>(trimmed) {
            map.insert(state.claude_session_id.clone(), state);
        }
    }
    map
}

/// Append an import state to the JSONL file on disk.
fn save_import_state_to_disk(state: &TranscriptImportState) -> Result<(), String> {
    let path = import_states_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create import-states directory: {e}"))?;
    }
    let json =
        serde_json::to_string(state).map_err(|e| format!("JSON serialization failed: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("failed to open import-states.jsonl: {e}"))?;
    writeln!(file, "{}", json).map_err(|e| format!("failed to write import state: {e}"))?;
    Ok(())
}

/// Global store of per-session import states. Loaded from disk on first access.
fn import_state_store() -> &'static RwLock<HashMap<String, TranscriptImportState>> {
    static STORE: OnceLock<RwLock<HashMap<String, TranscriptImportState>>> = OnceLock::new();
    STORE.get_or_init(|| RwLock::new(load_import_states_from_disk()))
}

/// Import new lines from a Claude Code transcript JSONL file.
///
/// Resumes from the last imported offset stored for this session. Reads at
/// most `MAX_IMPORT_LINES` new lines per call. Invalid JSON lines are skipped
/// with a logged warning. Message content is truncated to `MAX_MESSAGE_CHARS`
/// and redacted for sensitive patterns before storage.
pub fn import_transcript(
    session_id: &str,
    transcript_path: &str,
) -> Result<TranscriptImportState, String> {
    reject_path_traversal("transcript_path", transcript_path)?;

    let path = PathBuf::from(transcript_path);
    if !path.exists() {
        let state = TranscriptImportState {
            claude_session_id: session_id.to_string(),
            transcript_path: transcript_path.to_string(),
            last_imported_offset: 0,
            last_imported_at: Some(chrono::Utc::now().timestamp()),
            import_status: String::from("failed"),
            error_text: Some(format!("transcript file not found: {transcript_path}")),
        };
        set_import_state(session_id, &state);
        return Ok(state);
    }

    // Determine the starting offset from persisted state.
    let start_offset = get_import_state(session_id)
        .filter(|s| s.transcript_path == transcript_path)
        .map(|s| s.last_imported_offset)
        .unwrap_or(0);

    let file = fs::File::open(&path).map_err(|e| format!("failed to open transcript file: {e}"))?;
    let reader = BufReader::new(file);

    let mut imported_count: usize = 0;
    let mut skipped_count: usize = 0;
    let mut current_line: usize = 0;
    let mut lines = Vec::new();

    for line_result in reader.lines() {
        if current_line < start_offset {
            // Skip lines we have already imported.
            current_line += 1;
            continue;
        }

        if imported_count >= MAX_IMPORT_LINES {
            break;
        }

        current_line += 1;

        let raw_line = match line_result {
            Ok(l) => l,
            Err(e) => {
                log::warn!(
                    "transcript_import: failed to read line {} of {}: {e}",
                    current_line,
                    transcript_path
                );
                skipped_count += 1;
                continue;
            }
        };

        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            skipped_count += 1;
            continue;
        }

        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(parsed) => {
                if let Some(tl) = parse_transcript_line(&parsed, current_line - 1) {
                    lines.push(tl);
                    imported_count += 1;
                } else {
                    skipped_count += 1;
                }
            }
            Err(_) => {
                log::warn!(
                    "transcript_import: invalid JSON on line {} of {}, skipping",
                    current_line,
                    transcript_path
                );
                skipped_count += 1;
            }
        }
    }

    let now = chrono::Utc::now().timestamp();
    let status = if imported_count > 0 && imported_count >= MAX_IMPORT_LINES {
        "partial"
    } else {
        "imported"
    };

    let state = TranscriptImportState {
        claude_session_id: session_id.to_string(),
        transcript_path: transcript_path.to_string(),
        last_imported_offset: current_line,
        last_imported_at: Some(now),
        import_status: status.to_string(),
        error_text: None,
    };
    set_import_state(session_id, &state);

    crate::trace_ledger::append_factual_event(
        "claude_code_hook",
        Some(session_id),
        Some(session_id),
        "transcript_import",
        None,
        None,
        Some(&format!(
            "imported={imported_count} skipped={skipped_count} offset={current_line}"
        )),
    );

    Ok(state)
}

/// Read transcript lines for display without changing import offsets.
///
/// This is intentionally a factual reader: it returns mechanical line number,
/// type, role, timestamp, and redacted/truncated content. It does not infer
/// task meaning or user intent.
pub fn read_transcript_lines(
    transcript_path: &str,
    max_lines: usize,
) -> Result<Vec<TranscriptLine>, String> {
    reject_path_traversal("transcript_path", transcript_path)?;

    let path = PathBuf::from(transcript_path);
    if !path.exists() {
        return Ok(Vec::new());
    }

    let file = fs::File::open(&path).map_err(|e| format!("failed to open transcript file: {e}"))?;
    let reader = BufReader::new(file);
    let mut lines = Vec::new();
    let keep = max_lines.max(1);

    for (line_number, line_result) in reader.lines().enumerate() {
        if lines.len() >= keep {
            break;
        }

        let raw_line = match line_result {
            Ok(line) => line,
            Err(e) => {
                log::warn!(
                    "transcript_read: failed to read line {} of {}: {e}",
                    line_number + 1,
                    transcript_path
                );
                continue;
            }
        };

        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        match serde_json::from_str::<serde_json::Value>(trimmed) {
            Ok(parsed) => {
                if let Some(line) = parse_transcript_line(&parsed, line_number) {
                    lines.push(line);
                }
            }
            Err(_) => {
                log::warn!(
                    "transcript_read: invalid JSON on line {} of {}, skipping",
                    line_number + 1,
                    transcript_path
                );
            }
        }
    }

    Ok(lines)
}

/// Retrieve the import state for a given session, if any.
pub fn get_import_state(session_id: &str) -> Option<TranscriptImportState> {
    import_state_store()
        .read()
        .ok()
        .and_then(|store| store.get(session_id).cloned())
}

fn set_import_state(session_id: &str, state: &TranscriptImportState) {
    // Persist to disk first
    let _ = save_import_state_to_disk(state);
    if let Ok(mut store) = import_state_store().write() {
        store.insert(session_id.to_string(), state.clone());
    }
}

// ── Transcript Parsing ──────────────────────────────────────────────────────

/// Mechanically classify a raw `type` field from a Claude Code transcript
/// JSONL object into one of the allowed event types.
fn classify_event_type(raw_type: &str) -> String {
    let lower = raw_type.trim().to_ascii_lowercase();

    // Reject any term that would indicate semantic classification.
    if FORBIDDEN_TRANSCRIPT_TERMS
        .iter()
        .any(|term| lower.contains(term))
    {
        log::warn!("transcript_import: rejected semantic type '{raw_type}', mapping to 'unknown'");
        return String::from("unknown");
    }

    match lower.as_str() {
        "user" | "human" => String::from("user_message"),
        "assistant" => String::from("assistant_message"),
        "tool_use" => String::from("tool_use"),
        "tool_result" | "toolresult" => String::from("tool_result"),
        "system" | "meta" => String::from("system_event"),
        _ => String::from("unknown"),
    }
}

/// Parse a single JSONL value into a `TranscriptLine`, extracting the
/// mechanical event type, role, content, and timestamp. Returns `None` if
/// the line cannot be meaningfully classified (still logged as skipped).
fn parse_transcript_line(value: &serde_json::Value, line_number: usize) -> Option<TranscriptLine> {
    let raw_type = value
        .get("type")
        .and_then(|v| v.as_str())
        .map(str::to_string);

    let event_type = match raw_type {
        Some(ref t) => classify_event_type(t),
        None => String::from("unknown"),
    };

    // Validate the classified type is actually in the allowed set.
    if !ALLOWED_TRANSCRIPT_EVENT_TYPES.contains(&event_type.as_str()) {
        log::warn!(
            "transcript_import: classified type '{event_type}' not in allowed set, using 'unknown'"
        );
        return Some(TranscriptLine {
            line_number,
            event_type: String::from("unknown"),
            role: None,
            content: String::new(),
            timestamp: None,
            raw_type,
        });
    }

    let role = value
        .get("message")
        .and_then(|m| m.get("role"))
        .and_then(|r| r.as_str())
        .map(str::to_string)
        .or_else(|| {
            value
                .get("role")
                .and_then(|r| r.as_str())
                .map(str::to_string)
        });

    let content = extract_message_content(value);
    let content = redact_sensitive(&content);
    let content = truncate_content(&content, MAX_MESSAGE_CHARS);

    let timestamp = extract_transcript_timestamp(value);

    Some(TranscriptLine {
        line_number,
        event_type,
        role,
        content,
        timestamp,
        raw_type,
    })
}

/// Extract the message body from a transcript JSONL value. Handles several
/// formats used by Claude Code transcripts:
/// - `{"message": {"content": "text"}}` (string)
/// - `{"message": {"content": [{"type":"text","text":"..."}]}}` (array of content blocks)
/// - `{"toolUseResult": {"stdout": "..."}}` (tool result)
/// - `{"content": "..."}` (top-level)
fn extract_message_content(value: &serde_json::Value) -> String {
    // 1. Try message.content (most common format)
    if let Some(content) = value.get("message").and_then(|m| m.get("content")) {
        if let Some(s) = content.as_str() {
            return s.to_string();
        }
        if let Some(arr) = content.as_array() {
            let texts: Vec<&str> = arr
                .iter()
                .filter_map(|block| {
                    block
                        .get("text")
                        .and_then(|t| t.as_str())
                        .or_else(|| block.get("content").and_then(|c| c.as_str()))
                })
                .collect();
            if !texts.is_empty() {
                return texts.join("\n");
            }
        }
    }

    // 2. Try toolUseResult
    if let Some(result) = value.get("toolUseResult") {
        if let Some(stdout) = result.get("stdout").and_then(|s| s.as_str()) {
            return stdout.to_string();
        }
        if let Some(output) = result.get("output").and_then(|o| o.as_str()) {
            return output.to_string();
        }
    }

    // 3. Try top-level content
    if let Some(s) = value.get("content").and_then(|c| c.as_str()) {
        return s.to_string();
    }

    String::new()
}

/// Extract a numeric or RFC 3339 timestamp from a transcript JSONL value.
fn extract_transcript_timestamp(value: &serde_json::Value) -> Option<i64> {
    for key in &["timestamp", "createdAt", "created_at"] {
        if let Some(ts) = value.get(*key) {
            if let Some(n) = ts.as_i64() {
                // If it looks like milliseconds ( > year 3000 in seconds), convert.
                if n > 32_503_680_000 {
                    return Some(n / 1000);
                }
                return Some(n);
            }
            if let Some(s) = ts.as_str() {
                if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
                    return Some(dt.timestamp());
                }
            }
        }
    }
    None
}

// ── Redaction ───────────────────────────────────────────────────────────────

/// Redact sensitive content from text: API keys, env-var assignments, and
/// patterns that look like `.env` file contents.
///
/// Replaces matched substrings with `[REDACTED]`.
fn redact_sensitive(text: &str) -> String {
    use regex::Regex;
    // These regexes are compiled once via lazy static.
    static REDACT_PATTERNS: OnceLock<Vec<regex::Regex>> = OnceLock::new();
    let patterns = REDACT_PATTERNS.get_or_init(|| {
        vec![
            // Common API key prefixes with a long token following
            Regex::new(r"(?i)(sk-[A-Za-z0-9]{8,})").unwrap(),
            Regex::new(r"(?i)(api[_-]?key\s*[=:]\s*\S{8,})").unwrap(),
            Regex::new(r"(?i)(token\s*[=:]\s*\S{8,})").unwrap(),
            Regex::new(r"(?i)(secret\s*[=:]\s*\S{8,})").unwrap(),
            Regex::new(r"(?i)(password\s*[=:]\s*\S{6,})").unwrap(),
            // Env-var assignment lines: KEY=some_value (all-caps key, non-empty value)
            Regex::new(r"(?m)^([A-Z][A-Z0-9_]{2,}=\S+)$").unwrap(),
            // Bearer tokens
            Regex::new(r"(?i)(Bearer\s+[A-Za-z0-9\-._~+/]+=*)").unwrap(),
        ]
    });

    let mut result = text.to_string();
    for pattern in patterns {
        result = pattern.replace_all(&result, "[REDACTED]").into_owned();
    }
    result
}

/// Truncate a string to at most `max_chars` characters, appending an
/// indicator if truncation occurred.
fn truncate_content(text: &str, max_chars: usize) -> String {
    let char_count = text.chars().count();
    if char_count <= max_chars {
        return text.to_string();
    }
    let mut truncated: String = text.chars().take(max_chars).collect();
    truncated.push_str("...[truncated]");
    truncated
}

/// Map a `TranscriptLine` to executor adapter parts: (kind, title, body).
///
/// The returned `kind` is one of the `ALLOWED_EVENT_KINDS` in executor_adapter,
/// ensuring mechanical (not semantic) classification.
pub fn transcript_line_to_executor_parts(
    line: &TranscriptLine,
    _session_id: &str,
) -> (String, String, String) {
    let kind = match line.event_type.as_str() {
        // user_message maps to assistant_message because the executor event kind system
        // has no dedicated "user_message" kind — both user and assistant content are
        // represented as "assistant_message" for trace observability purposes.
        "user_message" => "assistant_message",
        "assistant_message" => "assistant_message",
        "tool_use" => "tool_call",
        "tool_result" => "tool_result",
        "system_event" => "stdout",
        _ => "stdout",
    };
    let title = format!("Transcript {}", line.event_type.replace('_', " "));
    let body = if line.content.is_empty() {
        format!("{} event from transcript", line.event_type)
    } else {
        line.content.clone()
    };
    (kind.to_string(), title, body)
}

// ── Hook Installer ──────────────────────────────────────────────────────────

const COZMIO_HOOK_MARKER: &str = " cozmio-hook";

/// Returns the path to `.claude/settings.local.json` relative to the given
/// project root, or to the current working directory if `project_root` is None.
pub fn settings_local_path(project_root: Option<&Path>) -> PathBuf {
    let base = project_root
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    base.join(".claude").join("settings.local.json")
}

/// Build the Cozmio hooks configuration for Claude Code.
///
/// Returns the `hooks` JSON object that should be merged into settings.local.json.
pub fn build_hook_config(exe_path: &str) -> serde_json::Value {
    let event_names = [
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Stop",
        "SessionEnd",
    ];

    let mut hooks = serde_json::Map::new();
    for event_name in &event_names {
        let command = format!("{exe_path}{COZMIO_HOOK_MARKER}");

        let hook_entry = if *event_name == "PreToolUse" || *event_name == "PostToolUse" {
            serde_json::json!({
                "matcher": "*",
                "hooks": [{"type": "command", "command": command}]
            })
        } else {
            serde_json::json!({
                "hooks": [{"type": "command", "command": command}]
            })
        };

        hooks.insert(event_name.to_string(), serde_json::json!([hook_entry]));
    }

    serde_json::Value::Object(hooks)
}

/// Check if a hook entry array contains a Cozmio hook.
fn hook_array_has_cozmio(arr: &[serde_json::Value]) -> bool {
    arr.iter().any(entry_is_cozmio)
}

/// Remove Cozmio hook entries from a hooks array, returning None if the result
/// would be empty.
fn filter_cozmio_from_array(arr: &[serde_json::Value]) -> Option<Vec<serde_json::Value>> {
    let filtered: Vec<_> = arr
        .iter()
        .filter(|entry| !entry_is_cozmio(entry))
        .cloned()
        .collect();

    if filtered.is_empty() {
        None
    } else {
        Some(filtered)
    }
}

/// Read and parse settings.local.json. Returns the parsed value, or an empty
/// object if the file does not exist.
fn read_settings_local(path: &Path) -> Result<serde_json::Value, String> {
    if !path.exists() {
        return Ok(serde_json::json!({}));
    }
    let content =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&content).map_err(|e| format!("failed to parse {}: {e}", path.display()))
}

/// Merge Cozmio hook entries into a settings object, preserving non-Cozmio hooks.
///
/// For each event in `new_hooks`, removes existing Cozmio entries from that event's
/// array, then appends the new entries. Non-Cozmio entries are preserved.
fn merge_hooks_into_settings(
    settings: &mut serde_json::Value,
    new_hooks: &serde_json::Value,
) -> Result<(), String> {
    let settings_obj = settings
        .as_object_mut()
        .ok_or("settings.local.json is not a JSON object")?;

    if let Some(existing_hooks) = settings_obj.get("hooks").and_then(|h| h.as_object()) {
        let mut merged_hooks = existing_hooks.clone();

        for (event_name, new_entries) in new_hooks
            .as_object()
            .ok_or("internal: hook config is not an object")?
        {
            if let Some(existing_arr) = existing_hooks.get(event_name).and_then(|v| v.as_array()) {
                let mut result: Vec<serde_json::Value> = existing_arr
                    .iter()
                    .filter(|entry| !entry_is_cozmio(entry))
                    .cloned()
                    .collect();

                if let Some(new_arr) = new_entries.as_array() {
                    result.extend(new_arr.iter().cloned());
                }

                merged_hooks.insert(event_name.clone(), serde_json::json!(result));
            } else {
                merged_hooks.insert(event_name.clone(), new_entries.clone());
            }
        }

        settings_obj.insert("hooks".to_string(), serde_json::Value::Object(merged_hooks));
    } else {
        settings_obj.insert("hooks".to_string(), new_hooks.clone());
    }

    Ok(())
}

/// Check if a hook entry contains a Cozmio marker command.
fn entry_is_cozmio(entry: &serde_json::Value) -> bool {
    entry
        .get("hooks")
        .and_then(|h| h.as_array())
        .map(|hooks| {
            hooks.iter().any(|h| {
                h.get("command")
                    .and_then(|c| c.as_str())
                    .map(|cmd| cmd.contains(COZMIO_HOOK_MARKER))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false)
}

/// Preview the hooks that would be installed into settings.local.json.
///
/// Returns a JSON object with `before`, `after`, and `hooks_to_install` fields
/// showing the diff.
pub fn preview_hooks(
    exe_path: &str,
    project_root: Option<&Path>,
) -> Result<serde_json::Value, String> {
    let exe_path = validate_hook_exe_path(exe_path)?;
    let path = settings_local_path(project_root);
    let current = read_settings_local(&path)?;
    let new_hooks = build_hook_config(&exe_path);

    let mut after = current.clone();
    merge_hooks_into_settings(&mut after, &new_hooks)?;

    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "before": current,
        "after": after,
        "hooks_to_install": new_hooks,
    }))
}

/// Install Cozmio hooks into `.claude/settings.local.json`.
///
/// Backs up the existing file as `settings.local.json.bak` before writing.
/// Merges the Cozmio hooks into the existing configuration without overwriting
/// other fields.
pub fn install_hooks(
    exe_path: &str,
    project_root: Option<&Path>,
) -> Result<serde_json::Value, String> {
    let exe_path = validate_hook_exe_path(exe_path)?;
    let path = settings_local_path(project_root);
    let mut settings = read_settings_local(&path)?;

    // Backup existing file
    if path.exists() {
        let bak_path = path.with_extension("json.bak");
        fs::copy(&path, &bak_path)
            .map_err(|e| format!("failed to backup {}: {e}", path.display()))?;
    }

    let new_hooks = build_hook_config(&exe_path);

    // Merge: preserve existing hooks from other tools, add/replace Cozmio hooks
    merge_hooks_into_settings(&mut settings, &new_hooks)?;

    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create directory {}: {e}", parent.display()))?;
    }

    let content = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    fs::write(&path, content).map_err(|e| format!("failed to write {}: {e}", path.display()))?;

    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "installed": true,
    }))
}

fn validate_hook_exe_path(exe_path: &str) -> Result<String, String> {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() {
        return Err(String::from("exe_path is required"));
    }

    reject_path_traversal("exe_path", trimmed)?;

    let path = Path::new(trimmed);
    if !path.is_absolute() {
        return Err(String::from("exe_path must be an absolute path"));
    }

    Ok(trimmed.to_string())
}

/// Remove Cozmio hooks from `.claude/settings.local.json`.
///
/// Only removes Cozmio hook entries; preserves all other configuration.
pub fn remove_hooks(project_root: Option<&Path>) -> Result<serde_json::Value, String> {
    let path = settings_local_path(project_root);
    if !path.exists() {
        return Ok(serde_json::json!({
            "path": path.to_string_lossy(),
            "removed": false,
            "reason": "file does not exist",
        }));
    }

    let mut settings = read_settings_local(&path)?;

    let settings_obj = settings
        .as_object_mut()
        .ok_or("settings.local.json is not a JSON object")?;

    if let Some(hooks) = settings_obj.get("hooks").and_then(|h| h.as_object()) {
        let mut new_hooks = serde_json::Map::new();
        let mut removed_any = false;

        for (event_name, entries) in hooks {
            if let Some(arr) = entries.as_array() {
                if hook_array_has_cozmio(arr) {
                    removed_any = true;
                    if let Some(filtered) = filter_cozmio_from_array(arr) {
                        new_hooks.insert(event_name.clone(), serde_json::json!(filtered));
                    }
                    // If filtered is None, don't insert (all entries were Cozmio)
                } else {
                    new_hooks.insert(event_name.clone(), entries.clone());
                }
            } else {
                new_hooks.insert(event_name.clone(), entries.clone());
            }
        }

        if new_hooks.is_empty() {
            settings_obj.remove("hooks");
        } else {
            settings_obj.insert("hooks".to_string(), serde_json::Value::Object(new_hooks));
        }

        if !removed_any {
            return Ok(serde_json::json!({
                "path": path.to_string_lossy(),
                "removed": false,
                "reason": "no cozmio hooks found",
            }));
        }
    } else {
        return Ok(serde_json::json!({
            "path": path.to_string_lossy(),
            "removed": false,
            "reason": "no hooks field found",
        }));
    }

    let content = serde_json::to_string_pretty(&settings)
        .map_err(|e| format!("failed to serialize settings: {e}"))?;
    fs::write(&path, content).map_err(|e| format!("failed to write {}: {e}", path.display()))?;

    Ok(serde_json::json!({
        "path": path.to_string_lossy(),
        "removed": true,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    // Mutex to serialize tests that touch the env var / disk state
    static DISK_TEST_LOCK: Mutex<()> = Mutex::new(());

    fn absolute_test_exe_path() -> String {
        std::env::current_dir()
            .expect("current dir")
            .join("cozmio-hook-test.exe")
            .to_string_lossy()
            .to_string()
    }

    #[test]
    fn hook_event_accepts_required_fields() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let _tmp = tempfile::tempdir().expect("failed to create temp dir");
        // Use a unique env var value per test by using the temp dir path.
        // Since OnceLock is process-global, we can only test disk helpers directly.
        // This test validates parsing logic.
        let event = parse_hook_event(serde_json::json!({
            "session_id": "s-1",
            "hook_event_name": "Stop",
            "cwd": "D:/C_Projects/Agent/cozmio",
            "transcript_path": "D:/C_Projects/Agent/cozmio/.claude/transcript.jsonl",
            "permission_mode": "default",
            "last_assistant_message": "done"
        }))
        .unwrap();

        assert_eq!(event.session_id, "s-1");
        assert_eq!(event.hook_event_name, "Stop");
        assert_eq!(event.permission_mode.as_deref(), Some("default"));
        assert_eq!(event.last_assistant_message.as_deref(), Some("done"));
    }

    #[test]
    fn hook_event_rejects_path_traversal() {
        let error = parse_hook_event(serde_json::json!({
            "session_id": "s-1",
            "hook_event_name": "Stop",
            "cwd": "D:/C_Projects/Agent/cozmio/../other",
            "transcript_path": "D:/C_Projects/Agent/cozmio/.claude/transcript.jsonl"
        }))
        .unwrap_err();
        assert!(error.contains("path traversal"));
    }

    #[test]
    fn persistence_roundtrip_write_and_reload() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

        let event1 = ClaudeCodeHookEvent {
            session_id: "s-1".to_string(),
            hook_event_name: "Stop".to_string(),
            cwd: "/home/user/project".to_string(),
            transcript_path: "/home/user/transcript.jsonl".to_string(),
            permission_mode: Some("default".to_string()),
            last_assistant_message: Some("done".to_string()),
            received_at: 1000,
        };
        let event2 = ClaudeCodeHookEvent {
            session_id: "s-1".to_string(),
            hook_event_name: "Notification".to_string(),
            cwd: "/home/user/project".to_string(),
            transcript_path: "/home/user/transcript.jsonl".to_string(),
            permission_mode: None,
            last_assistant_message: None,
            received_at: 1001,
        };

        append_event_to_disk(&event1).expect("append event1 failed");
        append_event_to_disk(&event2).expect("append event2 failed");

        let loaded = load_events_from_disk();
        assert_eq!(
            loaded.len(),
            2,
            "expected 2 events on disk, got {}",
            loaded.len()
        );
        assert_eq!(loaded[0], event1);
        assert_eq!(loaded[1], event2);

        std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
    }

    #[test]
    fn persistence_max_events_truncation_on_disk() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

        for i in 0..(MAX_CLAUDE_EVENTS + 10) {
            let event = ClaudeCodeHookEvent {
                session_id: format!("s-{}", i),
                hook_event_name: "Stop".to_string(),
                cwd: "/tmp".to_string(),
                transcript_path: "/tmp/t.jsonl".to_string(),
                permission_mode: None,
                last_assistant_message: None,
                received_at: i as i64,
            };
            append_event_to_disk(&event).expect("append failed");
        }

        let loaded = load_events_from_disk();
        assert_eq!(
            loaded.len(),
            MAX_CLAUDE_EVENTS,
            "expected {} events after truncation, got {}",
            MAX_CLAUDE_EVENTS,
            loaded.len()
        );
        // The first 10 events should have been dropped
        assert_eq!(loaded[0].received_at, 10);

        std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
    }

    #[test]
    fn persistence_empty_file_returns_empty_vec() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

        let loaded = load_events_from_disk();
        assert!(loaded.is_empty());

        std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
    }

    #[test]
    fn list_hook_events_filters_by_session() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

        let event_a = ClaudeCodeHookEvent {
            session_id: "s-alpha".to_string(),
            hook_event_name: "Stop".to_string(),
            cwd: "/tmp".to_string(),
            transcript_path: "/tmp/t.jsonl".to_string(),
            permission_mode: None,
            last_assistant_message: None,
            received_at: 100,
        };
        let event_b = ClaudeCodeHookEvent {
            session_id: "s-beta".to_string(),
            hook_event_name: "Notification".to_string(),
            cwd: "/tmp".to_string(),
            transcript_path: "/tmp/t.jsonl".to_string(),
            permission_mode: None,
            last_assistant_message: None,
            received_at: 200,
        };
        let event_a2 = ClaudeCodeHookEvent {
            session_id: "s-alpha".to_string(),
            hook_event_name: "Notification".to_string(),
            cwd: "/tmp".to_string(),
            transcript_path: "/tmp/t.jsonl".to_string(),
            permission_mode: None,
            last_assistant_message: None,
            received_at: 300,
        };

        append_event_to_disk(&event_a).unwrap();
        append_event_to_disk(&event_b).unwrap();
        append_event_to_disk(&event_a2).unwrap();

        let loaded = load_events_from_disk();
        let alpha_events: Vec<_> = loaded
            .iter()
            .filter(|e| e.session_id == "s-alpha")
            .collect();
        assert_eq!(alpha_events.len(), 2);
        assert_eq!(alpha_events[0].received_at, 100);
        assert_eq!(alpha_events[1].received_at, 300);

        let beta_events: Vec<_> = loaded.iter().filter(|e| e.session_id == "s-beta").collect();
        assert_eq!(beta_events.len(), 1);
        assert_eq!(beta_events[0].received_at, 200);

        std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
    }

    #[test]
    fn read_from_reader_accepts_valid_json() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _lock2 = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", tmp.path());

        let json = r#"{
            "session_id": "stdin-s1",
            "hook_event_name": "Stop",
            "cwd": "/home/user/project",
            "transcript_path": "/home/user/transcript.jsonl",
            "permission_mode": "default",
            "last_assistant_message": "completed"
        }"#;
        let mut cursor = std::io::Cursor::new(json.as_bytes());
        let status = read_and_ingest_hook_from_reader(&mut cursor).expect("ingest failed");

        assert!(status.connected);
        let last = status.last_event.expect("expected a last event");
        assert_eq!(last.session_id, "stdin-s1");
        assert_eq!(last.hook_event_name, "Stop");

        std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
    }

    #[test]
    fn read_from_reader_rejects_empty_input() {
        let mut cursor = std::io::Cursor::new(b"");
        let err = read_and_ingest_hook_from_reader(&mut cursor).unwrap_err();
        assert!(
            err.contains("empty"),
            "expected 'empty' in error, got: {err}"
        );
    }

    #[test]
    fn read_from_reader_rejects_invalid_json() {
        let mut cursor = std::io::Cursor::new(b"not json at all");
        let err = read_and_ingest_hook_from_reader(&mut cursor).unwrap_err();
        assert!(
            err.contains("invalid JSON"),
            "expected 'invalid JSON' in error, got: {err}"
        );
    }

    #[test]
    fn read_from_reader_rejects_missing_fields() {
        let json = r#"{"session_id": "s-1"}"#;
        let mut cursor = std::io::Cursor::new(json.as_bytes());
        let err = read_and_ingest_hook_from_reader(&mut cursor).unwrap_err();
        assert!(
            err.contains("missing required hook field"),
            "expected 'missing required hook field' in error, got: {err}"
        );
    }

    // ── Hook Installer Tests ─────────────────────────────────────────────

    #[test]
    fn build_hook_config_contains_all_events() {
        let config = build_hook_config("/usr/bin/cozmio");
        let hooks = config.as_object().expect("expected object");
        for event in &[
            "SessionStart",
            "UserPromptSubmit",
            "PreToolUse",
            "PostToolUse",
            "Stop",
            "SessionEnd",
        ] {
            assert!(hooks.contains_key(*event), "missing hook event: {event}");
        }
    }

    #[test]
    fn build_hook_config_uses_exe_path() {
        let config = build_hook_config("/usr/bin/cozmio");
        let session_start = config
            .get("SessionStart")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .and_then(|entry| entry.get("hooks"))
            .and_then(|h| h.as_array())
            .and_then(|arr| arr.first())
            .and_then(|h| h.get("command"))
            .and_then(|c| c.as_str())
            .expect("could not extract command");
        assert!(session_start.starts_with("/usr/bin/cozmio"));
        assert!(session_start.contains(COZMIO_HOOK_MARKER));
    }

    #[test]
    fn build_hook_config_pre_tool_use_has_matcher() {
        let config = build_hook_config("/usr/bin/cozmio");
        let pre_tool = config
            .get("PreToolUse")
            .and_then(|v| v.as_array())
            .and_then(|arr| arr.first())
            .expect("missing PreToolUse entry");
        assert_eq!(pre_tool.get("matcher").and_then(|m| m.as_str()), Some("*"));
    }

    #[test]
    fn install_and_remove_hooks_roundtrip() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let project_root = tmp.path();
        let exe_path = absolute_test_exe_path();

        // Install
        let install_result = install_hooks(&exe_path, Some(project_root)).unwrap();
        assert!(install_result
            .get("installed")
            .and_then(|v| v.as_bool())
            .unwrap());

        // Verify file exists and contains hooks
        let path = settings_local_path(Some(project_root));
        assert!(path.exists());
        let content = fs::read_to_string(&path).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
        let hooks = settings.get("hooks").expect("missing hooks");
        assert!(hooks.get("SessionStart").is_some());
        assert!(hooks.get("Stop").is_some());

        // No backup on first install (no existing file to back up)
        let bak = path.with_extension("json.bak");
        assert!(!bak.exists(), "no backup on first install");

        // Reinstall: backup should be created from the existing file
        install_hooks(&exe_path, Some(project_root)).unwrap();
        assert!(bak.exists(), "backup file should exist after reinstall");

        // Remove
        let remove_result = remove_hooks(Some(project_root)).unwrap();
        assert!(remove_result
            .get("removed")
            .and_then(|v| v.as_bool())
            .unwrap());

        // Verify hooks are gone
        let content = fs::read_to_string(&path).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert!(
            settings.get("hooks").is_none(),
            "hooks should be removed after remove_hooks"
        );
    }

    #[test]
    fn install_preserves_other_fields() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let project_root = tmp.path();
        let path = settings_local_path(Some(project_root));
        let exe_path = absolute_test_exe_path();

        // Write initial settings with other fields
        let initial = serde_json::json!({
            "permissions": {"allow": ["Read"], "deny": []},
            "env": {"MY_VAR": "hello"}
        });
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

        // Install
        install_hooks(&exe_path, Some(project_root)).unwrap();

        // Verify other fields preserved
        let content = fs::read_to_string(&path).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert!(settings.get("permissions").is_some());
        assert!(settings.get("env").is_some());
        assert!(settings.get("hooks").is_some());
    }

    #[test]
    fn install_merges_with_existing_hooks() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let project_root = tmp.path();
        let path = settings_local_path(Some(project_root));
        let exe_path = absolute_test_exe_path();

        // Write initial settings with existing (non-Cozmio) hooks
        let initial = serde_json::json!({
            "hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": "other-tool setup"}]}],
                "Stop": [{"hooks": [{"type": "command", "command": "other-tool cleanup"}]}]
            }
        });
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

        // Install
        install_hooks(&exe_path, Some(project_root)).unwrap();

        // Verify both hooks present
        let content = fs::read_to_string(&path).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
        let hooks = settings.get("hooks").unwrap();

        let session_hooks = hooks
            .get("SessionStart")
            .and_then(|v| v.as_array())
            .unwrap();
        assert_eq!(session_hooks.len(), 2, "should have 2 SessionStart hooks");

        // First should be the other tool, second should be Cozmio
        let first_cmd = session_hooks[0]
            .get("hooks")
            .and_then(|h| h.as_array())
            .and_then(|a| a.first())
            .and_then(|h| h.get("command"))
            .and_then(|c| c.as_str())
            .unwrap();
        assert!(first_cmd.contains("other-tool"));

        let second_cmd = session_hooks[1]
            .get("hooks")
            .and_then(|h| h.as_array())
            .and_then(|a| a.first())
            .and_then(|h| h.get("command"))
            .and_then(|c| c.as_str())
            .unwrap();
        assert!(second_cmd.contains(COZMIO_HOOK_MARKER));
    }

    #[test]
    fn install_replaces_old_cozmio_hooks() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let project_root = tmp.path();
        let path = settings_local_path(Some(project_root));
        let exe_path = absolute_test_exe_path();

        // Write initial settings with old Cozmio hooks
        let initial = serde_json::json!({
            "hooks": {
                "SessionStart": [
                    {"hooks": [{"type": "command", "command": "/old/path cozmio-hook"}]},
                    {"hooks": [{"type": "command", "command": "other-tool"}]}
                ]
            }
        });
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

        // Install with new path
        install_hooks(&exe_path, Some(project_root)).unwrap();

        let content = fs::read_to_string(&path).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
        let session_hooks = settings
            .get("hooks")
            .and_then(|h| h.get("SessionStart"))
            .and_then(|v| v.as_array())
            .unwrap();

        // Should have: other-tool + new cozmio (old cozmio replaced)
        assert_eq!(session_hooks.len(), 2);
        let commands: Vec<&str> = session_hooks
            .iter()
            .filter_map(|entry| {
                entry
                    .get("hooks")
                    .and_then(|h| h.as_array())
                    .and_then(|a| a.first())
                    .and_then(|h| h.get("command"))
                    .and_then(|c| c.as_str())
            })
            .collect();
        assert!(commands.iter().any(|c| c.contains("other-tool")));
        assert!(commands.iter().any(|c| c.starts_with(&exe_path)));
        assert!(!commands.iter().any(|c| c.starts_with("/old/path")));
    }

    #[test]
    fn remove_hooks_no_file_returns_noop() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let result = remove_hooks(Some(tmp.path())).unwrap();
        assert!(!result.get("removed").and_then(|v| v.as_bool()).unwrap());
    }

    #[test]
    fn remove_hooks_no_cozmio_hooks_returns_noop() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let project_root = tmp.path();
        let path = settings_local_path(Some(project_root));

        let initial = serde_json::json!({
            "hooks": {
                "SessionStart": [{"hooks": [{"type": "command", "command": "other-tool"}]}]
            }
        });
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

        let result = remove_hooks(Some(project_root)).unwrap();
        assert!(!result.get("removed").and_then(|v| v.as_bool()).unwrap());

        // Other hooks should still be there
        let content = fs::read_to_string(&path).unwrap();
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
        assert!(settings.get("hooks").is_some());
    }

    #[test]
    fn preview_hooks_shows_diff() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let exe_path = absolute_test_exe_path();
        let result = preview_hooks(&exe_path, Some(tmp.path())).unwrap();

        assert!(result.get("before").is_some());
        assert!(result.get("after").is_some());
        assert!(result.get("hooks_to_install").is_some());
    }

    #[test]
    fn preview_hooks_rejects_invalid_exe_path() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");

        let empty = preview_hooks("  ", Some(tmp.path())).unwrap_err();
        assert!(empty.contains("exe_path is required"));

        let relative = preview_hooks("bin/cozmio-hook.exe", Some(tmp.path())).unwrap_err();
        assert!(relative.contains("absolute path"));

        let traversal_path = std::env::current_dir()
            .expect("current dir")
            .join("..")
            .join("cozmio-hook.exe");
        let traversal =
            preview_hooks(&traversal_path.to_string_lossy(), Some(tmp.path())).unwrap_err();
        assert!(traversal.contains("path traversal"));
    }

    #[test]
    fn install_hooks_rejects_invalid_exe_path_without_writing_settings() {
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let result = install_hooks("relative/cozmio-hook.exe", Some(tmp.path()));
        assert!(result.is_err());
        assert!(!settings_local_path(Some(tmp.path())).exists());
    }

    #[test]
    fn hook_array_has_cozmio_detects_marker() {
        let with_cozmio = vec![serde_json::json!({
            "hooks": [{"type": "command", "command": "/usr/bin/cozmio cozmio-hook"}]
        })];
        assert!(hook_array_has_cozmio(&with_cozmio));

        let without_cozmio = vec![serde_json::json!({
            "hooks": [{"type": "command", "command": "other-tool"}]
        })];
        assert!(!hook_array_has_cozmio(&without_cozmio));
    }

    // ── Transcript Import Tests ──────────────────────────────────────────

    #[test]
    fn classify_event_type_maps_user() {
        assert_eq!(classify_event_type("user"), "user_message");
        assert_eq!(classify_event_type("human"), "user_message");
    }

    #[test]
    fn classify_event_type_maps_assistant() {
        assert_eq!(classify_event_type("assistant"), "assistant_message");
    }

    #[test]
    fn classify_event_type_maps_tool_use() {
        assert_eq!(classify_event_type("tool_use"), "tool_use");
    }

    #[test]
    fn classify_event_type_maps_tool_result() {
        assert_eq!(classify_event_type("tool_result"), "tool_result");
        assert_eq!(classify_event_type("toolresult"), "tool_result");
    }

    #[test]
    fn classify_event_type_maps_system() {
        assert_eq!(classify_event_type("system"), "system_event");
        assert_eq!(classify_event_type("meta"), "system_event");
    }

    #[test]
    fn classify_event_type_unknown_for_unrecognized() {
        assert_eq!(classify_event_type("something_else"), "unknown");
        assert_eq!(classify_event_type(""), "unknown");
    }

    #[test]
    fn classify_event_type_rejects_semantic_terms() {
        assert_eq!(classify_event_type("stuck"), "unknown");
        assert_eq!(classify_event_type("wrong_direction"), "unknown");
        assert_eq!(classify_event_type("user_confused"), "unknown");
        assert_eq!(classify_event_type("high_value_task"), "unknown");
        assert_eq!(classify_event_type("task_stage"), "unknown");
    }

    #[test]
    fn classify_event_type_is_case_insensitive() {
        assert_eq!(classify_event_type("User"), "user_message");
        assert_eq!(classify_event_type("ASSISTANT"), "assistant_message");
        assert_eq!(classify_event_type("Tool_Use"), "tool_use");
    }

    #[test]
    fn parse_transcript_line_extracts_basic_fields() {
        let value = serde_json::json!({
            "type": "assistant",
            "message": {"role": "assistant", "content": "Hello world"},
            "timestamp": 1700000000
        });
        let line = parse_transcript_line(&value, 5).unwrap();
        assert_eq!(line.line_number, 5);
        assert_eq!(line.event_type, "assistant_message");
        assert_eq!(line.role.as_deref(), Some("assistant"));
        assert_eq!(line.content, "Hello world");
        assert_eq!(line.timestamp, Some(1700000000));
        assert_eq!(line.raw_type.as_deref(), Some("assistant"));
    }

    #[test]
    fn parse_transcript_line_handles_content_array() {
        let value = serde_json::json!({
            "type": "assistant",
            "message": {
                "role": "assistant",
                "content": [
                    {"type": "text", "text": "First block"},
                    {"type": "text", "text": "Second block"}
                ]
            }
        });
        let line = parse_transcript_line(&value, 0).unwrap();
        assert_eq!(line.content, "First block\nSecond block");
    }

    #[test]
    fn parse_transcript_line_handles_tool_use_result() {
        let value = serde_json::json!({
            "type": "tool_result",
            "toolUseResult": {"stdout": "command output here"}
        });
        let line = parse_transcript_line(&value, 0).unwrap();
        assert_eq!(line.event_type, "tool_result");
        assert_eq!(line.content, "command output here");
    }

    #[test]
    fn parse_transcript_line_handles_missing_type() {
        let value = serde_json::json!({"message": {"content": "hi"}});
        let line = parse_transcript_line(&value, 0).unwrap();
        assert_eq!(line.event_type, "unknown");
        assert_eq!(line.content, "hi");
    }

    #[test]
    fn parse_transcript_line_truncates_long_content() {
        let long_text = "x".repeat(3000);
        let value = serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": long_text}
        });
        let line = parse_transcript_line(&value, 0).unwrap();
        assert!(line.content.len() <= MAX_MESSAGE_CHARS + 20); // +20 for "...[truncated]"
        assert!(line.content.ends_with("...[truncated]"));
    }

    #[test]
    fn redact_sensitive_redacts_api_keys() {
        let text = "Use key sk-abcdefgh1234567890 for the API";
        let redacted = redact_sensitive(text);
        assert!(redacted.contains("[REDACTED]"));
        assert!(!redacted.contains("sk-abcdefgh"));
    }

    #[test]
    fn redact_sensitive_redacts_bearer_tokens() {
        let text = "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9";
        let redacted = redact_sensitive(text);
        assert!(redacted.contains("[REDACTED]"));
        assert!(!redacted.contains("eyJhbGci"));
    }

    #[test]
    fn redact_sensitive_redacts_env_assignments() {
        let text = "MY_SECRET_KEY=supersecretvalue123";
        let redacted = redact_sensitive(text);
        assert!(redacted.contains("[REDACTED]"));
        assert!(!redacted.contains("supersecretvalue"));
    }

    #[test]
    fn redact_sensitive_redacts_password_field() {
        let text = "password=mysecretpw123";
        let redacted = redact_sensitive(text);
        assert!(redacted.contains("[REDACTED]"));
        assert!(!redacted.contains("mysecretpw"));
    }

    #[test]
    fn redact_sensitive_leaves_normal_text_unchanged() {
        let text = "The user asked about Rust lifetimes.";
        let redacted = redact_sensitive(text);
        assert_eq!(redacted, text);
    }

    #[test]
    fn truncate_content_no_truncation_when_under_limit() {
        let text = "short text";
        assert_eq!(truncate_content(text, 100), text);
    }

    #[test]
    fn truncate_content_truncates_and_appends_indicator() {
        let text = "a".repeat(100);
        let result = truncate_content(&text, 50);
        assert!(result.starts_with(&"a".repeat(50)));
        assert!(result.ends_with("...[truncated]"));
    }

    #[test]
    fn import_transcript_reads_jsonl_file() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
        let path = tmp.path().join("transcript.jsonl");
        let line1 = serde_json::json!({
            "type": "user",
            "message": {"role": "user", "content": "Hello"}
        });
        let line2 = serde_json::json!({
            "type": "assistant",
            "message": {"role": "assistant", "content": "Hi there"}
        });
        let content = format!("{}\n{}\n", line1, line2);
        fs::write(&path, content).unwrap();

        let state = import_transcript("test-session-1", path.to_str().unwrap()).unwrap();
        assert_eq!(state.import_status, "imported");
        assert_eq!(state.last_imported_offset, 2);
        assert!(state.error_text.is_none());
        std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
    }

    #[test]
    fn import_transcript_skips_invalid_json_lines() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
        let path = tmp.path().join("transcript.jsonl");
        let line1 = r#"{"type":"user","message":{"role":"user","content":"ok"}}"#;
        let content = format!("{line1}\nnot valid json\n{line1}\n");
        fs::write(&path, content).unwrap();

        let state = import_transcript("test-session-2", path.to_str().unwrap()).unwrap();
        assert_eq!(state.import_status, "imported");
        // 3 lines total, 1 invalid, so offset = 3 but only 2 imported
        assert_eq!(state.last_imported_offset, 3);
        std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
    }

    #[test]
    fn import_transcript_handles_missing_file() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let state = import_transcript("test-session-3", "/nonexistent/path.jsonl").unwrap();
        assert_eq!(state.import_status, "failed");
        assert!(state.error_text.as_ref().unwrap().contains("not found"));
    }

    #[test]
    fn import_transcript_rejects_path_traversal() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let result = import_transcript("test-session-4", "/tmp/../etc/passwd");
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("path traversal"));
    }

    #[test]
    fn import_transcript_resumes_from_offset() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
        let path = tmp.path().join("transcript.jsonl");
        let line = r#"{"type":"user","message":{"role":"user","content":"msg"}}"#;
        let content = format!("{line}\n{line}\n{line}\n{line}\n{line}\n");
        fs::write(&path, content).unwrap();

        // First import: reads all 5 lines
        let state1 = import_transcript("test-session-5", path.to_str().unwrap()).unwrap();
        assert_eq!(state1.last_imported_offset, 5);
        assert_eq!(state1.import_status, "imported");

        // Append more lines
        let mut f = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(f, "{line}").unwrap();
        writeln!(f, "{line}").unwrap();

        // Second import: should resume from offset 5
        let state2 = import_transcript("test-session-5", path.to_str().unwrap()).unwrap();
        assert_eq!(state2.last_imported_offset, 7);
        assert_eq!(state2.import_status, "imported");
        std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
    }

    #[test]
    fn import_transcript_respects_max_import_lines() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
        let path = tmp.path().join("transcript.jsonl");
        let line = r#"{"type":"user","message":{"role":"user","content":"msg"}}"#;
        // Write more lines than MAX_IMPORT_LINES
        let mut content = String::new();
        for _ in 0..(MAX_IMPORT_LINES + 50) {
            content.push_str(line);
            content.push('\n');
        }
        fs::write(&path, &content).unwrap();

        let state = import_transcript("test-session-6", path.to_str().unwrap()).unwrap();
        // Should have imported exactly MAX_IMPORT_LINES and marked as partial
        assert_eq!(state.last_imported_offset, MAX_IMPORT_LINES);
        assert_eq!(state.import_status, "partial");
        std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
    }

    #[test]
    fn get_import_state_returns_none_for_unknown_session() {
        assert!(get_import_state("nonexistent-session").is_none());
    }

    #[test]
    fn get_import_state_returns_state_after_import() {
        let _lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
        let path = tmp.path().join("transcript.jsonl");
        fs::write(&path, r#"{"type":"user","message":{"content":"hi"}}"#).unwrap();

        // Use a unique session id to avoid collisions with disk state from previous runs
        let session_id = format!(
            "test-session-get-state-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        assert!(get_import_state(&session_id).is_none());

        import_transcript(&session_id, path.to_str().unwrap()).unwrap();

        let state = get_import_state(&session_id).unwrap();
        assert_eq!(state.claude_session_id, session_id);
        assert_eq!(state.import_status, "imported");
        std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
    }

    #[test]
    fn transcript_line_to_executor_parts_maps_user_message() {
        let line = TranscriptLine {
            line_number: 0,
            event_type: String::from("user_message"),
            role: Some(String::from("user")),
            content: String::from("Hello"),
            timestamp: None,
            raw_type: Some(String::from("user")),
        };
        let (kind, title, body) = transcript_line_to_executor_parts(&line, "s1");
        assert_eq!(kind, "assistant_message");
        assert!(title.contains("user message"));
        assert_eq!(body, "Hello");
    }

    #[test]
    fn transcript_line_to_executor_parts_maps_assistant() {
        let line = TranscriptLine {
            line_number: 0,
            event_type: String::from("assistant_message"),
            role: None,
            content: String::from("Response"),
            timestamp: None,
            raw_type: None,
        };
        let (kind, _, _) = transcript_line_to_executor_parts(&line, "s1");
        assert_eq!(kind, "assistant_message");
    }

    #[test]
    fn transcript_line_to_executor_parts_maps_tool_use() {
        let line = TranscriptLine {
            line_number: 0,
            event_type: String::from("tool_use"),
            role: None,
            content: String::from("Bash: ls"),
            timestamp: None,
            raw_type: None,
        };
        let (kind, _, _) = transcript_line_to_executor_parts(&line, "s1");
        assert_eq!(kind, "tool_call");
    }

    #[test]
    fn transcript_line_to_executor_parts_maps_tool_result() {
        let line = TranscriptLine {
            line_number: 0,
            event_type: String::from("tool_result"),
            role: None,
            content: String::new(),
            timestamp: None,
            raw_type: None,
        };
        let (kind, _, body) = transcript_line_to_executor_parts(&line, "s1");
        assert_eq!(kind, "tool_result");
        assert!(body.contains("tool_result"));
    }

    #[test]
    fn transcript_line_to_executor_parts_maps_system_event() {
        let line = TranscriptLine {
            line_number: 0,
            event_type: String::from("system_event"),
            role: None,
            content: String::from("system notice"),
            timestamp: None,
            raw_type: None,
        };
        let (kind, _, _) = transcript_line_to_executor_parts(&line, "s1");
        assert_eq!(kind, "stdout");
    }

    #[test]
    fn extract_transcript_timestamp_handles_rfc3339() {
        let value = serde_json::json!({
            "timestamp": "2026-05-01T12:00:00Z"
        });
        let ts = extract_transcript_timestamp(&value).unwrap();
        assert!(ts > 0);
    }

    #[test]
    fn extract_transcript_timestamp_handles_milliseconds() {
        let value = serde_json::json!({
            "timestamp": 1700000000000_i64
        });
        let ts = extract_transcript_timestamp(&value).unwrap();
        assert_eq!(ts, 1700000000);
    }

    #[test]
    fn extract_transcript_timestamp_handles_seconds() {
        let value = serde_json::json!({
            "timestamp": 1700000000
        });
        let ts = extract_transcript_timestamp(&value).unwrap();
        assert_eq!(ts, 1700000000);
    }

    #[test]
    fn extract_message_content_from_string_content() {
        let value = serde_json::json!({
            "message": {"content": "simple text"}
        });
        assert_eq!(extract_message_content(&value), "simple text");
    }

    #[test]
    fn extract_message_content_from_array_content() {
        let value = serde_json::json!({
            "message": {
                "content": [
                    {"type": "text", "text": "block one"},
                    {"type": "text", "text": "block two"}
                ]
            }
        });
        assert_eq!(extract_message_content(&value), "block one\nblock two");
    }

    #[test]
    fn extract_message_content_from_tool_use_result() {
        let value = serde_json::json!({
            "toolUseResult": {"stdout": "output text"}
        });
        assert_eq!(extract_message_content(&value), "output text");
    }

    #[test]
    fn extract_message_content_returns_empty_for_no_content() {
        let value = serde_json::json!({"type": "user"});
        assert_eq!(extract_message_content(&value), "");
    }

    // ── Session Linkage Tests ───────────────────────────────────────────────

    #[test]
    fn link_and_find_trace_roundtrip() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

        // Fresh store: link should not exist yet
        // Note: OnceLock means we can't reset the in-memory store between tests,
        // so we test the disk helpers directly and the function contract.

        let link = SessionLink {
            claude_session_id: "claude-s-1".to_string(),
            cozmio_trace_id: "trace-abc".to_string(),
            link_method: "manual".to_string(),
            linked_at: 1000,
        };
        append_link_to_disk(&link).expect("append failed");

        let loaded = load_links_from_disk();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].claude_session_id, "claude-s-1");
        assert_eq!(loaded[0].cozmio_trace_id, "trace-abc");
        assert_eq!(loaded[0].link_method, "manual");

        std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
    }

    #[test]
    fn link_rejects_empty_ids() {
        assert!(link_claude_session_to_cozmio_trace("", "trace-1").is_err());
        assert!(link_claude_session_to_cozmio_trace("  ", "trace-1").is_err());
        assert!(link_claude_session_to_cozmio_trace("s-1", "").is_err());
        assert!(link_claude_session_to_cozmio_trace("s-1", "  ").is_err());
    }

    #[test]
    fn load_links_from_disk_returns_empty_when_no_file() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

        let loaded = load_links_from_disk();
        assert!(loaded.is_empty());

        std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
    }

    #[test]
    fn load_links_from_disk_ignores_malformed_lines() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

        let path = session_links_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "not json\n{\"claude_session_id\":\"s1\",\"cozmio_trace_id\":\"t1\",\"link_method\":\"manual\",\"linked_at\":1}\n\nalso bad\n").unwrap();

        let loaded = load_links_from_disk();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].claude_session_id, "s1");

        std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
    }

    #[test]
    fn session_links_keep_latest_entries_after_load_and_append() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

        let path = session_links_path();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut content = String::new();
        for i in 0..(MAX_SESSION_LINKS + 5) {
            let link = SessionLink {
                claude_session_id: format!("s-{i}"),
                cozmio_trace_id: format!("t-{i}"),
                link_method: "manual".to_string(),
                linked_at: i as i64,
            };
            content.push_str(&serde_json::to_string(&link).unwrap());
            content.push('\n');
        }
        fs::write(&path, content).unwrap();

        let loaded = load_links_from_disk();
        assert_eq!(loaded.len(), MAX_SESSION_LINKS);
        assert_eq!(loaded[0].claude_session_id, "s-5");

        let appended = SessionLink {
            claude_session_id: "s-new".to_string(),
            cozmio_trace_id: "t-new".to_string(),
            link_method: "manual".to_string(),
            linked_at: 10_000,
        };
        append_link_to_disk(&appended).unwrap();

        let loaded_after_append = load_links_from_disk();
        assert_eq!(loaded_after_append.len(), MAX_SESSION_LINKS);
        assert_eq!(
            loaded_after_append.last().unwrap().claude_session_id,
            "s-new"
        );

        let line_count = fs::read_to_string(&path).unwrap().lines().count();
        assert_eq!(line_count, MAX_SESSION_LINKS);

        std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
    }

    #[test]
    fn multiple_links_persist_independently() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

        let link1 = SessionLink {
            claude_session_id: "s-1".to_string(),
            cozmio_trace_id: "t-1".to_string(),
            link_method: "manual".to_string(),
            linked_at: 100,
        };
        let link2 = SessionLink {
            claude_session_id: "s-2".to_string(),
            cozmio_trace_id: "t-2".to_string(),
            link_method: "auto".to_string(),
            linked_at: 200,
        };
        append_link_to_disk(&link1).unwrap();
        append_link_to_disk(&link2).unwrap();

        let loaded = load_links_from_disk();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].claude_session_id, "s-1");
        assert_eq!(loaded[1].claude_session_id, "s-2");
        assert_eq!(loaded[1].link_method, "auto");

        std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
    }

    #[test]
    fn auto_link_by_cwd_returns_none_for_empty_cwd() {
        assert!(auto_link_by_cwd("").is_none());
        assert!(auto_link_by_cwd("/").is_none());
    }

    #[test]
    fn ingest_hook_json_auto_links_by_cwd_when_dispatch_trace_matches() {
        let _trace_lock = crate::trace_ledger::DISK_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let _link_lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

        let unique = format!(
            "cozmio-auto-link-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
        let cwd = tmp.path().join(&unique);
        fs::create_dir_all(&cwd).unwrap();
        let trace_id = format!("trace-{unique}");
        let session_id = format!("claude-{unique}");

        crate::trace_ledger::append_trace_event(crate::trace_ledger::TraceEventInput {
            trace_id: Some(trace_id.clone()),
            session_id: Some("relay-session".to_string()),
            event_kind: "relay_dispatch".to_string(),
            source: "test".to_string(),
            window_title: Some(format!("Working in {unique}")),
            process_name: Some("claude-code".to_string()),
            detail: Some("dispatch fact".to_string()),
        })
        .unwrap();

        ingest_hook_json(serde_json::json!({
            "session_id": session_id,
            "hook_event_name": "Stop",
            "cwd": cwd.to_string_lossy(),
            "transcript_path": cwd.join("transcript.jsonl").to_string_lossy()
        }))
        .unwrap();

        assert_eq!(
            find_linked_trace(&format!("claude-{unique}")),
            Some(trace_id.clone())
        );
        let events = crate::trace_ledger::list_events(Some(&trace_id)).unwrap();
        assert!(events.iter().any(|event| {
            event.event_kind == "claude_code_hook"
                && event.session_id.as_deref() == Some(&format!("claude-{unique}"))
        }));

        std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
    }

    #[test]
    fn session_link_struct_serializes_and_deserializes() {
        let link = SessionLink {
            claude_session_id: "s-1".to_string(),
            cozmio_trace_id: "t-1".to_string(),
            link_method: "manual".to_string(),
            linked_at: 12345,
        };
        let json = serde_json::to_string(&link).unwrap();
        let deserialized: SessionLink = serde_json::from_str(&json).unwrap();
        assert_eq!(link, deserialized);
    }
}
