use super::*;
pub fn current_config_snapshot(state: &AppState) -> crate::config::Config {
    state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    )
}

pub(crate) fn build_task_proposals() -> Vec<TaskProposalSummary> {
    // Task proposal protocol is part of the deprecated decision layer.
    // The StateUpdate.task_proposals field is preserved for frontend
    // compatibility but always empty.
    vec![]
}

pub(crate) fn build_memory_debug_info() -> Option<MemoryDebugInfo> {
    let hot_context = crate::consolidation::get_hot_context();

    let memory_snapshot = match crate::consolidation::get_memory_inspector_snapshot(Some(8)) {
        Ok(snap) => snap,
        Err(e) => {
            log::warn!("[MEMORY_DEBUG] failed to load inspector snapshot: {}", e);
            return Some(MemoryDebugInfo {
                hot_context,
                recent_memories: vec![],
                hot_context_proposals: vec![],
                recall_route: None,
                recall_surface: None,
                recall_window_title: None,
                recall_process_name: None,
                recall_hot_context_text: None,
                recall_feedback_facts: vec![],
                recall_memories: vec![],
                recall_events: vec![],
            });
        }
    };

    let recent_memories = memory_snapshot
        .memories
        .into_iter()
        .take(8)
        .map(|item| MemoryContentItem {
            id: item.memory_id,
            layer: item.layer,
            updated_at: item.updated_at,
            body: item.body,
            source_refs: item.source_refs,
        })
        .collect::<Vec<_>>();
    let hot_context_proposals = memory_snapshot
        .hot_context_proposals
        .into_iter()
        .take(8)
        .map(|item| MemoryContentItem {
            id: item.memory_id,
            layer: item.layer,
            updated_at: item.updated_at,
            body: item.body,
            source_refs: item.source_refs,
        })
        .collect::<Vec<_>>();

    let recall_snapshot = memory_snapshot.latest_runtime_recall_admission;
    let recall_route = recall_snapshot.as_ref().map(|item| item.route.clone());
    let recall_surface = recall_snapshot
        .as_ref()
        .map(|item| item.context_surface.clone());
    let recall_window_title = recall_snapshot
        .as_ref()
        .map(|item| item.window_title.clone());
    let recall_process_name = recall_snapshot
        .as_ref()
        .map(|item| item.process_name.clone());
    let recall_hot_context_text = recall_snapshot.as_ref().and_then(|item| {
        item.hot_context.as_ref().map(|hot| {
            format!(
                "source_type={}\nsource_ref={}\nchars={}/{}\nmechanical_reason={}",
                hot.source_type,
                hot.source_ref,
                hot.admitted_chars,
                hot.chars,
                hot.mechanical_reason
            )
        })
    });
    let recall_feedback_facts = recall_snapshot
        .as_ref()
        .map(|item| {
            item.feedback_facts
                .iter()
                .map(|fact| RecallFeedbackItem {
                    source_ref: fact.source_ref.clone(),
                    event_kind: fact.event_kind.clone(),
                    factual_text: fact.factual_text.clone(),
                    mechanical_reason: fact.mechanical_reason.clone(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let recall_memories = recall_snapshot
        .as_ref()
        .map(|item| {
            item.memories
                .iter()
                .map(|memory| RecallMemoryItem {
                    memory_id: memory.memory_id.clone(),
                    layer: memory.layer.clone(),
                    body: memory.body.clone(),
                    source_refs: memory.source_refs.clone(),
                    mechanical_reason: memory.mechanical_reason.clone(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let recall_events = Vec::<RecallEventItem>::new();

    Some(MemoryDebugInfo {
        hot_context,
        recent_memories,
        hot_context_proposals,
        recall_route,
        recall_surface,
        recall_window_title,
        recall_process_name,
        recall_hot_context_text,
        recall_feedback_facts,
        recall_memories,
        recall_events,
    })
}
