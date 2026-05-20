use cozmio_memory::{Database, MemoryError};
use rusqlite::params;

use super::types::EvaluationFeedback;

/// Store for persisting and querying EvaluationFeedback records.
pub struct EvaluationFeedbackStore<'a>(&'a Database);

impl<'a> EvaluationFeedbackStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new evaluation feedback record.
    pub fn save_feedback(&self, feedback: &EvaluationFeedback) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO evaluation_feedback (
                id, sample_id, source_trace_id, producer, groundedness_notes,
                recommendation, created_at, status
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                feedback.id,
                feedback.sample_id,
                feedback.source_trace_id,
                feedback.producer,
                feedback.groundedness_notes,
                feedback.recommendation,
                feedback.created_at,
                feedback.status,
            ],
        )?;
        Ok(())
    }

    /// Get feedback by ID.
    pub fn get_feedback(&self, id: &str) -> Result<Option<EvaluationFeedback>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, sample_id, source_trace_id, producer, groundedness_notes,
                    recommendation, created_at, status
             FROM evaluation_feedback WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_feedback(row)?))
        } else {
            Ok(None)
        }
    }

    /// List feedback records ordered by created_at DESC, optionally filtered by status.
    pub fn get_feedback_list(
        &self,
        limit: usize,
        status: Option<&str>,
    ) -> Result<Vec<EvaluationFeedback>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let query = if status.is_some() {
            "SELECT id, sample_id, source_trace_id, producer, groundedness_notes,
                    recommendation, created_at, status
             FROM evaluation_feedback WHERE status = ?1 ORDER BY created_at DESC LIMIT ?2"
        } else {
            "SELECT id, sample_id, source_trace_id, producer, groundedness_notes,
                    recommendation, created_at, status
             FROM evaluation_feedback ORDER BY created_at DESC LIMIT ?1"
        };

        let mut feedbacks = Vec::new();
        if let Some(s) = status {
            let mut stmt = conn.prepare(query)?;
            let mut rows = stmt.query(params![s, limit as i64])?;
            while let Some(row) = rows.next()? {
                feedbacks.push(self.row_to_feedback(row)?);
            }
        } else {
            let mut stmt = conn.prepare(query)?;
            let mut rows = stmt.query(params![limit as i64])?;
            while let Some(row) = rows.next()? {
                feedbacks.push(self.row_to_feedback(row)?);
            }
        }
        Ok(feedbacks)
    }

    /// Update feedback status to "reviewed".
    pub fn mark_reviewed(&self, id: &str) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "UPDATE evaluation_feedback SET status = 'reviewed' WHERE id = ?1",
            params![id],
        )?;
        Ok(())
    }

    fn row_to_feedback(&self, row: &rusqlite::Row) -> Result<EvaluationFeedback, MemoryError> {
        Ok(EvaluationFeedback {
            id: row.get(0)?,
            sample_id: row.get(1)?,
            source_trace_id: row.get(2)?,
            producer: row.get(3)?,
            groundedness_notes: row.get(4)?,
            recommendation: row.get(5)?,
            created_at: row.get(6)?,
            status: row.get(7)?,
        })
    }
}
