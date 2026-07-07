use super::*;
use crate::runtime::state_commands::state_mini::{
    tray_state_to_string, truncate_judgment_for_state_update,
};
use crate::runtime::state_commands::state_snapshot::{
    build_memory_debug_info, build_task_proposals,
};
pub(crate) fn build_memory_retrieval_health_info() -> Option<MemoryRetrievalHealthInfo> {
    let db = match crate::consolidation::open_memory_db() {
        Ok(db) => db,
        Err(error) => {
            log::warn!("[MEMORY_HEALTH] failed to open memory DB: {}", error);
            return None;
        }
    };
    let provider_result = cozmio_memory::create_provider(cozmio_memory::ProviderType::FastEmbed);
    let provider_create_error = provider_result
        .as_ref()
        .err()
        .map(|error| error.to_string());
    let provider = provider_result.ok();
    let provider_compiled = provider
        .as_ref()
        .map(|provider| provider.is_compiled())
        .unwrap_or(false);
    let provider_available = provider
        .as_ref()
        .map(|provider| provider.is_available())
        .unwrap_or(false);
    let provider_model = provider
        .as_ref()
        .map(|provider| provider.model_name().to_string());
    let provider_dimension = provider.as_ref().map(|provider| provider.dimension());
    let provider_error = provider
        .as_ref()
        .and_then(|provider| provider.unavailable_reason().map(str::to_string))
        .or(provider_create_error);
    let (agent_memory_total, agent_memory_embedded) = {
        let conn = db.conn.lock().ok()?;
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM agent_memories", [], |row| row.get(0))
            .unwrap_or(0);
        let embedded: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM agent_memories WHERE embedding IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        (total, embedded)
    };
    let (memory_event_total, memory_event_embedded) = cozmio_memory::MemoryEventsStore::new(&db)
        .embedding_counts()
        .unwrap_or((0, 0));
    let (
        last_recall_mode,
        last_recall_fallback_reason,
        last_recall_result_count,
        last_recall_trace_ref,
    ): (
        Option<String>,
        Option<String>,
        Option<usize>,
        Option<String>,
    ) = (None, None, None, None);

    Some(MemoryRetrievalHealthInfo {
        provider_requested: "fastembed".to_string(),
        provider_compiled,
        provider_available,
        provider_model,
        provider_dimension,
        provider_error,
        checked_at: chrono::Utc::now().timestamp(),
        agent_memory_total,
        agent_memory_embedded,
        memory_event_total,
        memory_event_embedded,
        last_recall_mode,
        last_recall_fallback_reason,
        last_recall_result_count,
        last_recall_trace_ref,
    })
}

pub(crate) fn build_state_update(state: &AppState) -> StateUpdate {
    let config = current_config_snapshot(state);
    let memory_debug = build_memory_debug_info();
    let memory_retrieval_health = build_memory_retrieval_health_info();
    let tray_state = state.tray_state.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] tray_state read lock poisoned");
            tray_state_to_string(&p.into_inner())
        },
        |g| tray_state_to_string(&g),
    );
    let current_window = state.current_window.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] current_window read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let last_judgment = state.last_judgment.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] last_judgment read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let last_judgment = last_judgment.map(truncate_judgment_for_state_update);
    let runtime_signal = state.runtime_signal.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] runtime_signal read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let prompt_debug = state.prompt_debug.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] prompt_debug read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let pending_confirmation = state.pending_confirmation.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] pending_confirmation read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let current_task = state.current_task.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] current_task read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let relay_execution = state.relay_execution.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] relay_execution read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let inference_source = state.inference_source.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] inference_source read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let task_proposals = build_task_proposals();

    StateUpdate {
        running_state: if is_running() { "Running" } else { "Stopped" }.to_string(),
        tray_state,
        current_window,
        last_judgment,
        runtime_signal,
        prompt_debug,
        memory_retrieval_health,
        memory_debug,
        pending_confirmation,
        current_task,
        relay_execution,
        poll_interval_secs: config.poll_interval_secs,
        ollama_url: config.ollama_url,
        model_name: config.model_name,
        inference_source,
        task_proposals,
    }
}
