use std::collections::{HashMap, HashSet};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use super::types::*;

pub(crate) fn session_links_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_SESSION_LINKS_DIR") {
        return PathBuf::from(dir).join("session-links.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("session-links")
        .join("session-links.jsonl")
}

pub(crate) fn session_link_store() -> &'static RwLock<HashMap<String, String>> {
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

pub(crate) fn load_links_from_disk() -> Vec<SessionLink> {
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

pub(crate) fn append_link_to_disk(link: &SessionLink) -> Result<(), String> {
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

pub(crate) fn rewrite_links_to_disk(links: &[SessionLink]) -> Result<(), String> {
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

pub(crate) fn link_claude_session_to_cozmio_trace_with_method(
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
    cozmio_core::traces::ledger::append_factual_event(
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

pub(crate) fn ensure_trace_link_for_event(event: &ClaudeCodeHookEvent) -> Option<String> {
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
    let events = cozmio_core::traces::ledger::list_events(None).ok()?;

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
