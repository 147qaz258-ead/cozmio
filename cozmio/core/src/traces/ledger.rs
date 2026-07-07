use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::{OnceLock, RwLock};

/// Mutex to serialize tests that touch the env var / disk state.
/// Shared across modules that write to the trace ledger disk file in tests.
pub static DISK_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const MAX_TRACE_EVENTS: usize = 500;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TraceEvent {
    pub trace_id: Option<String>,
    pub session_id: Option<String>,
    pub event_kind: String,
    pub source: String,
    pub timestamp: i64,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TraceEventInput {
    pub trace_id: Option<String>,
    pub session_id: Option<String>,
    pub event_kind: String,
    pub source: String,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub detail: Option<String>,
}

/// Returns the path to the trace-events JSONL file.
///
/// If the `COZMIO_TRACE_LEDGER_DIR` environment variable is set (used in tests),
/// the file is placed under that directory instead of the default data dir.
fn trace_ledger_path() -> PathBuf {
    if let Ok(dir) = std::env::var("COZMIO_TRACE_LEDGER_DIR") {
        return PathBuf::from(dir).join("trace-events.jsonl");
    }
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("output")
        .join("logs")
        .join("trace")
        .join("trace-events.jsonl")
}

/// Load events from the JSONL file on disk. Returns an empty Vec on any error.
fn load_events_from_disk() -> Vec<TraceEvent> {
    let path = trace_ledger_path();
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
        if let Ok(event) = serde_json::from_str::<TraceEvent>(trimmed) {
            events.push(event);
        }
    }
    // Enforce MAX_TRACE_EVENTS on load: keep only the most recent entries
    if events.len() > MAX_TRACE_EVENTS {
        let drop_count = events.len() - MAX_TRACE_EVENTS;
        events.drain(0..drop_count);
    }
    events
}

/// Append a single event line to the JSONL file on disk.
fn append_event_to_disk(event: &TraceEvent) -> Result<(), String> {
    let path = trace_ledger_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create output/logs/trace directory: {e}"))?;
    }
    let json =
        serde_json::to_string(event).map_err(|e| format!("JSON serialization failed: {e}"))?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("failed to open trace-events.jsonl: {e}"))?;
    writeln!(file, "{}", json).map_err(|e| format!("failed to write trace event: {e}"))?;
    Ok(())
}

/// Rewrite the JSONL file with the current in-memory events (for truncation).
fn rewrite_disk_events(events: &[TraceEvent]) -> Result<(), String> {
    let path = trace_ledger_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create output/logs/trace directory: {e}"))?;
    }
    let mut content = String::new();
    for event in events {
        let json =
            serde_json::to_string(event).map_err(|e| format!("JSON serialization failed: {e}"))?;
        content.push_str(&json);
        content.push('\n');
    }
    fs::write(&path, content).map_err(|e| format!("failed to rewrite trace-events.jsonl: {e}"))?;
    Ok(())
}

fn ledger() -> &'static RwLock<Vec<TraceEvent>> {
    static LEDGER: OnceLock<RwLock<Vec<TraceEvent>>> = OnceLock::new();
    LEDGER.get_or_init(|| {
        let events = load_events_from_disk();
        RwLock::new(events)
    })
}

pub fn append_trace_event(input: TraceEventInput) -> Result<TraceEvent, String> {
    validate_event_kind(&input.event_kind)?;
    let event = TraceEvent {
        trace_id: input.trace_id,
        session_id: input.session_id,
        event_kind: input.event_kind,
        source: input.source,
        timestamp: chrono::Utc::now().timestamp(),
        window_title: input.window_title,
        process_name: input.process_name,
        detail: input.detail,
    };

    let mut events = ledger()
        .write()
        .map_err(|_| String::from("trace ledger lock poisoned"))?;
    events.push(event.clone());
    if events.len() > MAX_TRACE_EVENTS {
        let drop_count = events.len() - MAX_TRACE_EVENTS;
        events.drain(0..drop_count);
        // Rewrite disk file to reflect truncated state
        rewrite_disk_events(&events)?;
    } else {
        // Normal append: just add the new event line
        append_event_to_disk(&event)?;
    }
    Ok(event)
}

