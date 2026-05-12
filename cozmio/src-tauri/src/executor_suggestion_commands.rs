//! Tauri commands for executor memory suggestion lifecycle (RP-EMS1/RP-EMS2).
//!
//! list / accept / ignore suggestions captured from executor output markers.

use cozmio_memory::executor_memory_suggestion::{
    ExecutorMemorySuggestion, ExecutorMemorySuggestionStore,
};
use cozmio_memory::Database;

/// Open the shared memory database.
fn open_memory_db() -> Result<Database, String> {
    let path = Database::memory_dir().join("cozmio.db");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let db = Database::new(&path).map_err(|e| e.to_string())?;
    cozmio_memory::run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

/// DTO for IPC boundary
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExecutorMemorySuggestionDto {
    pub id: Option<i64>,
    pub raw_text: String,
    pub corrected_text: Option<String>,
    pub lifecycle: String,
    pub session_id: Option<String>,
    pub executor_id: Option<String>,
    pub provider: Option<String>,
    pub trace_id: Option<String>,
    pub event_id: Option<String>,
    pub accepted_memory_id: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

fn suggestion_to_dto(s: ExecutorMemorySuggestion) -> ExecutorMemorySuggestionDto {
    ExecutorMemorySuggestionDto {
        id: s.id,
        raw_text: s.raw_text,
        corrected_text: s.corrected_text,
        lifecycle: s.lifecycle,
        session_id: s.session_id,
        executor_id: s.executor_id,
        provider: s.provider,
        trace_id: s.trace_id,
        event_id: s.event_id,
        accepted_memory_id: s.accepted_memory_id,
        created_at: s.created_at,
        updated_at: s.updated_at,
    }
}

/// List executor memory suggestions filtered by lifecycle (pending/accepted/ignored).
/// If lifecycle is None, returns all.
#[tauri::command]
pub async fn list_executor_memory_suggestions(
    lifecycle: Option<String>,
) -> Result<Vec<ExecutorMemorySuggestionDto>, String> {
    let db = open_memory_db()?;
    let store = ExecutorMemorySuggestionStore::new(&db);
    let suggestions = if let Some(ref lc) = lifecycle {
        store.list_by_lifecycle(lc).map_err(|e| e.to_string())?
    } else {
        store.list_all().map_err(|e| e.to_string())?
    };
    Ok(suggestions.into_iter().map(suggestion_to_dto).collect())
}

/// Accept an executor memory suggestion: writes AgentMemory, returns memory id.
#[tauri::command]
pub async fn accept_executor_memory_suggestion(
    suggestion_id: i64,
    corrected_text: Option<String>,
) -> Result<i64, String> {
    let db = open_memory_db()?;
    let store = ExecutorMemorySuggestionStore::new(&db);
    let memory_id = store
        .accept(suggestion_id, corrected_text.as_deref())
        .map_err(|e| e.to_string())?;

    // Best-effort embedding trigger
    match crate::memory_commands::embed_pending_agent_memories_impl(8) {
        Ok(result) => {
            log::info!(
                "Post-accept embedding: embedded={}, skipped={}, failed={}",
                result.embedded,
                result.skipped,
                result.failed
            );
        }
        Err(e) => {
            log::warn!("Post-accept embedding failed (non-fatal): {}", e);
        }
    }

    Ok(memory_id)
}

/// Ignore an executor memory suggestion: marks as ignored, no memory write.
#[tauri::command]
pub async fn ignore_executor_memory_suggestion(suggestion_id: i64) -> Result<(), String> {
    let db = open_memory_db()?;
    let store = ExecutorMemorySuggestionStore::new(&db);
    store.ignore(suggestion_id).map_err(|e| e.to_string())
}
