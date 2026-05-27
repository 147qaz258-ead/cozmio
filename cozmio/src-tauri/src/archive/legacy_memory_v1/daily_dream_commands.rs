//! Tauri commands for daily dream review lifecycle (RP-DD3).
//!
//! list / accept / reject daily dream proposals from disk.

use crate::archive::legacy_memory_v1::daily_dream::{DailyDreamLifecycle, DailyDreamMeta};
use cozmio_memory::agent_memory::{AgentMemoryStore, MemoryWrite};
use cozmio_memory::Database;

/// Open the shared memory database.
fn open_memory_db() -> Result<Database, String> {
    let path = Database::memory_dir().join("cozmio.db");
    Database::new(&path).map_err(|e| e.to_string())
}

/// Base directory for daily dream artifacts.
fn dream_base_dir() -> std::path::PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| std::path::PathBuf::from("."))
        .join("cozmio")
        .join("daily_dream")
}

/// DTO for a daily dream artifact listing
#[derive(Debug, Clone, serde::Serialize)]
pub struct DailyDreamArtifactDto {
    pub artifact_id: String,
    pub date: String,
    pub body: String,
    pub source_refs: Vec<String>,
    pub lifecycle: String,
    pub created_at: i64,
    pub meta_path: String,
    pub artifact_path: String,
}

/// Find a DailyDreamMeta by artifact_id in the dream base directory.
fn find_meta_by_artifact_id(
    artifact_id: &str,
) -> Result<(DailyDreamMeta, std::path::PathBuf), String> {
    let base_dir = dream_base_dir();
    let entries = std::fs::read_dir(&base_dir).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta_path = entry.path().join("dream.meta.json");
        if !meta_path.exists() {
            continue;
        }
        let meta_text = std::fs::read_to_string(&meta_path).map_err(|e| e.to_string())?;
        let meta: DailyDreamMeta = serde_json::from_str(&meta_text).map_err(|e| e.to_string())?;
        if meta.artifact_id == artifact_id {
            return Ok((meta, meta_path));
        }
    }
    Err(format!("artifact {artifact_id} not found"))
}

/// List daily dream artifacts from disk (pending review only).
#[tauri::command]
pub async fn list_daily_dream_artifacts() -> Result<Vec<DailyDreamArtifactDto>, String> {
    let base_dir = dream_base_dir();
    if !base_dir.exists() {
        return Ok(Vec::new());
    }

    let mut artifacts = Vec::new();
    let entries = std::fs::read_dir(&base_dir).map_err(|e| e.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let meta_path = entry.path().join("dream.meta.json");
        if !meta_path.exists() {
            continue;
        }
        let meta_text = std::fs::read_to_string(&meta_path).map_err(|e| e.to_string())?;
        let meta: DailyDreamMeta = serde_json::from_str(&meta_text).map_err(|e| e.to_string())?;

        if meta.lifecycle != DailyDreamLifecycle::PendingReview {
            continue;
        }

        let artifact_text = std::fs::read_to_string(&meta.artifact_path).unwrap_or_default();

        artifacts.push(DailyDreamArtifactDto {
            artifact_id: meta.artifact_id,
            date: meta.date,
            body: artifact_text,
            source_refs: meta.source_refs,
            lifecycle: "pending_review".to_string(),
            created_at: meta.created_at,
            meta_path: meta_path.display().to_string(),
            artifact_path: meta.artifact_path,
        });
    }

    Ok(artifacts)
}

/// Accept a daily dream proposal: write the dream text into AgentMemory
/// with source refs from the dream packet.
#[tauri::command]
pub async fn accept_daily_dream_proposal(
    artifact_id: String,
    corrected_text: Option<String>,
) -> Result<i64, String> {
    let (meta, _meta_path) = find_meta_by_artifact_id(&artifact_id)?;

    if meta.lifecycle != DailyDreamLifecycle::PendingReview {
        return Err(format!("artifact {} is not pending_review", artifact_id));
    }

    let body = if let Some(corrected) = corrected_text {
        corrected
    } else {
        std::fs::read_to_string(&meta.artifact_path)
            .map_err(|e| format!("failed to read artifact: {e}"))?
    };

    if body.trim().is_empty() {
        return Err("dream body is empty".to_string());
    }

    // Build source refs
    let mut refs = vec![
        format!("daily_dream:{}", artifact_id),
        "channel:daily-dream".to_string(),
    ];
    for sr in &meta.source_refs {
        if !refs.contains(sr) {
            refs.push(sr.clone());
        }
    }

    // Write to AgentMemory
    let db = open_memory_db()?;
    let store = AgentMemoryStore::new(&db);
    let memory_id = store
        .remember_memory(MemoryWrite {
            body,
            layer: "hot_context_proposal".to_string(),
            lifecycle: "active".to_string(),
            source_refs: refs,
            supersedes_id: None,
            producer: "daily-dream-channel".to_string(),
            expires_at: None,
        })
        .map_err(|e| e.to_string())?;

    // Best-effort embedding trigger
    match crate::memory_commands::embed_pending_agent_memories_impl(8) {
        Ok(result) => {
            log::info!(
                "Post-dream-accept embedding: embedded={}, skipped={}, failed={}",
                result.embedded,
                result.skipped,
                result.failed
            );
        }
        Err(e) => {
            log::warn!("Post-dream-accept embedding failed (non-fatal): {}", e);
        }
    }

    Ok(memory_id)
}

/// Reject a daily dream proposal: update lifecycle to rejected.
#[tauri::command]
pub async fn reject_daily_dream_proposal(artifact_id: String) -> Result<(), String> {
    let (mut meta, meta_path) = find_meta_by_artifact_id(&artifact_id)?;
    meta.lifecycle = DailyDreamLifecycle::Rejected;
    let updated = serde_json::to_string_pretty(&meta).map_err(|e| e.to_string())?;
    std::fs::write(&meta_path, updated).map_err(|e| e.to_string())?;
    Ok(())
}
