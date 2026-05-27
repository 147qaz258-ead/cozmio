use super::{ExecutionSession, ProgressEvent};

#[cfg(feature = "legacy_popup_loop")]
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExecutorSessionDetail {
    pub session: Option<ExecutionSession>,
    pub progress: Vec<ProgressEvent>,
    pub trace_events: Vec<crate::trace_ledger::TraceEvent>,
    pub executor_session: Option<crate::archive::legacy_executor_layer::executor_adapter::ExecutorSession>,
    pub executor_events: Vec<crate::archive::legacy_executor_layer::executor_adapter::ExecutorEvent>,
    pub session_episode: Option<crate::archive::legacy_executor_layer::session_episode::SessionEpisode>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionFeedbackResponse {
    pub recorded: bool,
    pub experience_source_ref: Option<String>,
    pub memory_id: Option<String>,
    pub memory_layer: Option<String>,
    pub source_refs: Vec<String>,
}

pub fn open_executor_memory_db() -> Result<cozmio_memory::Database, String> {
    let path = cozmio_memory::Database::memory_dir().join("cozmio.db");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let db = cozmio_memory::Database::new(&path).map_err(|e| e.to_string())?;
    cozmio_memory::run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

#[cfg(feature = "legacy_popup_loop")]
pub fn capture_executor_memory_suggestions_from_events(
    events: &[crate::archive::legacy_executor_layer::executor_adapter::ExecutorEvent],
) -> Result<Vec<i64>, String> {
    let db = open_executor_memory_db()?;
    capture_executor_memory_suggestions_from_events_with_db(events, &db)
}

#[cfg(feature = "legacy_popup_loop")]
pub(crate) fn capture_executor_memory_suggestions_from_events_with_db(
    events: &[crate::archive::legacy_executor_layer::executor_adapter::ExecutorEvent],
    db: &cozmio_memory::Database,
) -> Result<Vec<i64>, String> {
    let store = cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(db);
    let mut ids = Vec::new();
    for event in events {
        if let Some(suggestion) =
            crate::archive::legacy_executor_layer::executor_adapter::build_suggestion_dto_from_event(event)
        {
            let id = store
                .insert_pending_if_absent(
                    &suggestion.raw_text,
                    suggestion.session_id.as_deref(),
                    suggestion.executor_id.as_deref(),
                    suggestion.provider.as_deref(),
                    suggestion.trace_id.as_deref(),
                    suggestion.event_id.as_deref(),
                )
                .map_err(|e| e.to_string())?;
            ids.push(id);
        }
    }
    Ok(ids)
}
