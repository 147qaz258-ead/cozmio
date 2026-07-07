use crate::error::MemoryError;
use rusqlite::{params, OptionalExtension};

use super::store::AgentMemoryStore;
use super::types::*;

impl<'a> AgentMemoryStore<'a> {
    pub fn insert_experience_source(
        &self,
        source: &ExperienceSource,
    ) -> Result<String, MemoryError> {
        validate_non_empty("source ref", &source.source_ref)?;
        validate_non_empty("event kind", &source.event_kind)?;
        validate_non_empty("factual text", &source.factual_text)?;
        let artifact_refs_json = if source.artifact_refs_json.trim().is_empty() {
            "[]".to_string()
        } else {
            source.artifact_refs_json.clone()
        };
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO experience_sources (
                source_ref, timestamp, trace_id, session_id, event_kind, window_title,
                process_name, factual_text, raw_ref, artifact_refs_json
             ) VALUES (?1, COALESCE(?2, datetime('now')), ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                source.source_ref,
                source.timestamp,
                source.trace_id,
                source.session_id,
                source.event_kind,
                source.window_title,
                source.process_name,
                source.factual_text,
                source.raw_ref,
                artifact_refs_json,
            ],
        )?;
        Ok(source.source_ref.clone())
    }

    pub fn recent_experience_sources(
        &self,
        limit: usize,
    ) -> Result<Vec<ExperienceSource>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT source_ref, timestamp, trace_id, session_id, event_kind, window_title,
                    process_name, factual_text, raw_ref, artifact_refs_json
             FROM experience_sources ORDER BY timestamp DESC, source_ref DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], read_experience_source)?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    pub fn create_consolidation_run(
        &self,
        trigger_kind: &str,
        route: &str,
        packet_json: &str,
        model_name: Option<&str>,
    ) -> Result<i64, MemoryError> {
        validate_non_empty("trigger kind", trigger_kind)?;
        validate_non_empty("route", route)?;
        validate_non_empty("packet json", packet_json)?;
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO consolidation_runs (trigger_kind, route, packet_json, model_name, status)
             VALUES (?1, ?2, ?3, ?4, 'running')",
            params![trigger_kind, route, packet_json, model_name],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn complete_consolidation_run(
        &self,
        run_id: i64,
        output_text: &str,
    ) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE consolidation_runs
             SET output_text = ?2, status = 'completed', error_text = NULL, completed_at = datetime('now')
             WHERE id = ?1",
            params![run_id, output_text],
        )?;
        ensure_rows_affected(rows, "consolidation run", run_id)?;
        Ok(())
    }

    pub fn fail_consolidation_run(&self, run_id: i64, error_text: &str) -> Result<(), MemoryError> {
        validate_non_empty("error text", error_text)?;
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE consolidation_runs
             SET status = 'failed', error_text = ?2, completed_at = datetime('now')
             WHERE id = ?1",
            params![run_id, error_text],
        )?;
        ensure_rows_affected(rows, "consolidation run", run_id)?;
        Ok(())
    }

    pub fn get_consolidation_run(
        &self,
        run_id: i64,
    ) -> Result<Option<ConsolidationRun>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, trigger_kind, route, packet_json, model_name, output_text, status,
                    error_text, created_at, completed_at
             FROM consolidation_runs WHERE id = ?1",
        )?;
        stmt.query_row(params![run_id], read_consolidation_run)
            .optional()
            .map_err(MemoryError::from)
    }
}

fn read_experience_source(row: &rusqlite::Row<'_>) -> rusqlite::Result<ExperienceSource> {
    Ok(ExperienceSource {
        source_ref: row.get(0)?,
        timestamp: row.get(1)?,
        trace_id: row.get(2)?,
        session_id: row.get(3)?,
        event_kind: row.get(4)?,
        window_title: row.get(5)?,
        process_name: row.get(6)?,
        factual_text: row.get(7)?,
        raw_ref: row.get(8)?,
        artifact_refs_json: row.get(9)?,
    })
}

fn read_consolidation_run(row: &rusqlite::Row<'_>) -> rusqlite::Result<ConsolidationRun> {
    Ok(ConsolidationRun {
        id: Some(row.get(0)?),
        trigger_kind: row.get(1)?,
        route: row.get(2)?,
        packet_json: row.get(3)?,
        model_name: row.get(4)?,
        output_text: row.get(5)?,
        status: row.get(6)?,
        error_text: row.get(7)?,
        created_at: row.get(8)?,
        completed_at: row.get(9)?,
    })
}

fn validate_non_empty(field: &str, value: &str) -> Result<(), MemoryError> {
    if value.trim().is_empty() {
        return Err(MemoryError::Import(format!("{field} must not be empty")));
    }
    Ok(())
}

fn ensure_rows_affected(rows: usize, entity: &str, id: i64) -> Result<(), MemoryError> {
    if rows == 0 {
        return Err(MemoryError::NotFound(format!("{entity} {id}")));
    }
    Ok(())
}
