use crate::agent_memory::{AgentMemoryStore, MemoryWrite};
use crate::db::Database;
use crate::error::MemoryError;
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

const PRODUCER: &str = "executor-memory-suggestion-channel";
const LAYER: &str = "hot_context_proposal";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutorMemorySuggestion {
    pub id: Option<i64>,
    pub raw_text: String,
    pub corrected_text: Option<String>,
    pub lifecycle: String,
    pub session_id: Option<String>,
    pub executor_id: Option<String>,
    pub provider: Option<String>,
    pub trace_id: Option<String>,
    pub event_id: Option<String>,
    pub accepted_memory_id: Option<i64>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

pub struct ExecutorMemorySuggestionStore<'a>(&'a Database);

impl<'a> ExecutorMemorySuggestionStore<'a> {
    pub fn new(db: &'a Database) -> Self {
        Self(db)
    }

    /// Insert a new pending suggestion, preserving raw_text and source refs.
    pub fn insert_pending(
        &self,
        raw_text: &str,
        session_id: Option<&str>,
        executor_id: Option<&str>,
        provider: Option<&str>,
        trace_id: Option<&str>,
        event_id: Option<&str>,
    ) -> Result<i64, MemoryError> {
        if raw_text.trim().is_empty() {
            return Err(MemoryError::InvalidInput(
                "raw_text must not be empty".to_string(),
            ));
        }
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO executor_memory_suggestions (
                raw_text, lifecycle, session_id, executor_id, provider, trace_id, event_id
             ) VALUES (?1, 'pending', ?2, ?3, ?4, ?5, ?6)",
            params![
                raw_text,
                session_id,
                executor_id,
                provider,
                trace_id,
                event_id
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Insert a pending suggestion unless this executor event was already captured.
    /// Returns the existing row id for duplicate event_id values.
    pub fn insert_pending_if_absent(
        &self,
        raw_text: &str,
        session_id: Option<&str>,
        executor_id: Option<&str>,
        provider: Option<&str>,
        trace_id: Option<&str>,
        event_id: Option<&str>,
    ) -> Result<i64, MemoryError> {
        if let Some(event_id) = event_id.filter(|value| !value.trim().is_empty()) {
            if let Some(existing_id) = self.get_id_by_event_id(event_id)? {
                return Ok(existing_id);
            }
        }
        self.insert_pending(
            raw_text,
            session_id,
            executor_id,
            provider,
            trace_id,
            event_id,
        )
    }

    pub fn get_id_by_event_id(&self, event_id: &str) -> Result<Option<i64>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        conn.query_row(
            "SELECT id FROM executor_memory_suggestions WHERE event_id = ?1 LIMIT 1",
            params![event_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(MemoryError::from)
    }

    /// List suggestions filtered by lifecycle.
    pub fn list_by_lifecycle(
        &self,
        lifecycle: &str,
    ) -> Result<Vec<ExecutorMemorySuggestion>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, raw_text, corrected_text, lifecycle, session_id, executor_id,
                    provider, trace_id, event_id, accepted_memory_id, created_at, updated_at
             FROM executor_memory_suggestions
             WHERE lifecycle = ?1
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map(params![lifecycle], |row| {
            Ok(ExecutorMemorySuggestion {
                id: row.get(0)?,
                raw_text: row.get(1)?,
                corrected_text: row.get(2)?,
                lifecycle: row.get(3)?,
                session_id: row.get(4)?,
                executor_id: row.get(5)?,
                provider: row.get(6)?,
                trace_id: row.get(7)?,
                event_id: row.get(8)?,
                accepted_memory_id: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    /// List all suggestions.
    pub fn list_all(&self) -> Result<Vec<ExecutorMemorySuggestion>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, raw_text, corrected_text, lifecycle, session_id, executor_id,
                    provider, trace_id, event_id, accepted_memory_id, created_at, updated_at
             FROM executor_memory_suggestions
             ORDER BY id ASC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(ExecutorMemorySuggestion {
                id: row.get(0)?,
                raw_text: row.get(1)?,
                corrected_text: row.get(2)?,
                lifecycle: row.get(3)?,
                session_id: row.get(4)?,
                executor_id: row.get(5)?,
                provider: row.get(6)?,
                trace_id: row.get(7)?,
                event_id: row.get(8)?,
                accepted_memory_id: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(MemoryError::from)
    }

    /// Accept a suggestion: write AgentMemory with body = corrected_text.unwrap_or(raw_text),
    /// mark the suggestion as accepted.
    /// Returns the accepted AgentMemory id.
    pub fn accept(
        &self,
        suggestion_id: i64,
        corrected_text: Option<&str>,
    ) -> Result<i64, MemoryError> {
        // Phase 1: Read suggestion and compute body/refs (scoped to drop lock)
        let (body, refs) = {
            let conn = self.0.conn.lock().unwrap();
            let mut stmt = conn.prepare(
                "SELECT id, raw_text, corrected_text, lifecycle, session_id, executor_id,
                        provider, trace_id, event_id, accepted_memory_id, created_at, updated_at
                 FROM executor_memory_suggestions WHERE id = ?1",
            )?;
            let suggestion: ExecutorMemorySuggestion =
                stmt.query_row(params![suggestion_id], |row| {
                    Ok(ExecutorMemorySuggestion {
                        id: row.get(0)?,
                        raw_text: row.get(1)?,
                        corrected_text: row.get(2)?,
                        lifecycle: row.get(3)?,
                        session_id: row.get(4)?,
                        executor_id: row.get(5)?,
                        provider: row.get(6)?,
                        trace_id: row.get(7)?,
                        event_id: row.get(8)?,
                        accepted_memory_id: row.get(9)?,
                        created_at: row.get(10)?,
                        updated_at: row.get(11)?,
                    })
                })?;

            if suggestion.lifecycle != "pending" {
                return Err(MemoryError::InvalidInput(format!(
                    "suggestion {} is not pending (current lifecycle: {})",
                    suggestion_id, suggestion.lifecycle
                )));
            }

            let body = corrected_text
                .map(|s| s.to_string())
                .or(suggestion.corrected_text.clone())
                .unwrap_or_else(|| suggestion.raw_text.clone());

            let mut refs = vec![
                format!("suggestion:{}", suggestion_id),
                format!("channel:executor-memory-suggestion"),
            ];
            if let Some(ref sid) = suggestion.session_id {
                refs.push(format!("session:{sid}"));
            }
            if let Some(ref eid) = suggestion.executor_id {
                refs.push(format!("executor:{eid}"));
            }
            if let Some(ref p) = suggestion.provider {
                refs.push(format!("provider:{p}"));
            }
            if let Some(ref tid) = suggestion.trace_id {
                refs.push(format!("trace:{tid}"));
            }
            if let Some(ref ev) = suggestion.event_id {
                refs.push(format!("event:{ev}"));
            }
            refs.push(format!("raw_ref:suggestion:{}", suggestion_id));

            (body, refs)
            // conn lock dropped here
        };

        // Phase 2: Write AgentMemory (acquires conn internally)
        let memory_store = AgentMemoryStore::new(self.0);
        let memory_id = memory_store.remember_memory(MemoryWrite {
            body,
            layer: LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: refs,
            supersedes_id: None,
            producer: PRODUCER.to_string(),
            expires_at: None,
        })?;

        // Phase 3: Update suggestion row (re-acquires conn)
        let conn = self.0.conn.lock().unwrap();
        conn.execute(
            "UPDATE executor_memory_suggestions
             SET lifecycle = 'accepted', accepted_memory_id = ?1, corrected_text = ?2,
                 updated_at = datetime('now')
             WHERE id = ?3",
            params![memory_id, corrected_text, suggestion_id],
        )?;

        Ok(memory_id)
    }

    /// Ignore a suggestion: mark as ignored, no memory write.
    pub fn ignore(&self, suggestion_id: i64) -> Result<(), MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let rows = conn.execute(
            "UPDATE executor_memory_suggestions
             SET lifecycle = 'ignored', updated_at = datetime('now')
             WHERE id = ?1 AND lifecycle = 'pending'",
            params![suggestion_id],
        )?;
        if rows == 0 {
            return Err(MemoryError::InvalidInput(format!(
                "suggestion {} not found or not pending",
                suggestion_id
            )));
        }
        Ok(())
    }

    /// Get a single suggestion by id.
    pub fn get(&self, id: i64) -> Result<Option<ExecutorMemorySuggestion>, MemoryError> {
        let conn = self.0.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, raw_text, corrected_text, lifecycle, session_id, executor_id,
                    provider, trace_id, event_id, accepted_memory_id, created_at, updated_at
             FROM executor_memory_suggestions WHERE id = ?1",
        )?;
        stmt.query_row(params![id], |row| {
            Ok(ExecutorMemorySuggestion {
                id: row.get(0)?,
                raw_text: row.get(1)?,
                corrected_text: row.get(2)?,
                lifecycle: row.get(3)?,
                session_id: row.get(4)?,
                executor_id: row.get(5)?,
                provider: row.get(6)?,
                trace_id: row.get(7)?,
                event_id: row.get(8)?,
                accepted_memory_id: row.get(9)?,
                created_at: row.get(10)?,
                updated_at: row.get(11)?,
            })
        })
        .optional()
        .map_err(MemoryError::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn test_db() -> Database {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("test_ems.db");
        let db = Database::new(&db_path).unwrap();
        crate::schema::run_migrations(&db).unwrap();
        db
    }

    #[test]
    fn insert_pending_preserves_raw_text_and_refs() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id = store
            .insert_pending(
                "Cozmio 记忆建议：用户偏好 cargo test",
                Some("sess1"),
                Some("relay"),
                Some("prov1"),
                Some("tr1"),
                Some("ev1"),
            )
            .unwrap();

        let suggestion = store.get(id).unwrap().unwrap();
        assert_eq!(suggestion.raw_text, "Cozmio 记忆建议：用户偏好 cargo test");
        assert_eq!(suggestion.lifecycle, "pending");
        assert_eq!(suggestion.session_id, Some("sess1".into()));
        assert_eq!(suggestion.executor_id, Some("relay".into()));
        assert_eq!(suggestion.provider, Some("prov1".into()));
        assert_eq!(suggestion.trace_id, Some("tr1".into()));
        assert_eq!(suggestion.event_id, Some("ev1".into()));
        assert_eq!(suggestion.accepted_memory_id, None);
    }

    #[test]
    fn insert_pending_if_absent_is_idempotent_for_event_id() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id1 = store
            .insert_pending_if_absent(
                "Cozmio Memory Suggestion: first",
                Some("sess1"),
                Some("relay"),
                Some("prov1"),
                Some("tr1"),
                Some("ev1"),
            )
            .unwrap();
        let id2 = store
            .insert_pending_if_absent(
                "Cozmio Memory Suggestion: first",
                Some("sess1"),
                Some("relay"),
                Some("prov1"),
                Some("tr1"),
                Some("ev1"),
            )
            .unwrap();

        assert_eq!(id1, id2);
        assert_eq!(store.list_all().unwrap().len(), 1);
    }

    #[test]
    fn accept_writes_agent_memory_with_producer_and_source_refs() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id = store
            .insert_pending(
                "Cozmio Memory Suggestion: prefer dark mode",
                Some("sess2"),
                Some("claude-code"),
                Some("prov2"),
                Some("tr2"),
                Some("ev2"),
            )
            .unwrap();

        let memory_id = store.accept(id, None).unwrap();

        // Verify AgentMemory was written
        let mem_store = AgentMemoryStore::new(&db);
        let memory = mem_store.get(memory_id).unwrap().unwrap();
        assert_eq!(memory.body, "Cozmio Memory Suggestion: prefer dark mode");
        assert_eq!(memory.producer, PRODUCER);
        assert_eq!(memory.layer, LAYER);
        assert_eq!(memory.lifecycle, "active");
        let refs: Vec<String> = serde_json::from_str(&memory.source_refs_json).unwrap();
        assert!(refs.contains(&format!("suggestion:{id}")));
        assert!(refs.contains(&"channel:executor-memory-suggestion".to_string()));
        assert!(refs.contains(&"session:sess2".to_string()));
        assert!(refs.contains(&"executor:claude-code".to_string()));
        assert!(refs.contains(&"provider:prov2".to_string()));
        assert!(refs.contains(&"trace:tr2".to_string()));
        assert!(refs.contains(&"event:ev2".to_string()));

        // Verify suggestion marked accepted
        let suggestion = store.get(id).unwrap().unwrap();
        assert_eq!(suggestion.lifecycle, "accepted");
        assert_eq!(suggestion.accepted_memory_id, Some(memory_id));
    }

    #[test]
    fn accept_with_corrected_text_uses_corrected() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id = store
            .insert_pending(
                "Cozmio 记忆建议：原始文本",
                Some("s"),
                None,
                None,
                None,
                None,
            )
            .unwrap();

        let memory_id = store.accept(id, Some("修正后的文本")).unwrap();

        let mem_store = AgentMemoryStore::new(&db);
        let memory = mem_store.get(memory_id).unwrap().unwrap();
        assert_eq!(memory.body, "修正后的文本");
    }

    #[test]
    fn ignore_marks_ignored_no_memory_write() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id = store
            .insert_pending(
                "Cozmio Memory Suggestion: ignore this",
                Some("s"),
                None,
                None,
                None,
                None,
            )
            .unwrap();

        store.ignore(id).unwrap();

        let suggestion = store.get(id).unwrap().unwrap();
        assert_eq!(suggestion.lifecycle, "ignored");
        assert_eq!(suggestion.accepted_memory_id, None);
    }

    #[test]
    fn ignore_non_pending_fails() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id = store
            .insert_pending("text", Some("s"), None, None, None, None)
            .unwrap();

        store.accept(id, None).unwrap();
        assert!(store.ignore(id).is_err());
    }

    #[test]
    fn accept_non_pending_fails() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id = store
            .insert_pending("text", Some("s"), None, None, None, None)
            .unwrap();

        store.ignore(id).unwrap();
        assert!(store.accept(id, None).is_err());
    }

    #[test]
    fn list_by_lifecycle_filters_correctly() {
        let db = test_db();
        let store = ExecutorMemorySuggestionStore::new(&db);
        let id1 = store
            .insert_pending("text1", None, None, None, None, None)
            .unwrap();
        let id2 = store
            .insert_pending("text2", None, None, None, None, None)
            .unwrap();
        store.accept(id1, None).unwrap();

        let pending = store.list_by_lifecycle("pending").unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].id, Some(id2));

        let accepted = store.list_by_lifecycle("accepted").unwrap();
        assert_eq!(accepted.len(), 1);
        assert_eq!(accepted[0].id, Some(id1));
    }
}
