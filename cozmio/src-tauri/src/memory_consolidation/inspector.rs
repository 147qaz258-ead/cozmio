use cozmio_memory::{AgentMemory, AgentMemoryStore, Database};

use super::runner::{agent_memory_to_dto, load_latest_runtime_recall_admission, parse_sqlite_time};
use super::types::*;

pub fn list_agent_memories_impl(
    db: &Database,
    limit: usize,
) -> Result<Vec<AgentMemoryDto>, String> {
    let store = AgentMemoryStore::new(db);
    let mut memories = store
        .list_active()
        .map_err(|e| e.to_string())?
        .into_iter()
        .rev()
        .take(limit)
        .map(agent_memory_to_dto)
        .collect::<Vec<_>>();
    memories.sort_by(|left, right| right.updated_at.cmp(&left.updated_at));
    Ok(memories)
}

#[allow(dead_code)]
pub(super) fn list_all_agent_memories_impl(
    db: &Database,
    limit: usize,
) -> Result<Vec<AgentMemoryDto>, String> {
    list_agent_memories_by_filter(db, limit, |_| true)
}

pub(super) fn list_agent_memories_by_filter<F>(
    db: &Database,
    limit: usize,
    include: F,
) -> Result<Vec<AgentMemoryDto>, String>
where
    F: Fn(&AgentMemoryDto) -> bool,
{
    let conn = db.conn.lock().unwrap();
    let sql = format!(
        "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at
         FROM agent_memories
         ORDER BY updated_at DESC, id DESC
         LIMIT {}",
        limit
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok(AgentMemory {
                id: Some(row.get(0)?),
                body: row.get(1)?,
                layer: row.get(2)?,
                lifecycle: row.get(3)?,
                source_refs_json: row.get(4)?,
                supersedes_id: row.get(5)?,
                producer: row.get(6)?,
                used_count: row.get(7)?,
                last_used_at: row.get(8)?,
                created_at: row.get(9)?,
                updated_at: row.get(10)?,
                rejected_reason: row.get(11)?,
                expires_at: row.get(12)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
        .map(|memories| {
            memories
                .into_iter()
                .map(agent_memory_to_dto)
                .filter(include)
                .collect()
        })
}

pub(super) fn list_recent_memory_operations_impl(
    db: &Database,
    limit: usize,
) -> Result<Vec<MemoryOperationDto>, String> {
    let conn = db.conn.lock().unwrap();
    let sql = format!(
        "SELECT id, operation_type, target_memory_id, resulting_memory_id, body,
                source_refs_json, status, error_text, producer, created_at
         FROM memory_operations
         ORDER BY id DESC
         LIMIT {}",
        limit
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let source_refs_json: String = row.get(5)?;
            let created_at: Option<String> = row.get(9)?;
            Ok(MemoryOperationDto {
                operation_id: row.get::<_, i64>(0)?.to_string(),
                created_at: parse_sqlite_time(created_at.as_deref()).unwrap_or_default(),
                operation_type: row.get(1)?,
                target_memory_id: row.get::<_, Option<i64>>(2)?.map(|id| id.to_string()),
                resulting_memory_id: row.get::<_, Option<i64>>(3)?.map(|id| id.to_string()),
                body: row.get(4)?,
                source_refs: serde_json::from_str(&source_refs_json).unwrap_or_default(),
                status: row.get(6)?,
                error_text: row.get(7)?,
                producer: row.get(8)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub(super) fn list_recent_consolidation_runs_impl(
    db: &Database,
    limit: usize,
) -> Result<Vec<ConsolidationRunSummaryDto>, String> {
    let conn = db.conn.lock().unwrap();
    let sql = format!(
        "SELECT id, trigger_kind, route, packet_json, model_name, output_text, status,
                error_text, created_at, completed_at
         FROM consolidation_runs
         ORDER BY id DESC
         LIMIT {}",
        limit
    );
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            let packet_json: String = row.get(3)?;
            let packet: Option<ConsolidationPacket> = serde_json::from_str(&packet_json).ok();
            let created_at: Option<String> = row.get(8)?;
            let completed_at: Option<String> = row.get(9)?;
            Ok(ConsolidationRunSummaryDto {
                run_id: row.get::<_, i64>(0)?.to_string(),
                trigger_kind: row.get(1)?,
                route: row.get(2)?,
                status: row.get(6)?,
                model_name: row.get(4)?,
                output_text: row.get(5)?,
                error_text: row.get(7)?,
                created_at: parse_sqlite_time(created_at.as_deref()).unwrap_or_default(),
                completed_at: parse_sqlite_time(completed_at.as_deref()),
                packet_id: packet.as_ref().map(|packet| packet.packet_id.clone()),
                packet_source_count: packet
                    .as_ref()
                    .map(|packet| packet.sources.len())
                    .unwrap_or(0),
                packet_related_memory_count: packet
                    .as_ref()
                    .map(|packet| packet.related_memories.len())
                    .unwrap_or(0),
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())
}

pub fn get_memory_inspector_snapshot_impl(
    db: &Database,
    limit: usize,
) -> Result<MemoryInspectorSnapshot, String> {
    let limit = limit.clamp(1, 100);
    let store = AgentMemoryStore::new(db);
    let memories_limit = limit.saturating_mul(3);
    Ok(MemoryInspectorSnapshot {
        memories: list_agent_memories_by_filter(db, memories_limit, |memory| {
            !crate::memory_consolidation::is_hot_context_proposal_layer(&memory.layer)
        })?
        .into_iter()
        .take(limit)
        .collect(),
        hot_context_proposals: list_agent_memories_by_filter(db, memories_limit, |memory| {
            crate::memory_consolidation::is_hot_context_proposal_layer(&memory.layer)
        })?
        .into_iter()
        .take(limit)
        .collect(),
        recent_experience_sources: store
            .recent_experience_sources(limit)
            .map_err(|e| e.to_string())?,
        recent_operations: list_recent_memory_operations_impl(db, limit)?,
        recent_consolidation_runs: list_recent_consolidation_runs_impl(db, limit)?,
        latest_runtime_recall_admission: load_latest_runtime_recall_admission(),
    })
}
