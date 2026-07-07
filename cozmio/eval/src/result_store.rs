use cozmio_memory::{Database, MemoryError};
use rusqlite::params;

use super::types::{EvaluationResult, Judgment};

/// Store for persisting and querying EvaluationResult records.
pub struct EvaluationResultStore<'a>(&'a Database);

impl<'a> EvaluationResultStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new evaluation result into the store.
    pub fn save_result(&self, result: &EvaluationResult) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO evaluation_results (
                id, sample_id, judgment, groundedness_notes,
                recommendation, evaluated_by, evaluated_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                result.id,
                result.sample_id,
                result.judgment.to_string(),
                result.groundedness_notes,
                result.recommendation,
                result.evaluated_by,
                result.evaluated_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieve a single evaluation result by its sample_id.
    pub fn get_result(&self, sample_id: &str) -> Result<Option<EvaluationResult>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sample_id, judgment, groundedness_notes,
                    recommendation, evaluated_by, evaluated_at
             FROM evaluation_results WHERE sample_id = ?1",
        )?;
        let mut rows = stmt.query(params![sample_id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_result(row)?))
        } else {
            Ok(None)
        }
    }

    /// List evaluation results ordered by evaluated_at DESC, limited to `limit`.
    pub fn get_results(&self, limit: usize) -> Result<Vec<EvaluationResult>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sample_id, judgment, groundedness_notes,
                    recommendation, evaluated_by, evaluated_at
             FROM evaluation_results ORDER BY evaluated_at DESC LIMIT ?1",
        )?;
        let mut results = Vec::new();
        let mut rows = stmt.query(params![limit as i64])?;
        while let Some(row) = rows.next()? {
            results.push(self.row_to_result(row)?);
        }
        Ok(results)
    }

    fn row_to_result(&self, row: &rusqlite::Row) -> Result<EvaluationResult, MemoryError> {
        let judgment_str: String = row.get(2)?;
        let judgment = Judgment::from_str(&judgment_str).ok_or_else(|| {
            MemoryError::NotFound("Invalid judgment value in database".to_string())
        })?;
        Ok(EvaluationResult {
            id: row.get(0)?,
            sample_id: row.get(1)?,
            judgment,
            groundedness_notes: row.get(3)?,
            recommendation: row.get(4)?,
            evaluated_by: row.get(5)?,
            evaluated_at: row.get(6)?,
        })
    }
}
