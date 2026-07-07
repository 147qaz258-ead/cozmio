//! Tauri IPC commands for cozmio_memory integration.
//!
//! These commands expose the Suggestion Memory Core functionality to the frontend
//! via Tauri's IPC mechanism.

use crate::{
    create_provider, ActivityNote, AgentMemoryEmbeddingBackfillResult, AgentMemoryStore,
    ContextSlicesStore, Decision, DecisionMemoryStore, EmbeddingProvider, MemoryCore,
    MemoryEventsStore, ProviderType, SearchQuery, SkillMemoryStore, TaskThreadUpdate,
    TaskThreadsStore,
};
use chrono::Utc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

const AGENT_MEMORY_EMBEDDING_PROVIDER: &str = "fastembed";

const EMBED_BACKFILL_COOLDOWN_SECS: i64 = 120;
static LAST_EMBED_BACKFILL_AT: AtomicI64 = AtomicI64::new(0);
static LAST_EVENT_EMBED_BACKFILL_AT: AtomicI64 = AtomicI64::new(0);

// ---------------------------------------------------------------------------
// DTO types for IPC boundary (must implement serde::Serialize)
// ---------------------------------------------------------------------------

/// Memory statistics returned by get_memory_stats
#[derive(Debug, serde::Serialize)]
pub struct MemoryStats {
    pub event_count: usize,
    pub slice_count: usize,
    pub thread_count: usize,
    pub decision_count: usize,
    pub skill_count: usize,
    pub time_range: Option<(String, String)>,
    pub source_distribution: Vec<(String, usize)>,
}

/// Result of importing existing logs
#[derive(Debug, serde::Serialize)]
pub struct ImportResult {
    pub events_imported: usize,
    pub slices_created: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct EventEmbeddingRowResult {
    pub event_id: i64,
    pub status: String,
    pub reason: Option<String>,
    pub dimension: Option<usize>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct EventEmbeddingBackfillResult {
    pub embedded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub provider: String,
    pub model: String,
    pub dimension: usize,
    pub rows: Vec<EventEmbeddingRowResult>,
}

/// Search result entry (IPC-friendly version)
#[derive(Debug, Clone, serde::Serialize)]
pub struct SearchResultDto {
    pub event_id: i64,
    pub score: f32,
    pub source: String,
    pub content: String,
    pub window_title: Option<String>,
    pub timestamp: String,
    pub evidence_source: String,
    pub thread_id: Option<i64>,
}

/// Combined search results (IPC-friendly)
#[derive(Debug, serde::Serialize)]
pub struct SearchResultsDto {
    pub events: Vec<SearchResultDto>,
    pub total_fts: usize,
    pub total_vec: usize,
}

/// Evidence reference (IPC-friendly)
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct EvidenceRefDto {
    pub source: String,
    pub memory_type: String,
    pub id: i64,
    pub content_snippet: String,
    pub timestamp: Option<String>,
}

/// Reminder context built from activity (IPC-friendly)
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct ReminderContextDto {
    pub current_activity: String,
    pub recent_context: String,
    pub related_decisions: String,
    pub relevant_skills: String,
    pub task_state: Option<String>,
    pub evidence_refs: Vec<EvidenceRefDto>,
}

/// Task thread (IPC-friendly)
#[derive(Debug, Clone, serde::Serialize)]
pub struct TaskThreadDto {
    pub id: Option<i64>,
    pub name: String,
    pub current_state: Option<String>,
    pub open_questions: Vec<String>,
    pub decisions: Vec<String>,
    pub recent_slice_ids: Vec<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Decision memory entry (IPC-friendly)
#[derive(Debug, Clone, serde::Serialize)]
pub struct DecisionDto {
    pub id: Option<i64>,
    pub memory_type: String,
    pub content: String,
    pub evidence: Option<String>,
    pub related_thread_id: Option<i64>,
    pub evidence_source: String,
}

/// Skill memory entry (IPC-friendly)
#[derive(Debug, Clone, serde::Serialize)]
pub struct SkillDto {
    pub id: Option<i64>,
    pub name: String,
    pub description: Option<String>,
    pub procedure: String,
    pub success_context: Option<String>,
    pub usage_count: i64,
    pub last_used_at: Option<String>,
    pub evidence_source: String,
}

// ---------------------------------------------------------------------------
// Helper: Initialize Database path
// ---------------------------------------------------------------------------

pub(super) fn memory_db_path() -> std::path::PathBuf {
    use crate::Database;
    Database::memory_dir().join("cozmio.db")
}

pub(super) fn open_memory_db() -> Result<crate::Database, String> {
    crate::Database::new(&memory_db_path()).map_err(|e| e.to_string())
}

pub(super) fn create_memory_embedding_provider() -> Option<Arc<dyn EmbeddingProvider>> {
    match create_provider(ProviderType::FastEmbed) {
        Ok(p) => Some(p),
        Err(e) => {
            log::warn!("[embedding] failed to create FastEmbed provider: {}", e);
            None
        }
    }
}

pub(crate) fn embed_pending_agent_memories_impl(
    limit: usize,
) -> Result<AgentMemoryEmbeddingBackfillResult, String> {
    let db = open_memory_db()?;
    let provider = create_provider(ProviderType::FastEmbed).map_err(|e| e.to_string())?;
    let store = AgentMemoryStore::new(&db);
    store
        .embed_pending_active_memories(
            limit,
            AGENT_MEMORY_EMBEDDING_PROVIDER,
            provider.model_name(),
            provider.as_ref(),
        )
        .map_err(|e| e.to_string())
}

#[path = "commands_backfill.rs"]
pub mod commands_backfill;
#[path = "commands_context.rs"]
pub mod commands_context;
#[path = "commands_records.rs"]
pub mod commands_records;
pub use commands_backfill::{
    embed_pending_agent_memories, embed_pending_memory_events, schedule_embedding_backfill_if_due,
    schedule_event_embedding_backfill_if_due,
};
pub use commands_context::{
    build_activity_context, get_memory_stats, import_existing_logs, search_memory,
};
pub use commands_records::{
    add_decision, archive_memory, get_decision_memory, get_skill_memory, get_task_threads,
    reject_memory, run_suggestion_replay, update_task_thread,
};
