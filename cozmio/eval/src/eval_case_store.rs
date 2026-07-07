use cozmio_memory::{Database, MemoryError};
use rusqlite::params;

use super::types::{EvalCase, EvalInputFact};

/// Store for persisting and querying EvalCase records.
pub struct EvalCaseStore<'a>(&'a Database);

impl<'a> EvalCaseStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new eval case into the store.
    pub fn save_case(&self, case: &EvalCase) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let input_facts_json = serde_json::to_string(&case.input_facts)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        let expected_json = serde_json::to_string(&case.expected_behavior)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        let forbidden_json = serde_json::to_string(&case.forbidden_behavior)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        let required_json = serde_json::to_string(&case.required_evidence)
            .map_err(|e| MemoryError::NotFound(format!("JSON serialization error: {}", e)))?;
        conn.execute(
            "INSERT INTO eval_cases (
                id, title, input_facts, expected_behavior,
                forbidden_behavior, required_evidence, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                case.id,
                case.title,
                input_facts_json,
                expected_json,
                forbidden_json,
                required_json,
                case.created_at,
            ],
        )?;
        Ok(())
    }

    /// Retrieve a single eval case by its ID.
    pub fn get_case(&self, id: &str) -> Result<Option<EvalCase>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, input_facts, expected_behavior,
                    forbidden_behavior, required_evidence, created_at
             FROM eval_cases WHERE id = ?1",
        )?;
        let mut rows = stmt.query(params![id])?;
        if let Some(row) = rows.next()? {
            Ok(Some(self.row_to_case(row)?))
        } else {
            Ok(None)
        }
    }

    /// List eval cases ordered by created_at DESC, limited to `limit`.
    pub fn list_cases(&self, limit: usize) -> Result<Vec<EvalCase>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, title, input_facts, expected_behavior,
                    forbidden_behavior, required_evidence, created_at
             FROM eval_cases ORDER BY created_at DESC LIMIT ?1",
        )?;
        let mut cases = Vec::new();
        let mut rows = stmt.query(params![limit as i64])?;
        while let Some(row) = rows.next()? {
            cases.push(self.row_to_case(row)?);
        }
        Ok(cases)
    }

    /// Delete an eval case by its ID.
    pub fn delete_case(&self, id: &str) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.execute("DELETE FROM eval_cases WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn row_to_case(&self, row: &rusqlite::Row) -> Result<EvalCase, MemoryError> {
        let input_facts_json: String = row.get(2)?;
        let expected_json: String = row.get(3)?;
        let forbidden_json: String = row.get(4)?;
        let required_json: String = row.get(5)?;

        let input_facts: Vec<EvalInputFact> = serde_json::from_str(&input_facts_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;
        let expected_behavior: Vec<String> = serde_json::from_str(&expected_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;
        let forbidden_behavior: Vec<String> = serde_json::from_str(&forbidden_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;
        let required_evidence: Vec<String> = serde_json::from_str(&required_json)
            .map_err(|e| MemoryError::NotFound(format!("JSON parse error: {}", e)))?;

        Ok(EvalCase {
            id: row.get(0)?,
            title: row.get(1)?,
            input_facts,
            expected_behavior,
            forbidden_behavior,
            required_evidence,
            created_at: row.get(6)?,
        })
    }
}
