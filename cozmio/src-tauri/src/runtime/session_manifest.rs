use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeSessionSummary {
    pub session_id: String,
    pub capability_id: String,
    pub provider: String,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub status: String,
    pub title: String,
    pub event_count: usize,
    pub artifact_count: usize,
    pub last_event_id: Option<String>,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeSessionDetail {
    pub summary: RuntimeSessionSummary,
    pub runs: Vec<RuntimeRunSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeRunSummary {
    pub run_id: String,
    pub path: String,
    pub event_count: usize,
    pub artifact_count: usize,
    pub first_event_at: Option<String>,
    pub last_event_at: Option<String>,
    pub terminal_status: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SessionRecord {
    thread_id: String,
    created_at: Option<String>,
    actor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct RunEventLine {
    timestamp: Option<String>,
    seq: Option<u64>,
    kind: Option<String>,
    status: Option<String>,
}

pub fn list_runtime_sessions() -> Result<Vec<RuntimeSessionSummary>, String> {
    let root = sessions_root()?;
    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut sessions = Vec::new();
    for entry in std::fs::read_dir(&root).map_err(|e| format!("read sessions root failed: {e}"))? {
        let entry = entry.map_err(|e| format!("read session entry failed: {e}"))?;
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        if let Some(summary) = read_session_summary(&entry.path())? {
            sessions.push(summary);
        }
    }

    sessions.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
    Ok(sessions)
}

pub fn get_runtime_session(session_id: &str) -> Result<RuntimeSessionDetail, String> {
    validate_session_id(session_id)?;
    let session_dir = sessions_root()?.join(session_id);
    if !session_dir.exists() {
        return Err(format!("runtime session not found: {session_id}"));
    }
    let summary = read_session_summary(&session_dir)?
        .ok_or_else(|| format!("runtime session is unreadable: {session_id}"))?;
    let runs = read_runs(&session_dir)?;
    Ok(RuntimeSessionDetail { summary, runs })
}

fn sessions_root() -> Result<PathBuf, String> {
    Ok(crate::runtime::config::data_root_dir()?.join("sessions"))
}

fn read_session_summary(session_dir: &Path) -> Result<Option<RuntimeSessionSummary>, String> {
    let session_id = match session_dir.file_name().and_then(|name| name.to_str()) {
        Some(value) => value.to_string(),
        None => return Ok(None),
    };
    let record = read_session_record(session_dir);
    let runs = read_runs(session_dir)?;
    let event_count = runs.iter().map(|run| run.event_count).sum();
    let artifact_count = runs.iter().map(|run| run.artifact_count).sum();
    let updated_at = latest_run_time(&runs).or_else(|| dir_modified_at(session_dir));
    let provider = record
        .as_ref()
        .and_then(|item| item.actor.clone())
        .unwrap_or_else(|| provider_from_session_id(&session_id).to_string());
    let capability_id = capability_from_provider(&provider).to_string();
    let title = format!("{} · {}", capability_id, session_id);

    Ok(Some(RuntimeSessionSummary {
        session_id: record
            .as_ref()
            .map(|item| item.thread_id.clone())
            .unwrap_or(session_id),
        capability_id,
        provider,
        created_at: record.and_then(|item| item.created_at),
        updated_at,
        status: terminal_status(&runs),
        title,
        event_count,
        artifact_count,
        last_event_id: last_event_id(&runs),
        path: session_dir.to_string_lossy().into_owned(),
    }))
}

fn read_session_record(session_dir: &Path) -> Option<SessionRecord> {
    let path = session_dir.join("session.json");
    let body = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&body).ok()
}

fn read_runs(session_dir: &Path) -> Result<Vec<RuntimeRunSummary>, String> {
    let runs_dir = session_dir.join("runs");
    if !runs_dir.exists() {
        return Ok(Vec::new());
    }

    let mut runs = Vec::new();
    for entry in std::fs::read_dir(&runs_dir).map_err(|e| format!("read runs dir failed: {e}"))? {
        let entry = entry.map_err(|e| format!("read run entry failed: {e}"))?;
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("jsonl") {
            continue;
        }
        runs.push(read_run_summary(&runs_dir, &path));
    }
    runs.sort_by(|a, b| b.last_event_at.cmp(&a.last_event_at));
    Ok(runs)
}

fn read_run_summary(runs_dir: &Path, path: &Path) -> RuntimeRunSummary {
    let run_id = path
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("unknown")
        .to_string();
    let mut event_count = 0;
    let mut first_event_at = None;
    let mut last_event_at = None;
    let mut terminal_status = None;

    if let Ok(body) = std::fs::read_to_string(path) {
        for line in body.lines() {
            if line.trim().is_empty() {
                continue;
            }
            event_count += 1;
            if let Ok(event) = serde_json::from_str::<RunEventLine>(line) {
                if first_event_at.is_none() {
                    first_event_at = event.timestamp.clone();
                }
                last_event_at = event.timestamp;
                if event.kind.as_deref() == Some("run_end") {
                    terminal_status = event.status;
                }
            }
        }
    }

    RuntimeRunSummary {
        run_id: run_id.clone(),
        path: path.to_string_lossy().into_owned(),
        event_count,
        artifact_count: artifact_count_for_run(runs_dir, &run_id),
        first_event_at,
        last_event_at,
        terminal_status,
    }
}

fn artifact_count_for_run(runs_dir: &Path, run_id: &str) -> usize {
    let artifact_dir = runs_dir.join(format!("{run_id}.artifacts"));
    std::fs::read_dir(artifact_dir)
        .map(|items| items.filter_map(Result::ok).count())
        .unwrap_or(0)
}

fn provider_from_session_id(session_id: &str) -> &str {
    if session_id.starts_with("session_") {
        "runtime"
    } else {
        "legacy_session"
    }
}

fn capability_from_provider(provider: &str) -> &str {
    match provider {
        "memory_curator" => "memory.curator",
        "recall_agent" | "recall" => "assistant.recall",
        "executor" | "executors" => "executor.session",
        "hardware_pebble" => "hardware.pebble",
        _ => "runtime.session",
    }
}

fn latest_run_time(runs: &[RuntimeRunSummary]) -> Option<String> {
    runs.iter()
        .filter_map(|run| run.last_event_at.clone())
        .max()
}

fn terminal_status(runs: &[RuntimeRunSummary]) -> String {
    runs.iter()
        .find_map(|run| run.terminal_status.clone())
        .unwrap_or_else(|| {
            if runs.is_empty() {
                "empty".to_string()
            } else {
                "open".to_string()
            }
        })
}

fn last_event_id(runs: &[RuntimeRunSummary]) -> Option<String> {
    runs.first()
        .map(|run| format!("{}:{}", run.run_id, run.event_count.saturating_sub(1)))
}

fn dir_modified_at(path: &Path) -> Option<String> {
    std::fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok())
        .map(chrono::DateTime::<chrono::Utc>::from)
        .map(|time| time.to_rfc3339())
}

fn validate_session_id(session_id: &str) -> Result<(), String> {
    let valid = !session_id.is_empty()
        && session_id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-');
    if valid {
        Ok(())
    } else {
        Err("invalid runtime session id".to_string())
    }
}
