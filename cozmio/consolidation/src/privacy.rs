use cozmio_memory::{AgentMemoryStore, Database};

use super::runner::open_memory_db;
use super::types::*;

/// Returns privacy routing status for the inspector.
/// All returned information is factual boundary data - no semantic inference about content sensitivity.
pub fn get_privacy_routing_status() -> Result<PrivacyRoutingStatus, String> {
    let db = open_memory_db()?;

    // Independent crate fallback. The Tauri glue layer can pass an explicit
    // config provider in a later slice.
    let config = cozmio_context::config::Config::default();
    let current_mode = config.memory_maintenance_mode;

    // Get recent consolidation runs to analyze route distribution
    let recent_runs = super::inspector::list_recent_consolidation_runs_impl(&db, 100)
        .map_err(|e| e.to_string())?;

    // Build route distribution
    let mut route_counts: std::collections::HashMap<String, usize> =
        std::collections::HashMap::new();
    let mut consolidation_routes: Vec<String> = Vec::new();
    for run in &recent_runs {
        *route_counts.entry(run.route.clone()).or_insert(0) += 1;
        if !consolidation_routes.contains(&run.route) {
            consolidation_routes.push(run.route.clone());
        }
    }

    let route_distribution: Vec<RouteCount> = route_counts
        .into_iter()
        .map(|(route, count)| RouteCount { route, count })
        .collect();

    // For now, allowed_material_ids and last_approval_source_refs are empty vectors
    // until the full allowed material system is implemented
    let allowed_material_ids: Vec<String> = Vec::new();
    let last_approval_source_refs: Vec<String> = Vec::new();

    Ok(PrivacyRoutingStatus {
        current_mode,
        allowed_material_ids,
        consolidation_routes,
        route_distribution,
        last_approval_source_refs,
    })
}

pub fn reject_agent_memory_impl(
    db: &Database,
    memory_id: &str,
    reason: Option<&str>,
) -> Result<(), String> {
    let id = memory_id
        .trim()
        .parse::<i64>()
        .map_err(|error| format!("memory_id must be numeric: {error}"))?;
    AgentMemoryStore::new(db)
        .reject_with_reason(id, reason, "user")
        .map_err(|error| error.to_string())?;
    cozmio_memory::experience_recorder::record_memory_feedback_with_store(
        &AgentMemoryStore::new(db),
        "memory_rejected",
        memory_id,
        reason.unwrap_or("agent memory rejected"),
        vec![],
    )?;
    Ok(())
}

pub fn reject_agent_memory_command_path<F>(
    open_db: F,
    memory_id: &str,
    reason: Option<&str>,
) -> Result<(), String>
where
    F: FnOnce() -> Result<Database, String>,
{
    let db = open_db()?;
    reject_agent_memory_impl(&db, memory_id, reason)
}

pub fn reject_agent_memory(memory_id: String, reason: Option<String>) -> Result<(), String> {
    reject_agent_memory_command_path(open_memory_db, &memory_id, reason.as_deref())
}
