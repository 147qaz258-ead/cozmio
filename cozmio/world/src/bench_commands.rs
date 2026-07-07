use std::path::{Path, PathBuf};

use serde::Serialize;

pub const WORLDBENCH_SERVER_URL: &str = "http://127.0.0.1:8765/";

#[derive(Debug, Clone, Serialize)]
pub struct WorldbenchStatus {
    pub latest_artifact_root: String,
    pub manifest_exists: bool,
    pub latest_run_id: Option<String>,
    pub server_url: String,
}

#[tauri::command]
pub fn worldbench_latest_artifact_root() -> Result<String, String> {
    Ok(latest_artifact_root().to_string_lossy().into_owned())
}

#[tauri::command]
pub fn worldbench_status() -> Result<WorldbenchStatus, String> {
    Ok(status_for_root(&latest_artifact_root()))
}

/// Placeholder: opening the Worldbench lab window requires the Tauri runtime.
/// The actual Tauri command is registered in src-tauri. This function provides
/// the non-Tauri entry point for library consumers.
#[tauri::command]
pub fn open_worldbench_lab() -> Result<(), String> {
    Err(String::from(
        "open_worldbench_lab requires the Tauri runtime; \
         call the Tauri command from src-tauri instead",
    ))
}

fn status_for_root(root: &Path) -> WorldbenchStatus {
    let manifest = root.join("worldbench_replay_manifest.json");
    WorldbenchStatus {
        latest_artifact_root: root.to_string_lossy().into_owned(),
        manifest_exists: manifest.exists(),
        latest_run_id: read_manifest_run_id(&manifest),
        server_url: WORLDBENCH_SERVER_URL.to_string(),
    }
}

fn latest_artifact_root() -> PathBuf {
    repo_root()
        .join("verification")
        .join("worldbench")
        .join("latest")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn read_manifest_run_id(manifest: &Path) -> Option<String> {
    let content = std::fs::read_to_string(manifest).ok()?;
    let json: serde_json::Value = serde_json::from_str(&content).ok()?;
    json.get("run_id")
        .and_then(|value| value.as_str())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_reads_manifest_run_id_without_health_score() {
        let temp = tempfile::tempdir().expect("tempdir");
        std::fs::write(
            temp.path().join("worldbench_replay_manifest.json"),
            r#"{"run_id":"wb-test-1"}"#,
        )
        .expect("write manifest");

        let status = status_for_root(temp.path());

        assert!(status.manifest_exists);
        assert_eq!(status.latest_run_id.as_deref(), Some("wb-test-1"));
        let json = serde_json::to_value(status).expect("serialize status");
        assert!(json.get("health_score").is_none());
        assert!(json.get("server_url").is_some());
    }
}
