use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeArtifactSummary {
    pub artifact_id: String,
    pub session_id: String,
    pub run_id: String,
    pub kind: String,
    pub mime: String,
    pub title: String,
    pub created_at: Option<String>,
    pub path: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeArtifact {
    pub summary: RuntimeArtifactSummary,
    pub text_preview: Option<String>,
}

pub fn list_runtime_artifacts(
    session_id: Option<&str>,
) -> Result<Vec<RuntimeArtifactSummary>, String> {
    if let Some(id) = session_id {
        validate_segment(id)?;
    }

    let root = sessions_root()?;
    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut artifacts = Vec::new();
    for session_entry in
        std::fs::read_dir(&root).map_err(|e| format!("read sessions failed: {e}"))?
    {
        let session_entry = session_entry.map_err(|e| format!("read session entry failed: {e}"))?;
        if !session_entry
            .file_type()
            .map(|kind| kind.is_dir())
            .unwrap_or(false)
        {
            continue;
        }
        let current_session = session_entry.file_name().to_string_lossy().to_string();
        if session_id.is_some_and(|wanted| wanted != current_session) {
            continue;
        }
        artifacts.extend(list_session_artifacts(
            &current_session,
            &session_entry.path(),
        )?);
    }

    artifacts.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    Ok(artifacts)
}

pub fn read_runtime_artifact(artifact_id: &str) -> Result<RuntimeArtifact, String> {
    let path = artifact_path_from_id(artifact_id)?;
    let summary = summary_from_path(&path)?;
    let text_preview = read_text_preview(&path)?;
    Ok(RuntimeArtifact {
        summary,
        text_preview,
    })
}

fn sessions_root() -> Result<PathBuf, String> {
    Ok(crate::runtime::config::data_root_dir()?.join("sessions"))
}

fn list_session_artifacts(
    session_id: &str,
    session_dir: &Path,
) -> Result<Vec<RuntimeArtifactSummary>, String> {
    let runs_dir = session_dir.join("runs");
    if !runs_dir.exists() {
        return Ok(Vec::new());
    }

    let mut artifacts = Vec::new();
    for entry in std::fs::read_dir(&runs_dir).map_err(|e| format!("read runs failed: {e}"))? {
        let entry = entry.map_err(|e| format!("read run entry failed: {e}"))?;
        let path = entry.path();
        if !entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(run_id) = name.strip_suffix(".artifacts") else {
            continue;
        };
        for artifact in
            std::fs::read_dir(&path).map_err(|e| format!("read artifact dir failed: {e}"))?
        {
            let artifact = artifact.map_err(|e| format!("read artifact failed: {e}"))?;
            if artifact
                .file_type()
                .map(|kind| kind.is_file())
                .unwrap_or(false)
            {
                artifacts.push(build_summary(session_id, run_id, &artifact.path())?);
            }
        }
    }
    Ok(artifacts)
}

fn build_summary(
    session_id: &str,
    run_id: &str,
    path: &Path,
) -> Result<RuntimeArtifactSummary, String> {
    let metadata =
        std::fs::metadata(path).map_err(|e| format!("read artifact metadata failed: {e}"))?;
    let title = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("artifact")
        .to_string();
    Ok(RuntimeArtifactSummary {
        artifact_id: artifact_id_for_path(path)?,
        session_id: session_id.to_string(),
        run_id: run_id.to_string(),
        kind: artifact_kind(path),
        mime: artifact_mime(path),
        title,
        created_at: metadata
            .modified()
            .ok()
            .map(chrono::DateTime::<chrono::Utc>::from)
            .map(|time| time.to_rfc3339()),
        path: path.to_string_lossy().into_owned(),
        size_bytes: metadata.len(),
    })
}

fn summary_from_path(path: &Path) -> Result<RuntimeArtifactSummary, String> {
    let sessions_root = sessions_root()?;
    let relative = path
        .strip_prefix(&sessions_root)
        .map_err(|_| "artifact path is outside sessions root".to_string())?;
    let parts: Vec<String> = relative
        .components()
        .map(|part| part.as_os_str().to_string_lossy().to_string())
        .collect();
    if parts.len() < 4 || parts[1] != "runs" {
        return Err("artifact path does not match runtime artifact shape".to_string());
    }
    let session_id = &parts[0];
    let run_id = parts[2]
        .strip_suffix(".artifacts")
        .ok_or_else(|| "artifact run directory is invalid".to_string())?;
    build_summary(session_id, run_id, path)
}

fn artifact_id_for_path(path: &Path) -> Result<String, String> {
    let sessions_root = sessions_root()?;
    let relative = path
        .strip_prefix(&sessions_root)
        .map_err(|_| "artifact path is outside sessions root".to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    Ok(relative)
}

fn artifact_path_from_id(artifact_id: &str) -> Result<PathBuf, String> {
    if artifact_id.contains("..") || artifact_id.starts_with('/') || artifact_id.contains('\\') {
        return Err("invalid runtime artifact id".to_string());
    }
    Ok(sessions_root()?.join(artifact_id))
}

fn read_text_preview(path: &Path) -> Result<Option<String>, String> {
    if !matches!(
        path.extension().and_then(|ext| ext.to_str()),
        Some("json" | "txt" | "md" | "jsonl")
    ) {
        return Ok(None);
    }
    let body = std::fs::read_to_string(path).map_err(|e| format!("read artifact failed: {e}"))?;
    Ok(Some(body.chars().take(4000).collect()))
}

fn artifact_kind(path: &Path) -> String {
    path.extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("file")
        .to_string()
}

fn artifact_mime(path: &Path) -> String {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("json") => "application/json",
        Some("jsonl") => "application/x-ndjson",
        Some("md") => "text/markdown",
        Some("txt") => "text/plain",
        _ => "application/octet-stream",
    }
    .to_string()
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
