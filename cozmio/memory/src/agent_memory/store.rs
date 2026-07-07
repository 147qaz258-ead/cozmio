use crate::db::Database;
use crate::error::MemoryError;
use rusqlite::{params, OptionalExtension};

use super::types::*;

pub struct AgentMemoryStore<'a>(pub(crate) &'a Database);

impl<'a> AgentMemoryStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Legacy/bootstrap insert API. Keeps compatibility with earlier callers that did not yet
    /// provide provenance. New memory writes should use `remember_memory` with source refs.
    pub fn insert(&self, memory: &AgentMemory) -> Result<i64, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let source_refs_json = if memory.source_refs_json.trim().is_empty() {
            "[]".to_string()
        } else {
            memory.source_refs_json.clone()
        };
        let producer = if memory.producer.trim().is_empty() {
            "legacy".to_string()
        } else {
            memory.producer.clone()
        };
        conn.execute(
            "INSERT INTO agent_memories (
                body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                used_count, last_used_at, rejected_reason, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                memory.body,
                memory.layer,
                memory.lifecycle,
                source_refs_json,
                memory.supersedes_id,
                producer,
                memory.used_count,
                memory.last_used_at,
                memory.rejected_reason,
                memory.expires_at,
            ],
        )?;
        let id = conn.last_insert_rowid();
        insert_operation_row(
            &conn,
            "inserted",
            Some(id),
            Some(id),
            Some(&memory.body),
            Some(&memory.layer),
            Some(&source_refs_json),
            "applied",
            None,
            &producer,
        )?;
        Ok(id)
    }

    pub fn remember_memory(&self, write: MemoryWrite) -> Result<i64, MemoryError> {
        validate_non_empty("memory body", &write.body)?;
        validate_non_empty("memory layer", &write.layer)?;
        validate_non_empty("memory lifecycle", &write.lifecycle)?;
        validate_non_empty("memory producer", &write.producer)?;
        validate_source_refs(&write.source_refs)?;
        let source_refs_json = source_refs_json(&write.source_refs)?;

        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO agent_memories (
                body, layer, lifecycle, source_refs_json, supersedes_id, producer, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                write.body,
                write.layer,
                write.lifecycle,
                source_refs_json,
                write.supersedes_id,
                write.producer,
                write.expires_at,
            ],
        )?;
        let id = conn.last_insert_rowid();
        insert_operation_row(
            &conn,
            "remembered",
            write.supersedes_id,
            Some(id),
            Some(&write.body),
            Some(&write.layer),
            Some(&source_refs_json),
            "applied",
            None,
            &write.producer,
        )?;
        Ok(id)
    }

    pub fn list_active(&self) -> Result<Vec<AgentMemory>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                    used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at
             FROM agent_memories
             WHERE lifecycle = 'active'
               AND (expires_at IS NULL OR expires_at > datetime('now'))
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], read_agent_memory)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    /// List memories that are active or draft (not rejected, archived, or expired).
    /// Used for deduplication checks before creating new memories.
    pub fn list_non_rejected(&self) -> Result<Vec<AgentMemory>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                    used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at
             FROM agent_memories
             WHERE lifecycle IN ('active', 'draft')
               AND (expires_at IS NULL OR expires_at > datetime('now'))
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], read_agent_memory)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    pub fn get(&self, id: i64) -> Result<Option<AgentMemory>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                    used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at
             FROM agent_memories WHERE id = ?1",
        )?;
        stmt.query_row(params![id], read_agent_memory)
            .optional()
            .map_err(MemoryError::from)
    }

    pub fn reject(&self, id: i64) -> Result<(), MemoryError> {
        self.reject_with_reason(id, None, "system")
    }

    pub fn reject_with_reason(
        &self,
        id: i64,
        reason: Option<&str>,
        producer: &str,
    ) -> Result<(), MemoryError> {
        validate_non_empty("producer", producer)?;
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE agent_memories
             SET lifecycle = 'rejected', rejected_reason = ?2, updated_at = datetime('now')
             WHERE id = ?1",
            params![id, reason],
        )?;
        ensure_rows_affected(rows, "agent memory", id)?;
        self.log_current_with_type(&conn, id, "rejected", producer)
    }

    /// Promote a draft memory to active status
    pub fn promote_to_active(&self, memory_id: i64) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE agent_memories SET lifecycle = 'active', updated_at = datetime('now') WHERE id = ?1 AND lifecycle = 'draft'",
            params![memory_id],
        )?;
        ensure_rows_affected(rows, "agent memory", memory_id)?;
        Ok(())
    }

    /// Transition a memory to a new lifecycle state with actor and reason.
    /// Validates legal transitions; rejects illegal ones.
    pub fn transition_lifecycle(
        &self,
        memory_id: i64,
        target_lifecycle: &str,
        actor: &str,
        reason: Option<&str>,
    ) -> Result<(), MemoryError> {
        validate_non_empty("target lifecycle", target_lifecycle)?;
        validate_non_empty("actor", actor)?;
        let conn = self.0.conn.lock().unwrap();

        let current: String = conn
            .query_row(
                "SELECT lifecycle FROM agent_memories WHERE id = ?1",
                params![memory_id],
                |row| row.get(0),
            )
            .map_err(|_| MemoryError::NotFound(format!("agent memory {memory_id}")))?;

        if !is_legal_transition(&current, target_lifecycle) {
            return Err(MemoryError::InvalidLifecycle(format!(
                "cannot transition from '{current}' to '{target_lifecycle}'"
            )));
        }

        let rows = conn.execute(
            "UPDATE agent_memories SET lifecycle = ?2, updated_at = datetime('now') WHERE id = ?1",
            params![memory_id, target_lifecycle],
        )?;
        ensure_rows_affected(rows, "agent memory", memory_id)?;

        conn.execute(
            "INSERT INTO memory_operations (
                memory_id, operation, operation_type, target_memory_id, resulting_memory_id,
                layer, lifecycle, body, source_refs_json, status, error_text, producer
             )
             SELECT id, ?1, ?1, id, id, layer, lifecycle, body, source_refs_json, 'applied', ?3, ?4
             FROM agent_memories WHERE id = ?2",
            params![
                format!("lifecycle_{target_lifecycle}"),
                memory_id,
                reason,
                actor
            ],
        )?;
        Ok(())
    }

    /// List memories with a specific lifecycle state.
    /// Used for debugger/eval surfaces where non-active memories are visible.
    pub fn list_by_lifecycle(&self, lifecycle: &str) -> Result<Vec<AgentMemory>, MemoryError> {
        validate_non_empty("lifecycle", lifecycle)?;
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                    used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at
             FROM agent_memories
             WHERE lifecycle = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![lifecycle], read_agent_memory)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    /// List all non-archived memories (active, draft, rejected, superseded, expired).
    /// For debugger/eval surfaces that show full lifecycle state.
    pub fn list_non_archived(&self) -> Result<Vec<AgentMemory>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, body, layer, lifecycle, source_refs_json, supersedes_id, producer,
                    used_count, last_used_at, created_at, updated_at, rejected_reason, expires_at
             FROM agent_memories
             WHERE lifecycle NOT IN ('archived')
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], read_agent_memory)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    pub fn supersede_memory(&self, old_id: i64, write: MemoryWrite) -> Result<i64, MemoryError> {
        validate_non_empty("memory body", &write.body)?;
        validate_non_empty("memory layer", &write.layer)?;
        validate_non_empty("memory lifecycle", &write.lifecycle)?;
        validate_non_empty("memory producer", &write.producer)?;
        validate_source_refs(&write.source_refs)?;
        let source_refs_json = source_refs_json(&write.source_refs)?;

        let mut conn = self.0.conn.lock().unwrap();
        let tx = conn.transaction()?;
        let old_exists: Option<i64> = tx
            .query_row(
                "SELECT id FROM agent_memories WHERE id = ?1",
                params![old_id],
                |row| row.get(0),
            )
            .optional()?;
        if old_exists.is_none() {
            return Err(MemoryError::NotFound(format!("agent memory {old_id}")));
        }

        tx.execute(
            "INSERT INTO agent_memories (
                body, layer, lifecycle, source_refs_json, supersedes_id, producer, expires_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                write.body,
                write.layer,
                write.lifecycle,
                source_refs_json,
                old_id,
                write.producer,
                write.expires_at,
            ],
        )?;
        let new_id = tx.last_insert_rowid();
        insert_operation_row(
            &tx,
            "remembered",
            Some(old_id),
            Some(new_id),
            Some(&write.body),
            Some(&write.layer),
            Some(&source_refs_json),
            "applied",
            None,
            &write.producer,
        )?;

        let rows = tx.execute(
            "UPDATE agent_memories
             SET lifecycle = 'superseded', updated_at = datetime('now')
             WHERE id = ?1",
            params![old_id],
        )?;
        ensure_rows_affected(rows, "agent memory", old_id)?;
        self.log_current_with_type(&tx, old_id, "superseded", "system")?;
        tx.commit()?;
        Ok(new_id)
    }

    pub fn mark_used(&self, id: i64) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE agent_memories
             SET used_count = used_count + 1,
                 last_used_at = datetime('now'),
                 updated_at = datetime('now')
             WHERE id = ?1",
            params![id],
        )?;
        ensure_rows_affected(rows, "agent memory", id)?;
        self.log_current_with_type(&conn, id, "used", "system")
    }

    pub fn operations(&self, memory_id: i64) -> Result<Vec<MemoryOperation>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, memory_id, operation, layer, lifecycle, body, created_at
             FROM memory_operations WHERE memory_id = ?1 ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![memory_id], |row| {
            Ok(MemoryOperation {
                id: Some(row.get(0)?),
                memory_id: row.get(1)?,
                operation: row.get(2)?,
                layer: row.get(3)?,
                lifecycle: row.get(4)?,
                body: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    pub fn record_operation(&self, operation: MemoryOperationRecord) -> Result<i64, MemoryError> {
        validate_non_empty("operation type", &operation.operation_type)?;
        validate_non_empty("operation status", &operation.status)?;
        validate_non_empty("producer", &operation.producer)?;
        let conn = self.0.conn.lock().unwrap();
        insert_operation_row(
            &conn,
            &operation.operation_type,
            operation.target_memory_id,
            operation.resulting_memory_id,
            operation.body.as_deref(),
            operation.layer.as_deref(),
            Some(&operation.source_refs_json),
            &operation.status,
            operation.error_text.as_deref(),
            &operation.producer,
        )?;
        Ok(conn.last_insert_rowid())
    }

    fn log_current_with_type(
        &self,
        conn: &rusqlite::Connection,
        id: i64,
        operation_type: &str,
        producer: &str,
    ) -> Result<(), MemoryError> {
        conn.execute(
            "INSERT INTO memory_operations (
                memory_id, operation, operation_type, target_memory_id, resulting_memory_id,
                layer, lifecycle, body, source_refs_json, status, producer
             )
             SELECT id, ?1, ?1, id, id, layer, lifecycle, body, source_refs_json, 'applied', ?3
             FROM agent_memories WHERE id = ?2",
            params![operation_type, id, producer],
        )?;
        Ok(())
    }
}

fn insert_operation_row(
    conn: &rusqlite::Connection,
    operation_type: &str,
    target_memory_id: Option<i64>,
    resulting_memory_id: Option<i64>,
    body: Option<&str>,
    layer: Option<&str>,
    source_refs_json: Option<&str>,
    status: &str,
    error_text: Option<&str>,
    producer: &str,
) -> Result<(), MemoryError> {
    let legacy_memory_id = resulting_memory_id.or(target_memory_id).unwrap_or(0);
    let legacy_operation = operation_type;
    let legacy_layer = layer.unwrap_or("");
    let legacy_body = body.unwrap_or("");
    conn.execute(
        "INSERT INTO memory_operations (
            memory_id, operation, lifecycle, operation_type, target_memory_id, resulting_memory_id,
            body, layer, source_refs_json, status, error_text, producer
         ) VALUES (?1, ?2, 'active', ?3, ?4, ?5, ?6, ?7, COALESCE(?8, '[]'), ?9, ?10, ?11)",
        params![
            legacy_memory_id,
            legacy_operation,
            operation_type,
            target_memory_id,
            resulting_memory_id,
            legacy_body,
            legacy_layer,
            source_refs_json,
            status,
            error_text,
            producer,
        ],
    )?;
    if legacy_body.is_empty() {
        conn.execute(
            "UPDATE memory_operations SET body = '' WHERE id = last_insert_rowid()",
            [],
        )?;
    }
    Ok(())
}

