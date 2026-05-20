mod types;
mod output_parser;
pub(crate) mod runner;
pub(crate) mod inspector;
mod privacy;

#[cfg(test)]
mod tests;

#[allow(unused_imports)]
pub use types::*;
pub use runner::{
    hot_context_path, open_memory_db, schedule_consolidation_after_event,
    schedule_idle_consolidation_if_due,
};
#[allow(unused_imports)]
pub use inspector::{
    get_memory_inspector_snapshot_impl, list_agent_memories_impl,
};

use cozmio_memory::{AgentMemoryStore, Database};

use runner::{
    create_memory, now_unix, stable_id, supersede_memory, normalize_source_refs,
    related_memories_for_packet, source_to_packet_input,
};
use output_parser::validate_memory_operation;
#[allow(unused_imports)]
use types::*;

pub fn apply_memory_operation_impl(
    db: &Database,
    packet: &ConsolidationPacket,
    input: MemoryOperationInput,
) -> Result<ApplyMemoryOperationResult, String> {
    let (layer, body, source_refs, producer) = validate_memory_operation(&input, packet)?;
    let created_at = now_unix();
    let operation_id = stable_id(
        "op",
        created_at,
        &format!(
            "{}:{:?}:{:?}:{:?}",
            input.operation_type, input.target_memory_id, body, source_refs
        ),
    );

    let mut operation = MemoryOperationDto {
        operation_id,
        created_at,
        operation_type: input.operation_type.clone(),
        target_memory_id: input.target_memory_id.clone(),
        resulting_memory_id: None,
        body: body.clone(),
        source_refs: source_refs.clone(),
        status: "accepted".to_string(),
        error_text: None,
        producer: producer.clone(),
    };

    if input.operation_type == ABSTAIN {
        return Ok(ApplyMemoryOperationResult {
            operation,
            memory: None,
        });
    }

    let store = AgentMemoryStore::new(db);
    if input.operation_type == REMOVE_OR_SUPERSEDE {
        let target = input
            .target_memory_id
            .as_deref()
            .ok_or_else(|| "target_memory_id is required for remove_or_supersede".to_string())?
            .parse::<i64>()
            .map_err(|e| e.to_string())?;
        if let (Some(layer), Some(body)) = (layer, body) {
            let memory = supersede_memory(
                &store,
                target,
                body,
                layer,
                source_refs.clone(),
                producer.clone(),
            )?;
            operation.resulting_memory_id = Some(memory.memory_id.clone());
            crate::experience_recorder::record_memory_feedback_with_store(
                &store,
                "memory_superseded",
                &target.to_string(),
                &format!(
                    "remove_or_supersede operation superseded memory_id={} resulting_memory_id={}",
                    target, memory.memory_id
                ),
                source_refs.clone(),
            )?;
            return Ok(ApplyMemoryOperationResult {
                operation,
                memory: Some(memory),
            });
        }
        store
            .reject_with_reason(
                target,
                Some("remove_or_supersede operation without successor body"),
                &producer,
            )
            .map_err(|e| e.to_string())?;
        crate::experience_recorder::record_memory_feedback_with_store(
            &store,
            "memory_rejected",
            &target.to_string(),
            &format!(
                "remove_or_supersede operation rejected memory_id={} without successor body",
                target
            ),
            source_refs.clone(),
        )?;
        return Ok(ApplyMemoryOperationResult {
            operation,
            memory: None,
        });
    }

    let layer = layer.ok_or_else(|| "layer is required for memory creation".to_string())?;
    let body = body.ok_or_else(|| "body is required for memory creation".to_string())?;
    let memory = create_memory(&store, body, layer, source_refs.clone(), producer.clone())?;
    operation.resulting_memory_id = Some(memory.memory_id.clone());
    Ok(ApplyMemoryOperationResult {
        operation,
        memory: Some(memory),
    })
}

pub fn apply_memory_operation_command_path<F>(
    open_db: F,
    packet: ConsolidationPacket,
    input: MemoryOperationInput,
) -> Result<ApplyMemoryOperationResult, String>
where
    F: FnOnce() -> Result<Database, String>,
{
    let db = open_db()?;
    apply_memory_operation_impl(&db, &packet, input)
}

#[tauri::command]
pub fn apply_memory_operation(
    packet: ConsolidationPacket,
    input: MemoryOperationInput,
) -> Result<ApplyMemoryOperationResult, String> {
    apply_memory_operation_command_path(runner::open_memory_db, packet, input)
}

/// Read the current hot context file content (human_context.md).
/// Returns empty string if file does not exist.
#[tauri::command]
pub fn get_hot_context() -> String {
    runner::get_hot_context()
}

