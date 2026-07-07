//! Runtime event manifest: reads canonical RunEvent JSONL files from disk
//! and returns normalized RuntimeEvent structs with cursor-based pagination.

use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeEvent {
    pub seq: u64,
    pub timestamp_ms: i64,
    pub timestamp: String,
    pub session_id: String,
    pub run_id: String,
    pub turn_id: String,
    pub actor: String,
    pub kind: String,
    pub status: String,
    pub payload_ref: Option<serde_json::Value>,
    pub source_ref: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeEventPage {
    pub events: Vec<RuntimeEvent>,
    pub next_seq: Option<u64>,
    pub truncated: bool,
}

const DEFAULT_LIMIT: usize = 200;
const MAX_LIMIT: usize = 500;

pub fn runtime_list_events(
    session_id: &str,
    run_id: Option<&str>,
    from_seq: Option<u64>,
    limit: Option<usize>,
) -> Result<RuntimeEventPage, String> {
    validate_segment(session_id)?;

    let limit = limit.unwrap_or(DEFAULT_LIMIT).min(MAX_LIMIT);
    let sessions_root = sessions_root()?;
    let session_dir = sessions_root.join(session_id);

    if !session_dir.exists() {
        return Err(format!("runtime session not found: {session_id}"));
    }

    let runs_dir = session_dir.join("runs");
    if !runs_dir.exists() {
        return Ok(RuntimeEventPage {
            events: Vec::new(),
            next_seq: None,
            truncated: false,
        });
    }

    let run_files = collect_run_files(&runs_dir, run_id)?;

    let mut events = Vec::new();
    let mut last_seq: u64 = 0;
    let mut truncated = false;

    for path in &run_files {
        let file = std::fs::File::open(path).map_err(|e| format!("open run file failed: {e}"))?;
        let reader = BufReader::new(file);

        for line in reader.lines() {
            let line = line.map_err(|e| format!("read run line failed: {e}"))?;
            if line.trim().is_empty() {
                continue;
            }

            let raw: serde_json::Value =
                serde_json::from_str(&line).map_err(|e| format!("parse run event failed: {e}"))?;

            let seq = raw.get("seq").and_then(|v| v.as_u64()).unwrap_or(0);

            last_seq = seq;

            if let Some(from) = from_seq {
                if seq < from {
                    continue;
                }
            }

            if events.len() >= limit {
                truncated = true;
                break;
            }

            events.push(project_runtime_event(&raw));
        }

        if truncated {
            break;
        }
    }

    let next_seq = if truncated || !run_files.is_empty() {
        Some(last_seq + 1)
    } else {
        None
    };

    Ok(RuntimeEventPage {
        events,
        next_seq,
        truncated,
    })
}

fn project_runtime_event(raw: &serde_json::Value) -> RuntimeEvent {
    RuntimeEvent {
        seq: raw.get("seq").and_then(|v| v.as_u64()).unwrap_or(0),
        timestamp_ms: raw
            .get("timestamp_ms")
            .and_then(|v| v.as_i64())
            .unwrap_or(0),
        timestamp: raw
            .get("timestamp")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        session_id: raw
            .get("thread_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        run_id: raw
            .get("run_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        turn_id: raw
            .get("turn_id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        actor: raw
            .get("actor")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        kind: raw
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        status: raw
            .get("status")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        payload_ref: raw.get("payload_ref").cloned(),
        source_ref: raw.get("source_ref").cloned(),
    }
}

fn collect_run_files(
    runs_dir: &std::path::Path,
    run_id: Option<&str>,
) -> Result<Vec<PathBuf>, String> {
    if !runs_dir.exists() {
        return Ok(Vec::new());
    }

    let mut files = Vec::new();
    for entry in std::fs::read_dir(runs_dir).map_err(|e| format!("read runs dir failed: {e}"))? {
        let entry = entry.map_err(|e| format!("read run entry failed: {e}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();

        if let Some(wanted) = run_id {
            if stem != wanted {
                continue;
            }
        }

        files.push(path);
    }

    files.sort();
    Ok(files)
}

fn sessions_root() -> Result<PathBuf, String> {
    Ok(crate::runtime::config::data_root_dir()?.join("sessions"))
}

fn validate_segment(value: &str) -> Result<(), String> {
    let valid = !value.is_empty()
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
    if valid {
        Ok(())
    } else {
        Err("invalid runtime session id".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_event_fields_are_mechanical() {
        let event = RuntimeEvent {
            seq: 0,
            timestamp_ms: 0,
            timestamp: String::new(),
            session_id: String::new(),
            run_id: String::new(),
            turn_id: String::new(),
            actor: String::new(),
            kind: String::new(),
            status: String::new(),
            payload_ref: None,
            source_ref: None,
        };
        assert_eq!(event.kind, "");
        assert_eq!(event.status, "");
        // No forbidden fields: importance, urgency, user_intent, task_stage
        assert_eq!(event.seq, 0);
    }
}