pub fn append_factual_event(
    event_kind: &str,
    trace_id: Option<&str>,
    session_id: Option<&str>,
    source: &str,
    window_title: Option<&str>,
    process_name: Option<&str>,
    detail: Option<&str>,
) {
    if let Err(error) = append_trace_event(TraceEventInput {
        trace_id: trace_id.map(str::to_string),
        session_id: session_id.map(str::to_string),
        event_kind: event_kind.to_string(),
        source: source.to_string(),
        window_title: window_title.map(str::to_string),
        process_name: process_name.map(str::to_string),
        detail: detail.map(str::to_string),
    }) {
        log::warn!(
            "Failed to append trace event kind={}: {}",
            event_kind,
            error
        );
    }
}

pub fn list_events(trace_id: Option<&str>) -> Result<Vec<TraceEvent>, String> {
    let events = ledger()
        .read()
        .map_err(|_| String::from("trace ledger lock poisoned"))?;
    Ok(events
        .iter()
        .filter(|event| match trace_id {
            Some(trace_id) => event.trace_id.as_deref() == Some(trace_id),
            None => true,
        })
        .cloned()
        .collect())
}

pub fn validate_event_kind(event_kind: &str) -> Result<(), String> {
    const ALLOWED: &[&str] = &[
        "observation",
        "model_output",
        "popup_tool_call",
        "popup_displayed",
        "user_confirmation",
        "user_cancel",
        "user_dismiss",
        "relay_dispatch",
        "relay_progress",
        "relay_result",
        "relay_error",
        "claude_code_hook",
        "self_iteration_proposal",
        "shadow_proposal_created",
        "shadow_proposal_accepted",
        "shadow_proposal_rejected",
        "shadow_proposal_converted",
        "shadow_eval_case_created",
        "behavior_eval_run",
        "session_linked",
    ];
    const FORBIDDEN: &[&str] = &[
        "is_oscillating",
        "just_arrived",
        "last_switch_direction",
        "stuck",
        "not_stuck",
        "task_stage",
        "intent",
        "semantic",
    ];

    let normalized = event_kind.trim();
    if !ALLOWED.contains(&normalized) {
        return Err(format!("unsupported trace event kind: {normalized}"));
    }

    let lower = normalized.to_ascii_lowercase();
    if FORBIDDEN.iter().any(|term| lower.contains(term)) {
        return Err(format!("semantic trace event kind rejected: {normalized}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    // Re-export the shared disk test lock
    pub use super::DISK_TEST_LOCK;

    #[test]
    fn trace_event_whitelist_accepts_facts() {
        validate_event_kind("relay_dispatch").unwrap();
        validate_event_kind("model_output").unwrap();
    }

    #[test]
    fn trace_event_whitelist_rejects_semantic_labels() {
        assert!(validate_event_kind("stuck").is_err());
        assert!(validate_event_kind("task_stage").is_err());
        assert!(validate_event_kind("is_oscillating").is_err());
    }

    #[test]
    fn persistence_roundtrip_write_and_reload() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        // Point the ledger at the temp directory
        std::env::set_var("COZMIO_TRACE_LEDGER_DIR", &dir_path);

        // Write events to disk via the helper functions
        let event1 = TraceEvent {
            trace_id: Some("t1".to_string()),
            session_id: Some("s1".to_string()),
            event_kind: "observation".to_string(),
            source: "test".to_string(),
            timestamp: 1000,
            window_title: Some("Window A".to_string()),
            process_name: Some("proc_a".to_string()),
            detail: Some("detail1".to_string()),
        };
        let event2 = TraceEvent {
            trace_id: Some("t1".to_string()),
            session_id: Some("s1".to_string()),
            event_kind: "model_output".to_string(),
            source: "test".to_string(),
            timestamp: 1001,
            window_title: Some("Window A".to_string()),
            process_name: Some("proc_a".to_string()),
            detail: Some("detail2".to_string()),
        };

        append_event_to_disk(&event1).expect("append event1 failed");
        append_event_to_disk(&event2).expect("append event2 failed");

        // Simulate reload: read events from disk
        let loaded = load_events_from_disk();
        assert_eq!(
            loaded.len(),
            2,
            "expected 2 events on disk, got {}",
            loaded.len()
        );
        assert_eq!(loaded[0], event1);
        assert_eq!(loaded[1], event2);

        // Clean up env var
        std::env::remove_var("COZMIO_TRACE_LEDGER_DIR");
    }

    #[test]
    fn persistence_max_events_truncation_on_disk() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_TRACE_LEDGER_DIR", &dir_path);

        // Write MAX_TRACE_EVENTS + 10 events
        let mut events = Vec::new();
        for i in 0..(MAX_TRACE_EVENTS + 10) {
            let event = TraceEvent {
                trace_id: None,
                session_id: None,
                event_kind: "observation".to_string(),
                source: "test".to_string(),
                timestamp: i as i64,
                window_title: None,
                process_name: None,
                detail: None,
            };
            append_event_to_disk(&event).expect("append failed");
            events.push(event);
        }

        // Load should truncate to MAX_TRACE_EVENTS (keeping last entries)
        let loaded = load_events_from_disk();
        assert_eq!(
            loaded.len(),
            MAX_TRACE_EVENTS,
            "expected {} events after truncation, got {}",
            MAX_TRACE_EVENTS,
            loaded.len()
        );
        // The first 10 events should have been dropped
        assert_eq!(loaded[0].timestamp, 10);

        std::env::remove_var("COZMIO_TRACE_LEDGER_DIR");
    }

    #[test]
    fn persistence_empty_file_returns_empty_vec() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_TRACE_LEDGER_DIR", &dir_path);

        // No file exists yet
        let loaded = load_events_from_disk();
        assert!(loaded.is_empty());

        std::env::remove_var("COZMIO_TRACE_LEDGER_DIR");
    }

    #[test]
    fn persistence_rewrite_disk_events() {
        let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tmp = tempfile::tempdir().expect("failed to create temp dir");
        let dir_path = tmp.path().to_path_buf();

        std::env::set_var("COZMIO_TRACE_LEDGER_DIR", &dir_path);

        // Write some events, then rewrite with fewer
        let event1 = TraceEvent {
            trace_id: None,
            session_id: None,
            event_kind: "observation".to_string(),
            source: "test".to_string(),
            timestamp: 100,
            window_title: None,
            process_name: None,
            detail: None,
        };
        let event2 = TraceEvent {
            trace_id: None,
            session_id: None,
            event_kind: "model_output".to_string(),
            source: "test".to_string(),
            timestamp: 200,
            window_title: None,
            process_name: None,
            detail: None,
        };
        let event3 = TraceEvent {
            trace_id: None,
            session_id: None,
            event_kind: "relay_dispatch".to_string(),
            source: "test".to_string(),
            timestamp: 300,
            window_title: None,
            process_name: None,
            detail: None,
        };

        append_event_to_disk(&event1).unwrap();
        append_event_to_disk(&event2).unwrap();
        append_event_to_disk(&event3).unwrap();

        // Rewrite keeping only event2 and event3 (simulating truncation)
        rewrite_disk_events(&[event2.clone(), event3.clone()]).unwrap();

        let loaded = load_events_from_disk();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0], event2);
        assert_eq!(loaded[1], event3);

        std::env::remove_var("COZMIO_TRACE_LEDGER_DIR");
    }
}
