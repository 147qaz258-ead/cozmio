use super::*;

#[tauri::command]
pub async fn run_suggestion_replay() -> Result<ReminderContextDto, String> {
    // Replay the most recent activity as a suggestion context
    let db = open_memory_db()?;

    let recent_event = {
        let store = MemoryEventsStore::new(&db);
        store.get_recent(1).ok().and_then(|mut e| e.pop())
    };

    let (window_title, content_text) = if let Some(event) = recent_event {
        (event.window_title.unwrap_or_default(), event.content)
    } else {
        (
            "No recent activity".to_string(),
            "No events in memory yet".to_string(),
        )
    };

    let core = MemoryCore::new(&db, create_memory_embedding_provider());
    let competition = core.competition();

    let note = ActivityNote {
        window_title,
        content_text,
        timestamp: Utc::now(),
        current_thread_id: None,
    };

    let ctx = competition
        .build_reminder_context(&note)
        .map_err(|e| e.to_string())?;

    Ok(ReminderContextDto {
        current_activity: ctx.current_activity,
        recent_context: ctx.recent_context,
        related_decisions: ctx.related_decisions,
        relevant_skills: ctx.relevant_skills,
        task_state: ctx.task_state,
        evidence_refs: ctx
            .evidence_refs
            .into_iter()
            .map(|e| EvidenceRefDto {
                source: e.source,
                memory_type: e.memory_type,
                id: e.id,
                content_snippet: e.content_snippet,
                timestamp: e.timestamp,
            })
            .collect(),
    })
}

/// Get all task threads
#[tauri::command]
pub async fn get_task_threads() -> Result<Vec<TaskThreadDto>, String> {
    let db = open_memory_db()?;
    let store = TaskThreadsStore::new(&db);

    let threads = store.get_all().map_err(|e| e.to_string())?;

    Ok(threads
        .into_iter()
        .map(|t| TaskThreadDto {
            id: t.id,
            name: t.name,
            current_state: t.current_state,
            open_questions: t.open_questions,
            decisions: t.decisions,
            recent_slice_ids: t.recent_slice_ids,
            created_at: t.created_at,
            updated_at: t.updated_at,
        })
        .collect())
}

/// Create or update a task thread
#[tauri::command]
pub async fn update_task_thread(
    name: String,
    current_state: Option<String>,
    open_questions: Option<Vec<String>>,
    decisions: Option<Vec<String>>,
) -> Result<TaskThreadDto, String> {
    let db = open_memory_db()?;
    let store = TaskThreadsStore::new(&db);

    let update = TaskThreadUpdate {
        name,
        current_state,
        open_questions,
        decisions,
        recent_slice_ids: None,
    };

    let thread = store.upsert(&update).map_err(|e| e.to_string())?;

    Ok(TaskThreadDto {
        id: thread.id,
        name: thread.name,
        current_state: thread.current_state,
        open_questions: thread.open_questions,
        decisions: thread.decisions,
        recent_slice_ids: thread.recent_slice_ids,
        created_at: thread.created_at,
        updated_at: thread.updated_at,
    })
}

/// Get decisions, optionally filtered by thread
#[tauri::command]
pub async fn get_decision_memory(thread_id: Option<i64>) -> Result<Vec<DecisionDto>, String> {
    let db = open_memory_db()?;
    let store = DecisionMemoryStore::new(&db);

    let decisions = if let Some(tid) = thread_id {
        store.get_by_thread(tid).map_err(|e| e.to_string())?
    } else {
        store.get_all().map_err(|e| e.to_string())?
    };

    Ok(decisions
        .into_iter()
        .map(|d| DecisionDto {
            id: d.id,
            memory_type: d.memory_type,
            content: d.content,
            evidence: d.evidence,
            related_thread_id: d.related_thread_id,
            evidence_source: d.evidence_source,
        })
        .collect())
}

/// Add a new decision
#[tauri::command]
pub async fn add_decision(
    memory_type: String,
    content: String,
    evidence: Option<String>,
    related_thread_id: Option<i64>,
) -> Result<DecisionDto, String> {
    let db = open_memory_db()?;
    let store = DecisionMemoryStore::new(&db);

    let decision = Decision {
        id: None,
        memory_type,
        content,
        evidence,
        related_thread_id,
        evidence_source: "user-added".to_string(),
    };

    let id = store.insert(&decision).map_err(|e| e.to_string())?;

    Ok(DecisionDto {
        id: Some(id),
        memory_type: decision.memory_type,
        content: decision.content,
        evidence: decision.evidence,
        related_thread_id: decision.related_thread_id,
        evidence_source: decision.evidence_source,
    })
}

/// Get all skills
#[tauri::command]
pub async fn get_skill_memory() -> Result<Vec<SkillDto>, String> {
    let db = open_memory_db()?;
    let store = SkillMemoryStore::new(&db);

    let skills = store.get_all().map_err(|e| e.to_string())?;

    Ok(skills
        .into_iter()
        .map(|s| SkillDto {
            id: s.id,
            name: s.name,
            description: s.description,
            procedure: s.procedure,
            success_context: s.success_context,
            usage_count: s.usage_count,
            last_used_at: s.last_used_at,
            evidence_source: s.evidence_source,
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Memory lifecycle IPC commands
// ---------------------------------------------------------------------------

/// Reject a memory (mark as rejected)
#[tauri::command]
pub async fn reject_memory(memory_id: i64, reason: Option<String>) -> Result<(), String> {
    let db = open_memory_db()?;
    let store = AgentMemoryStore::new(&db);
    store
        .reject_with_reason(memory_id, reason.as_deref(), "user")
        .map_err(|e| e.to_string())
}

/// Archive a memory (mark as archived, excluded from recall)
#[tauri::command]
pub async fn archive_memory(memory_id: i64) -> Result<(), String> {
    let db = open_memory_db()?;
    let conn = db.conn.lock().map_err(|e| e.to_string())?;
    conn.execute(
        "UPDATE agent_memories SET lifecycle = 'archived', updated_at = datetime('now') WHERE id = ?1",
        [memory_id],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Integration note for main_loop.rs
// ---------------------------------------------------------------------------

// FUTURE: When toasting, call build_activity_context() to get ReminderContext
// let context = memory_core.build_activity_context(&activity_note)?;
//
// Example integration in main_loop.rs:
// ```rust
// if let Some(pending) = pending_confirmation {
//     let activity_note = ActivityNote {
//         window_title: current_window.title.clone(),
//         content_text: pending.task_text.clone(),
//         timestamp: Utc::now(),
//         current_thread_id: None,
//     };
//     match memory_core.competition().build_reminder_context(&activity_note) {
//         Ok(ctx) => {
//             log::info!("Reminder context built with {} evidence refs", ctx.evidence_refs.len());
//         }
//         Err(e) => {
//             log::warn!("Failed to build reminder context: {}", e);
//         }
//     }
// }
// ```
