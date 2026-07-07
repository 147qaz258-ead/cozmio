use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use super::types::*;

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
pub(crate) fn import_states_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_IMPORT_STATES_DIR") {
        return PathBuf::from(dir).join("import-states.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("perception")
        .join("events")
        .join("observer")
        .join("import-states.jsonl")
}

/// Load import states from the JSONL file on disk.
pub(crate) fn load_import_states_from_disk() -> HashMap<String, TranscriptImportState> {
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
pub(crate) fn save_import_state_to_disk(state: &TranscriptImportState) -> Result<(), String> {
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
pub(crate) fn import_state_store() -> &'static RwLock<HashMap<String, TranscriptImportState>> {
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
    super::reject_path_traversal("transcript_path", transcript_path)?;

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

    cozmio_core::traces::ledger::append_factual_event(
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
    super::reject_path_traversal("transcript_path", transcript_path)?;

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

pub(crate) fn set_import_state(session_id: &str, state: &TranscriptImportState) {
    // Persist to disk first
    let _ = save_import_state_to_disk(state);
    if let Ok(mut store) = import_state_store().write() {
        store.insert(session_id.to_string(), state.clone());
    }
}

// ── Transcript Parsing ──────────────────────────────────────────────────────

/// Mechanically classify a raw `type` field from a Claude Code transcript
/// JSONL object into one of the allowed event types.
pub(crate) fn classify_event_type(raw_type: &str) -> String {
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
pub(crate) fn parse_transcript_line(
    value: &serde_json::Value,
    line_number: usize,
) -> Option<TranscriptLine> {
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
pub(crate) fn extract_message_content(value: &serde_json::Value) -> String {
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
pub(crate) fn extract_transcript_timestamp(value: &serde_json::Value) -> Option<i64> {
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
pub(crate) fn redact_sensitive(text: &str) -> String {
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
pub(crate) fn truncate_content(text: &str, max_chars: usize) -> String {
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
