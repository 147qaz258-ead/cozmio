use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

use super::types::*;

/// Returns the path to the claude-code-events JSONL file.
///
/// If the `COZMIO_CLAUDE_EVENTS_DIR` environment variable is set (used in tests),
/// the file is placed under that directory instead of the default data dir.
pub(crate) fn claude_events_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_CLAUDE_EVENTS_DIR") {
        return PathBuf::from(dir).join("claude-code-events.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("perception")
        .join("events")
        .join("observer")
        .join("claude-code-events.jsonl")
}

/// Load events from the JSONL file on disk. Returns an empty Vec on any error.
pub(crate) fn load_events_from_disk() -> Vec<ClaudeCodeHookEvent> {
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
pub(crate) fn append_event_to_disk(event: &ClaudeCodeHookEvent) -> Result<(), String> {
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
pub(crate) fn rewrite_disk_events(events: &[ClaudeCodeHookEvent]) -> Result<(), String> {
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

pub(crate) fn status_store() -> &'static RwLock<ClaudeCodeObserverStatus> {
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
