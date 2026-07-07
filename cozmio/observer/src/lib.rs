use std::io::Read;
use std::path::{Component, Path};

pub mod commands;
mod event_store;
mod hooks;
mod session_linker;
mod transcript;
mod types;

#[cfg(test)]
mod tests;

pub use hooks::{
    build_hook_config, install_hooks, preview_hooks, remove_hooks, settings_local_path,
};
pub use session_linker::{
    auto_link_by_cwd, find_linked_trace, link_claude_session_to_cozmio_trace,
};
pub use transcript::{
    get_import_state, import_transcript, read_transcript_lines, transcript_line_to_executor_parts,
};
pub use types::*;

// Crate-internal re-exports for tests and cross-module access
pub(crate) use event_store::*;
pub(crate) use hooks::{
    entry_is_cozmio, filter_cozmio_from_array, hook_array_has_cozmio, merge_hooks_into_settings,
    read_settings_local, validate_hook_exe_path, COZMIO_HOOK_MARKER,
};
pub(crate) use session_linker::{
    append_link_to_disk, ensure_trace_link_for_event,
    link_claude_session_to_cozmio_trace_with_method, load_links_from_disk, rewrite_links_to_disk,
    session_link_store, session_links_path,
};
pub(crate) use transcript::{
    classify_event_type, extract_message_content, extract_transcript_timestamp, import_state_store,
    import_states_path, load_import_states_from_disk, parse_transcript_line, redact_sensitive,
    save_import_state_to_disk, set_import_state, truncate_content,
};

pub fn ingest_hook_json(payload: serde_json::Value) -> Result<ClaudeCodeObserverStatus, String> {
    let event = parse_hook_event(payload)?;
    let linked_trace = ensure_trace_link_for_event(&event);
    let trace_id = linked_trace.as_deref().unwrap_or(&event.session_id);

    cozmio_core::traces::ledger::append_factual_event(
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
        log::debug!(
            "claude_code_observer received terminal hook event {}; consolidation trigger is handled by the desktop runtime",
            event.hook_event_name
        );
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