fn read_agent_memory(row: &rusqlite::Row<'_>) -> rusqlite::Result<AgentMemory> {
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
}

/// Legal lifecycle transitions.
/// Draft -> Active, Rejected
/// Active -> Superseded, Expired
/// Superseded -> Archived
/// Rejected -> Archived
/// Expired -> Archived
fn is_legal_transition(from: &str, to: &str) -> bool {
    matches!(
        (from, to),
        ("draft", "active")
            | ("draft", "rejected")
            | ("active", "superseded")
            | ("active", "expired")
            | ("superseded", "archived")
            | ("rejected", "archived")
            | ("expired", "archived")
    )
}

fn ensure_rows_affected(rows: usize, entity: &str, id: i64) -> Result<(), MemoryError> {
    if rows == 0 {
        return Err(MemoryError::NotFound(format!("{entity} {id}")));
    }
    Ok(())
}

fn validate_non_empty(field: &str, value: &str) -> Result<(), MemoryError> {
    if value.trim().is_empty() {
        return Err(MemoryError::Import(format!("{field} must not be empty")));
    }
    Ok(())
}

fn validate_source_refs(source_refs: &[String]) -> Result<(), MemoryError> {
    if source_refs.is_empty()
        || source_refs
            .iter()
            .any(|source_ref| source_ref.trim().is_empty())
    {
        return Err(MemoryError::Import(
            "new memory writes require at least one non-empty source ref".to_string(),
        ));
    }
    Ok(())
}

fn source_refs_json(source_refs: &[String]) -> Result<String, MemoryError> {
    validate_source_refs(source_refs)?;
    serde_json::to_string(source_refs).map_err(MemoryError::from)
}
