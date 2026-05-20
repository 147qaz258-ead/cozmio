//! Distillation Backend Adapter
//!
//! This module provides an interface to the external distillation backend process.
//! It reads the configured command from config, sends factual input material as JSON,
//! and validates the returned artifact.
//!
//! It also provides the `distill_trace` IPC command that:
//! 1. Queries the ledger for a trace's execution events
//! 2. Calls the distillation backend to produce a memory artifact
//! 3. Stores a MemoryCandidate if the artifact is valid

mod types;
mod backend;
mod material;
mod commands;

#[cfg(test)]
mod tests;

pub use types::*;

// ---------------------------------------------------------------------------
// Tauri IPC commands (must live here due to proc macro limitations)
// ---------------------------------------------------------------------------

/// IPC command wrapper for distill_trace.
///
/// Usage: `distill_trace(app, trace_id: String) -> Result<MemoryCandidate, String>`
///
/// Flow:
/// 1. Query ledger for trace events
/// 2. Build distillation material from factual fields
/// 3. Call configured distillation backend
/// 4. Store MemoryCandidate if artifact is valid
/// 5. Update DistillationJob status
#[tauri::command]
pub fn distill_trace(app: tauri::AppHandle, trace_id: String) -> Result<serde_json::Value, String> {
    let state = app.state::<crate::commands::AppState>();
    let config = state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let candidate = commands::distill_trace_impl(&state.ledger_manager, &config, trace_id)?;

    Ok(commands::memory_candidate_to_json(candidate))
}

#[tauri::command]
pub fn distill_event_range(
    app: tauri::AppHandle,
    start_timestamp: i64,
    end_timestamp: i64,
) -> Result<serde_json::Value, String> {
    let state = app.state::<crate::commands::AppState>();
    let config = state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let candidate = commands::distill_event_range_impl(
        &state.ledger_manager,
        &config,
        start_timestamp,
        end_timestamp,
    )?;

    Ok(commands::memory_candidate_to_json(candidate))
}

/// IPC command wrapper for distill_date.
///
/// Usage: `distill_date(app, date: String) -> Result<Vec<serde_json::Value>, String>`
///
/// Flow:
/// 1. Parse date string (YYYY-MM-DD) to timestamp range
/// 2. Query ledger for events in that date range
/// 3. Find traces with terminal execution result/error events
/// 4. Deduplicate by trace_id
/// 5. Call distill_trace serially for each trace
/// 6. Return all successfully generated candidates
#[tauri::command]
pub fn distill_date(app: tauri::AppHandle, date: String) -> Result<Vec<serde_json::Value>, String> {
    let state = app.state::<crate::commands::AppState>();
    let config = state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let candidates = commands::distill_date_impl(&state.ledger_manager, &config, &date)?;

    // Convert MemoryCandidate structs to JSON values
    let json_values: Vec<serde_json::Value> = candidates
        .into_iter()
        .map(|c| {
            serde_json::json!({
                "memory_id": c.memory_id,
                "created_at": c.created_at,
                "producer": c.producer,
                "source_event_ids": c.source_event_ids,
                "source_paths": c.source_paths,
                "source_ranges": c.source_ranges,
                "memory_text": c.memory_text,
                "memory_kind": c.memory_kind,
                "signal_facts": c.signal_facts,
                "supersedes": c.supersedes,
                "expires_at": c.expires_at,
                "status": c.status,
                "embedding_ref": c.embedding_ref,
            })
        })
        .collect();

    Ok(json_values)
}

/// IPC command wrapper for get_memory_candidates.
///
/// Usage: `get_memory_candidates(app, limit: Option<usize>, status: Option<String>) -> Result<Vec<serde_json::Value>, String>`
///
/// - `limit`: Maximum number of candidates to return (default: 100)
/// - `status`: Optional filter by status (e.g., "active", "rejected"). If None, returns all.
#[tauri::command]
pub fn get_memory_candidates(
    _app: tauri::AppHandle,
    limit: Option<usize>,
    status: Option<String>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = backend::open_memory_db()?;
    let limit = limit.unwrap_or(100);
    let status_opt = status.as_deref();
    commands::get_memory_candidates_impl(&db, limit, status_opt)
}

/// IPC command wrapper for reject_memory_candidate.
///
/// Usage: `reject_memory_candidate(app, memory_id: String) -> Result<(), String>`
///
/// Marks the specified memory candidate as "rejected", excluding it from retrieval.
/// This is a correction tool - rejection is not a required approval gate.
#[tauri::command]
pub fn reject_memory_candidate(_app: tauri::AppHandle, memory_id: String) -> Result<(), String> {
    let db = backend::open_memory_db()?;
    commands::reject_memory_candidate_impl(&db, &memory_id)
}

/// IPC command wrapper for get_distillation_jobs.
///
/// Usage: `get_distillation_jobs(app, limit: Option<usize>) -> Result<Vec<serde_json::Value>, String>`
///
/// - `limit`: Maximum number of jobs to return (default: 100)
#[tauri::command]
pub fn get_distillation_jobs(
    _app: tauri::AppHandle,
    limit: Option<usize>,
) -> Result<Vec<serde_json::Value>, String> {
    let db = backend::open_memory_db()?;
    let limit = limit.unwrap_or(100);
    commands::get_distillation_jobs_impl(&db, limit)
}
