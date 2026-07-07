use super::*;

#[tauri::command]
pub async fn get_memory_stats() -> Result<MemoryStats, String> {
    let db = open_memory_db()?;

    let event_count = MemoryEventsStore::new(&db)
        .count()
        .map_err(|e| e.to_string())? as usize;

    let slice_count = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM context_slices", [], |row| row.get(0))
            .map_err(|e| e.to_string())?;
        count as usize
    };

    let thread_count = TaskThreadsStore::new(&db)
        .get_all()
        .map_err(|e| e.to_string())?
        .len();

    let decision_count = DecisionMemoryStore::new(&db)
        .get_all()
        .map_err(|e| e.to_string())?
        .len();

    let skill_count = SkillMemoryStore::new(&db)
        .get_all()
        .map_err(|e| e.to_string())?
        .len();

    let time_range = MemoryEventsStore::new(&db)
        .get_time_range()
        .ok()
        .filter(|(s, e)| !s.is_empty() && !e.is_empty());

    let source_distribution = {
        let conn = db.conn.lock().map_err(|e| e.to_string())?;
        let mut stmt = conn
            .prepare("SELECT source, COUNT(*) FROM memory_events GROUP BY source")
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)? as usize))
            })
            .map_err(|e| e.to_string())?;
        rows.filter_map(|r| r.ok()).collect()
    };

    Ok(MemoryStats {
        event_count,
        slice_count,
        thread_count,
        decision_count,
        skill_count,
        time_range,
        source_distribution,
    })
}

/// Import existing logs from action_log.jsonl (if present)
/// Returns import result with counts and any errors
#[tauri::command]
pub async fn import_existing_logs() -> Result<ImportResult, String> {
    use std::fs::File;
    use std::io::{BufRead, BufReader};

    let db = open_memory_db()?;
    let memory_dir = crate::Database::memory_dir();
    let log_path = memory_dir.join("action_log.jsonl");

    let mut result = ImportResult {
        events_imported: 0,
        slices_created: 0,
        errors: Vec::new(),
    };

    if !log_path.exists() {
        return Ok(result);
    }

    let file = File::open(&log_path).map_err(|e| e.to_string())?;
    let reader = BufReader::new(file);

    let events_store = MemoryEventsStore::new(&db);
    let slices_store = ContextSlicesStore::new(&db);

    for (line_num, line) in reader.lines().enumerate() {
        let line = match line {
            Ok(l) => l,
            Err(e) => {
                result
                    .errors
                    .push(format!("Line {}: read error: {}", line_num + 1, e));
                continue;
            }
        };

        #[derive(serde::Deserialize)]
        struct LogEntry {
            timestamp: Option<String>,
            window_title: Option<String>,
            content: Option<String>,
            source: Option<String>,
        }

        let entry: LogEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            Err(e) => {
                result
                    .errors
                    .push(format!("Line {}: parse error: {}", line_num + 1, e));
                continue;
            }
        };

        let timestamp = entry.timestamp.unwrap_or_else(|| Utc::now().to_rfc3339());
        let source = entry.source.unwrap_or_else(|| "imported".to_string());

        let event = crate::MemoryEvent {
            id: None,
            timestamp: timestamp.clone(),
            source: source.clone(),
            window_title: entry.window_title,
            content: entry.content.unwrap_or_default(),
            raw_ref: None,
            embedding: None,
            thread_id: None,
            evidence_source: source,
        };

        match events_store.insert(&event) {
            Ok(_) => result.events_imported += 1,
            Err(e) => {
                result
                    .errors
                    .push(format!("Line {}: insert error: {}", line_num + 1, e));
            }
        }
    }

    // Create a context slice summarizing the import
    if result.events_imported > 0 {
        let now = Utc::now();
        let slice = crate::ContextSlice {
            id: None,
            start_time: now.to_rfc3339(),
            end_time: now.to_rfc3339(),
            summary: format!(
                "Imported {} events from action_log.jsonl",
                result.events_imported
            ),
            entities: vec![],
            topics: vec![],
            raw_refs: vec![],
            evidence_source: "imported".to_string(),
        };
        if let Err(e) = slices_store.insert(&slice) {
            result.errors.push(format!("Slice creation error: {}", e));
        } else {
            result.slices_created += 1;
        }
    }

    Ok(result)
}

/// Search memory with query text, optional thread filter, and limit
#[tauri::command]
pub async fn search_memory(
    query: String,
    thread_id: Option<i64>,
    limit: usize,
) -> Result<SearchResultsDto, String> {
    let db = open_memory_db()?;
    let core = MemoryCore::new(&db, create_memory_embedding_provider());
    let search_engine = core.search_engine();

    let search_query = SearchQuery {
        text: Some(query),
        time_range: None,
        thread_id,
        limit,
    };

    let results = search_engine
        .search(&search_query)
        .map_err(|e| e.to_string())?;

    Ok(SearchResultsDto {
        events: results
            .events
            .into_iter()
            .map(|e| SearchResultDto {
                event_id: e.event_id,
                score: e.score,
                source: e.source,
                content: e.content,
                window_title: e.window_title,
                timestamp: e.timestamp,
                evidence_source: e.evidence_source,
                thread_id: e.thread_id,
            })
            .collect(),
        total_fts: results.total_fts,
        total_vec: results.total_vec,
    })
}

/// Build activity context from ActivityNote for toast/reply generation
#[tauri::command]
pub async fn build_activity_context(
    window_title: String,
    content_text: String,
    current_thread_id: Option<i64>,
) -> Result<ReminderContextDto, String> {
    let db = open_memory_db()?;
    let core = MemoryCore::new(&db, create_memory_embedding_provider());
    let competition = core.competition();

    let note = ActivityNote {
        window_title,
        content_text,
        timestamp: Utc::now(),
        current_thread_id,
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
