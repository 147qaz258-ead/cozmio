pub use super::types::ExecutorEvent;

use super::discovery::now_ms;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static EVENTS: OnceLock<Mutex<Vec<ExecutorEvent>>> = OnceLock::new();

fn events() -> &'static Mutex<Vec<ExecutorEvent>> {
    EVENTS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn executor_data_root() -> PathBuf {
    if let Ok(value) = std::env::var("COZMIO_EXECUTOR_REGISTRY_ROOT") {
        return PathBuf::from(value);
    }
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio")
        .join("output")
        .join("logs")
        .join("executors")
}

pub fn events_path() -> PathBuf {
    executor_data_root().join("events.jsonl")
}

pub fn record_summon_event(adapter_id: &str, accepted: bool, detail: &str) -> ExecutorEvent {
    record_event(ExecutorEvent {
        event_id: String::new(),
        adapter_id: adapter_id.to_string(),
        event_kind: String::from("summon"),
        timestamp_ms: 0,
        process_ref: None,
        session_id: None,
        status: if accepted {
            String::from("accepted")
        } else {
            String::from("unsupported")
        },
        detail: Some(detail.to_string()),
        artifact_ref: None,
    })
}

pub fn record_event(mut event: ExecutorEvent) -> ExecutorEvent {
    let timestamp_ms = now_ms();
    if event.timestamp_ms == 0 {
        event.timestamp_ms = timestamp_ms;
    }
    if event.event_id.trim().is_empty() {
        event.event_id = format!(
            "{}-{}-{}",
            event.adapter_id, event.event_kind, event.timestamp_ms
        );
    }
    if let Ok(mut guard) = events().lock() {
        guard.push(event.clone());
    }
    if let Err(error) = append_event_to_disk(&event) {
        log::warn!("executor event ledger write failed: {error}");
    }
    event
}

pub fn read_events(adapter_id: Option<&str>, limit: Option<usize>) -> Vec<ExecutorEvent> {
    let mut values = read_events_from_disk();
    if values.is_empty() {
        values = events()
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default();
    }
    if let Some(adapter) = adapter_id {
        values.retain(|event| event.adapter_id == adapter);
    }
    values.sort_by_key(|event| event.timestamp_ms);
    values.reverse();
    if let Some(max) = limit {
        values.truncate(max);
    }
    values
}

pub fn list_events() -> Vec<ExecutorEvent> {
    read_events(None, None)
}

fn append_event_to_disk(event: &ExecutorEvent) -> Result<(), String> {
    let path = events_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .map_err(|error| error.to_string())?;
    let line = serde_json::to_string(event).map_err(|error| error.to_string())?;
    file.write_all(line.as_bytes())
        .and_then(|_| file.write_all(b"\n"))
        .map_err(|error| error.to_string())
}

fn read_events_from_disk() -> Vec<ExecutorEvent> {
    let path = events_path();
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(_) => return Vec::new(),
    };
    BufReader::new(file)
        .lines()
        .map_while(Result::ok)
        .filter_map(|line| serde_json::from_str::<ExecutorEvent>(&line).ok())
        .collect()
}

pub fn clear_memory_cache_for_tests() {
    if let Ok(mut guard) = events().lock() {
        guard.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_ledger_writes_and_reads_jsonl() {
        let root = tempfile::tempdir().expect("temp dir");
        std::env::set_var("COZMIO_EXECUTOR_REGISTRY_ROOT", root.path());
        clear_memory_cache_for_tests();
        let event = record_summon_event("codex", true, "fixture launch");
        let events = read_events(Some("codex"), Some(10));
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].event_id, event.event_id);
        assert!(events_path().exists());
        std::env::remove_var("COZMIO_EXECUTOR_REGISTRY_ROOT");
    }
}