#[tauri::command]
pub fn apply_hot_context_proposal(memory_id: String) -> Result<(), String> {
    runner::apply_hot_context_proposal(memory_id)
}

/// Returns privacy routing status for the inspector.
/// All returned information is factual boundary data - no semantic inference about content sensitivity.
#[tauri::command]
pub fn get_privacy_routing_status() -> Result<PrivacyRoutingStatus, String> {
    privacy::get_privacy_routing_status()
}

#[tauri::command]
pub fn reject_agent_memory(memory_id: String, reason: Option<String>) -> Result<(), String> {
    privacy::reject_agent_memory(memory_id, reason)
}

fn clip(value: &str, max_chars: usize) -> String {
    let mut clipped: String = value.chars().take(max_chars).collect();
    if value.chars().count() > max_chars {
        clipped.push_str("...");
    }
    clipped.replace('\n', " ")
}

#[tauri::command]
pub fn prepare_memory_consolidation(
    sources: Vec<ConsolidationSourceInput>,
) -> Result<ConsolidationPacket, String> {
    runner::prepare_memory_consolidation_impl(sources)
}

#[tauri::command]
pub fn build_memory_consolidation_prompt() -> Result<ConsolidationPrompt, String> {
    let db = runner::open_memory_db()?;
    let store = AgentMemoryStore::new(&db);
    let packet = runner::build_consolidation_packet_from_store(
        &store,
        50,
        runner::load_current_hot_context_for_consolidation(),
    )?;
    runner::build_consolidation_prompt(&packet)
}

#[tauri::command]
pub fn run_manual_memory_consolidation(
    trigger_kind: String,
    operations: Vec<MemoryOperationInput>,
) -> Result<ConsolidationRunDto, String> {
    let db = runner::open_memory_db()?;
    runner::run_manual_consolidation_impl(&db, &trigger_kind, operations)
}

#[tauri::command]
pub fn list_agent_memories(limit: Option<usize>) -> Result<Vec<AgentMemoryDto>, String> {
    let db = runner::open_memory_db()?;
    inspector::list_agent_memories_impl(&db, limit.unwrap_or(20))
}

#[tauri::command]
pub fn get_memory_inspector_snapshot(
    limit: Option<usize>,
) -> Result<MemoryInspectorSnapshot, String> {
    let db = runner::open_memory_db()?;
    inspector::get_memory_inspector_snapshot_impl(&db, limit.unwrap_or(30))
}

#[tauri::command]
pub fn replay_traces(source_refs: Vec<String>) -> Result<ReplayTracesResult, String> {
    if source_refs.is_empty() {
        return Err("source_refs must be non-empty".to_string());
    }
    let db = runner::open_memory_db()?;
    let store = AgentMemoryStore::new(&db);
    let all_sources = store
        .recent_experience_sources(200)
        .map_err(|e| e.to_string())?;
    let matching: Vec<cozmio_memory::ExperienceSource> = all_sources
        .into_iter()
        .filter(|s| source_refs.contains(&s.source_ref))
        .collect();
    if matching.is_empty() {
        return Err("no matching sources found for the given source_refs".to_string());
    }
    let inputs: Vec<ConsolidationSourceInput> =
        matching.into_iter().map(source_to_packet_input).collect();
    let packet = runner::prepare_memory_consolidation_impl(inputs)?;
    let prompt = runner::build_consolidation_prompt(&packet)?;
    Ok(ReplayTracesResult {
        packet_id: packet.packet_id,
        sources_count: packet.sources.len(),
        prompt_preview: clip(&prompt.prompt, 500),
    })
}

