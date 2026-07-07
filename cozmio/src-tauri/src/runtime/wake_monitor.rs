use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct WakeObservationRecord {
    pub schema_version: Option<String>,
    pub event_id: String,
    pub decision_id: Option<String>,
    pub evidence_kind: Option<String>,
    pub source: Option<String>,
    pub captured_at: Option<String>,
    pub raw_text_snippet: Option<String>,
    pub winner_anchor_id: Option<String>,
    pub decision_type: Option<String>,
    #[serde(default)]
    pub ranked_anchor_ids: Vec<String>,
    pub null_anchor_position: Option<u64>,
    pub reason_text: Option<String>,
    pub surface_message: Option<String>,
    #[serde(default)]
    pub evidence_refs: Vec<String>,
    #[serde(default)]
    pub artifact_refs: Map<String, Value>,
    pub created_at: Option<String>,
    pub latency_ms: Option<f64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WakeArtifactStatus {
    pub path: String,
    pub exists: bool,
    pub size_bytes: Option<u64>,
    pub modified_at: Option<String>,
    pub parse_error: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct WakeMonitorMetrics {
    pub generated_at: String,
    pub artifact_root: String,
    pub artifact_root_exists: bool,
    pub shadow_log: WakeArtifactStatus,
    pub wake_decisions: WakeArtifactStatus,
    pub shadow_metrics: WakeArtifactStatus,
    pub wake_observer_metrics: WakeArtifactStatus,
    pub summary: Map<String, Value>,
}

#[tauri::command]
pub fn wake_monitor_recent(limit: Option<usize>) -> Result<Vec<WakeObservationRecord>, String> {
    read_recent_records(&wake_mainline_artifact_root(), limit.unwrap_or(50))
}

#[tauri::command]
pub fn wake_monitor_detail(event_id: String) -> Result<WakeObservationRecord, String> {
    read_detail_record(&wake_mainline_artifact_root(), &event_id)
}

#[tauri::command]
pub fn wake_monitor_metrics() -> Result<WakeMonitorMetrics, String> {
    read_metrics(&wake_mainline_artifact_root())
}

pub fn wake_mainline_artifact_root() -> PathBuf {
    source_repo_root()
        .join("latent_world_core")
        .join("artifacts")
        .join("wake_mainline")
}

fn source_repo_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or(manifest_dir)
}

fn read_recent_records(
    artifact_root: &Path,
    limit: usize,
) -> Result<Vec<WakeObservationRecord>, String> {
    let records = read_wake_decisions(artifact_root)?;
    if records.len() <= limit {
        return Ok(records);
    }
    let start = records.len().saturating_sub(limit);
    Ok(records[start..].to_vec())
}

fn read_detail_record(
    artifact_root: &Path,
    event_id: &str,
) -> Result<WakeObservationRecord, String> {
    read_wake_decisions(artifact_root)?
        .into_iter()
        .find(|record| record.event_id == event_id)
        .ok_or_else(|| format!("wake event not found: {event_id}"))
}

fn read_wake_decisions(artifact_root: &Path) -> Result<Vec<WakeObservationRecord>, String> {
    let path = artifact_root.join("wake_decisions.jsonl");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let content =
        fs::read_to_string(&path).map_err(|error| format!("read {}: {}", path.display(), error))?;
    let mut records = Vec::new();
    for (index, line) in content.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let record = serde_json::from_str::<WakeObservationRecord>(trimmed)
            .map_err(|error| format!("parse {} line {}: {}", path.display(), index + 1, error))?;
        records.push(record);
    }
    Ok(records)
}

fn read_metrics(artifact_root: &Path) -> Result<WakeMonitorMetrics, String> {
    let shadow_metrics_path = artifact_root.join("shadow_metrics.json");
    let observer_metrics_path = artifact_root.join("wake_observer_metrics.json");
    let mut summary = Map::new();
    let shadow_parse_error = merge_json_file(&shadow_metrics_path, &mut summary);
    let observer_parse_error = merge_json_file(&observer_metrics_path, &mut summary);

    Ok(WakeMonitorMetrics {
        generated_at: Utc::now().to_rfc3339(),
        artifact_root: display_path(artifact_root),
        artifact_root_exists: artifact_root.exists(),
        shadow_log: artifact_status(artifact_root.join("shadow_log.jsonl"), None),
        wake_decisions: artifact_status(artifact_root.join("wake_decisions.jsonl"), None),
        shadow_metrics: artifact_status(shadow_metrics_path, shadow_parse_error),
        wake_observer_metrics: artifact_status(observer_metrics_path, observer_parse_error),
        summary,
    })
}

fn merge_json_file(path: &Path, summary: &mut Map<String, Value>) -> Option<String> {
    if !path.exists() {
        return None;
    }
    match fs::read_to_string(path) {
        Ok(content) => match serde_json::from_str::<Value>(&content) {
            Ok(Value::Object(map)) => {
                for (key, value) in map {
                    summary.insert(key, value);
                }
                None
            }
            Ok(_) => Some("metrics root is not an object".to_string()),
            Err(error) => Some(error.to_string()),
        },
        Err(error) => Some(error.to_string()),
    }
}

fn artifact_status(path: PathBuf, parse_error: Option<String>) -> WakeArtifactStatus {
    let metadata = fs::metadata(&path).ok();
    WakeArtifactStatus {
        path: display_path(&path),
        exists: metadata.is_some(),
        size_bytes: metadata.as_ref().map(fs::Metadata::len),
        modified_at: metadata
            .and_then(|meta| meta.modified().ok())
            .map(|time| DateTime::<Utc>::from(time).to_rfc3339()),
        parse_error,
    }
}

fn display_path(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn artifact_root_points_to_latent_world_core() {
        let path = wake_mainline_artifact_root();
        assert!(path.to_string_lossy().contains("latent_world_core"));
        assert!(path.to_string_lossy().contains("wake_mainline"));
    }

    #[test]
    fn missing_artifact_dir_returns_empty_records() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing");
        let records = read_recent_records(&missing, 20).unwrap();
        assert!(records.is_empty());
    }

    #[test]
    fn reads_records_and_metrics_from_artifact_dir() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        fs::write(
            root.join("wake_decisions.jsonl"),
            r#"{"event_id":"evt-1","winner_anchor_id":"A1","decision_type":"surface","ranked_anchor_ids":["A1","NULL"],"reason_text":"ok"}"#,
        )
        .unwrap();
        fs::write(
            root.join("shadow_metrics.json"),
            r#"{"real_events_processed":1,"errors":0}"#,
        )
        .unwrap();

        let records = read_recent_records(root, 20).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].event_id, "evt-1");

        let metrics = read_metrics(root).unwrap();
        assert!(metrics.wake_decisions.exists);
        assert_eq!(
            metrics.summary.get("real_events_processed"),
            Some(&Value::from(1))
        );
    }
}
