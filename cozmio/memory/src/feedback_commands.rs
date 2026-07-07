#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionFeedbackResponse {
    pub recorded: bool,
    pub experience_source_ref: Option<String>,
    pub memory_id: Option<String>,
    pub memory_layer: Option<String>,
    pub source_refs: Vec<String>,
}

pub fn open_executor_memory_db() -> Result<crate::Database, String> {
    let path = crate::Database::memory_dir().join("cozmio.db");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let db = crate::Database::new(&path).map_err(|e| e.to_string())?;
    crate::run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

pub fn record_session_feedback(
    session_id: String,
    trace_id: Option<String>,
    feedback_kind: String,
    feedback_text: Option<String>,
    source_refs: Option<Vec<String>>,
    memory_candidate: Option<bool>,
) -> Result<SessionFeedbackResponse, String> {
    let inbox_kind: Option<()> =
        if memory_candidate.unwrap_or(false) || feedback_kind == "memory_candidate" {
            // TODO: Fix cyclic dependency - restore curator::inbox::InboxSourceKind::UserExplicitMemoryRequest
            Some(())
        } else if feedback_kind == "correction" {
            // TODO: Fix cyclic dependency - restore curator::inbox::InboxSourceKind::UserCorrectionOrApproval
            Some(())
        } else {
            None
        };
    let source_refs_clone = source_refs.clone();
    let recorded = crate::experience_recorder::record_session_feedback_memory_candidate(
        &session_id,
        trace_id.as_deref(),
        &feedback_kind,
        feedback_text.as_deref(),
        source_refs.unwrap_or_default(),
        memory_candidate.unwrap_or(false) || feedback_kind == "memory_candidate",
    )?;
    if inbox_kind.is_some() {
        if let Some(data_dir) = dirs::data_local_dir().map(|base| base.join("cozmio")) {
            // TODO: Fix cyclic dependency - restore curator::inbox::write_inbox_item_from_data_dir
            log::info!(
                "session feedback inbox item: data_dir={:?}, session_id={}, feedback_kind={}",
                data_dir,
                session_id,
                feedback_kind
            );
        }
    }
    if recorded.is_some() {
        std::thread::spawn(
            || match crate::commands::embed_pending_agent_memories_impl(64) {
                Ok(result) => {
                    log::info!(
                    "agent memory embedding backfill after feedback: embedded={} skipped={} failed={} provider={} model={} dimension={} reasons={:?}",
                    result.embedded,
                    result.skipped,
                    result.failed,
                    result.provider,
                    result.model,
                    result.dimension,
                    result.failure_reasons
                );
                }
                Err(e) => {
                    log::error!(
                        "agent memory embedding backfill after feedback failed: {}",
                        e
                    );
                }
            },
        );
    }
    Ok(SessionFeedbackResponse {
        recorded: recorded.is_some(),
        experience_source_ref: recorded.as_ref().map(|r| r.experience_source_ref.clone()),
        memory_id: recorded.map(|r| r.memory_id.clone()),
        memory_layer: Some("gold".to_string()),
        source_refs: source_refs_clone.unwrap_or_default(),
    })
}
