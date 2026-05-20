use cozmio_memory::{Database, MemoryError};
use rusqlite::params;

use super::types::EvaluationSample;

/// Store for persisting and querying EvaluationSample records.
pub struct EvaluationSampleStore<'a>(&'a Database);

impl<'a> EvaluationSampleStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new evaluation sample into the store.
    pub fn save_sample(&self, sample: &EvaluationSample) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO evaluation_samples (
                id, source_trace_id, screenshot_path, window_facts_json,
                context_pack_summary, model_raw_output, user_action_description,
                execution_result_summary, captured_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                sample.id,
                sample.source_trace_id,
                sample.screenshot_path,
                sample.window_facts_json,
                sample.context_pack_summary,
                sample.model_raw_output,
                sample.user_action_description,
                sample.execution_result_summary,
                sample.captured_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieve a single evaluation sample by its ID.
    pub fn get_sample(&self, id: &str) -> Result<Option<EvaluationSample>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source_trace_id, screenshot_path, window_facts_json,
                    context_pack_summary, model_raw_output, user_action_description,
                    execution_result_summary, captured_at
             FROM evaluation_samples WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_sample(row)?))
        } else {
            Ok(None)
        }
    }

    /// List evaluation samples ordered by captured_at DESC, limited to `limit`.
    pub fn get_samples(&self, limit: usize) -> Result<Vec<EvaluationSample>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, source_trace_id, screenshot_path, window_facts_json,
                    context_pack_summary, model_raw_output, user_action_description,
                    execution_result_summary, captured_at
             FROM evaluation_samples ORDER BY captured_at DESC LIMIT ?1",
        )?;
        let mut samples = Vec::new();
        let mut rows = stmt.query(params![limit as i64])?;
        while let Some(row) = rows.next()? {
            samples.push(self.row_to_sample(row)?);
        }
        Ok(samples)
    }

    /// Check whether a sample with the given source_trace_id already exists.
    pub fn sample_exists(&self, trace_id: &str) -> Result<bool, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt =
            conn.prepare("SELECT 1 FROM evaluation_samples WHERE source_trace_id = ?1 LIMIT 1")?;
        let exists = stmt.query(params![trace_id])?.next()?.is_some();
        Ok(exists)
    }

    fn row_to_sample(&self, row: &rusqlite::Row) -> Result<EvaluationSample, MemoryError> {
        Ok(EvaluationSample {
            id: row.get(0)?,
            source_trace_id: row.get(1)?,
            screenshot_path: row.get(2)?,
            window_facts_json: row.get(3)?,
            context_pack_summary: row.get(4)?,
            model_raw_output: row.get(5)?,
            user_action_description: row.get(6)?,
            execution_result_summary: row.get(7)?,
            captured_at: row.get(8)?,
        })
    }
}