#[tauri::command]
pub fn build_replay_comparison_report(
    source_refs: Vec<String>,
) -> Result<ReplayComparisonReport, String> {
    if source_refs.is_empty() {
        return Err("source_refs must be non-empty".to_string());
    }
    let db = runner::open_memory_db()?;
    let store = AgentMemoryStore::new(&db);

    // Get all sources matching the given source_refs
    let all_sources = store
        .recent_experience_sources(200)
        .map_err(|e| e.to_string())?;
    let matching: Vec<cozmio_memory::ExperienceSource> = all_sources
        .into_iter()
        .filter(|s| source_refs.contains(&s.source_ref))
        .collect();
    if matching.is_empty() {
        return Err("no matching sources found for the given source_refs".to_string());
    }

    // 1. WITH MEMORY: build packet with memories using prepare_memory_consolidation_impl
    let inputs_with_memories: Vec<ConsolidationSourceInput> = matching
        .clone()
        .into_iter()
        .map(source_to_packet_input)
        .collect();
    let mut packet_with_memory = runner::prepare_memory_consolidation_impl(inputs_with_memories)?;
    let current_hot_context = runner::load_current_hot_context_for_consolidation();
    let hot_context_chars = current_hot_context.len();
    packet_with_memory.current_hot_context = current_hot_context;
    // Attach related memories (admitted memories)
    let admitted_memories = related_memories_for_packet(&store, &packet_with_memory, 8)?;
    let admitted_memory_count = admitted_memories.len();
    packet_with_memory.related_memories = admitted_memories;
    let prompt_with_memory = runner::build_consolidation_prompt(&packet_with_memory)?;
    let with_memory_preview = clip(&prompt_with_memory.prompt, 500);

    // 2. WITHOUT MEMORY: build a factual-only packet (no admitted memories, no hot context)
    let inputs_without_memories: Vec<ConsolidationSourceInput> =
        matching.into_iter().map(source_to_packet_input).collect();
    let mut packet_without_memory = runner::prepare_memory_consolidation_impl(inputs_without_memories)?;
    // Ensure no admitted memories and no hot context
    packet_without_memory.related_memories = vec![];
    packet_without_memory.current_hot_context = String::new();
    let prompt_without_memory = runner::build_consolidation_prompt(&packet_without_memory)?;
    let without_memory_preview = clip(&prompt_without_memory.prompt, 500);

    Ok(ReplayComparisonReport {
        with_memory_preview,
        without_memory_preview,
        source_count: packet_without_memory.sources.len(),
        admitted_memory_count,
        hot_context_chars,
    })
}

/// Get procedure recall statistics - returns total, active count and top procedures by use_count
#[tauri::command]
pub fn get_procedure_recall_stats() -> Result<ProcedureRecallStats, String> {
    let db = runner::open_memory_db()?;

    // Query all procedure memories
    let conn = db.conn.lock().unwrap();
    let sql = format!(
        "SELECT id, body, used_count, last_used_at
         FROM agent_memories
         WHERE layer = 'procedure'
         ORDER BY used_count DESC"
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;

    // Collect all rows first to release the statement before dropping conn
    let raw_rows: Vec<Result<(i64, String, i64, Option<String>), _>> = stmt
        .query_map([], |row| {
            let last_used_at_str: Option<String> = row.get(3)?;
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
                last_used_at_str,
            ))
        })
        .map_err(|e| e.to_string())?
        .collect();

    drop(stmt);
    drop(conn);

    let mut procedures: Vec<ProcedureUsageDto> = Vec::new();
    let mut total_use_count: usize = 0;
    let mut active_count: usize = 0;

    for row_result in raw_rows {
        let (id, body, used_count, last_used_at_str) = row_result.map_err(|e| e.to_string())?;
        total_use_count += used_count as usize;
        active_count += 1;

        let body_preview = body.chars().take(50).collect::<String>();
        let last_used_at = runner::parse_sqlite_time(last_used_at_str.as_deref()).unwrap_or(0);

        procedures.push(ProcedureUsageDto {
            memory_id: id.to_string(),
            body_preview,
            use_count: used_count as usize,
            last_used_at,
        });
    }

    let total_procedures = procedures.len();
    let top_procedures: Vec<ProcedureUsageDto> = procedures.into_iter().take(5).collect();

    Ok(ProcedureRecallStats {
        total_procedures,
        active_procedures: active_count,
        total_use_count,
        top_procedures,
    })
}

/// Increment the use_count for a procedure memory
#[tauri::command]
pub fn increment_procedure_use_count(memory_id: String) -> Result<i64, String> {
    let id = memory_id
        .trim()
        .parse::<i64>()
        .map_err(|error| format!("memory_id must be numeric: {}", error))?;

    let db = runner::open_memory_db()?;
    let store = AgentMemoryStore::new(&db);

    // Verify the memory exists and has layer = 'procedure'
    let memory = store
        .get(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Memory not found: {}", memory_id))?;

    if memory.layer != "procedure" {
        return Err(format!(
            "Memory {} has layer '{}', expected 'procedure'",
            memory_id, memory.layer
        ));
    }

    // Increment use_count
    store.mark_used(id).map_err(|e| e.to_string())?;
    // TODO: insert_usage_event not available on AgentMemoryStore
    // let _ = store.insert_usage_event(id, None, None, "manual_use", None);

    // Return the new use_count
    let updated_memory = store
        .get(id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Memory not found after update: {}", memory_id))?;

    Ok(updated_memory.used_count)
}
