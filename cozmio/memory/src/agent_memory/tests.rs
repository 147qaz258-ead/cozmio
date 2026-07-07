use super::*;
use crate::db::Database;
use crate::embed_provider::EmbeddingProvider;
use crate::error::MemoryError;
use crate::schema::run_migrations;
use rusqlite::Connection;
use std::sync::Mutex;

struct StaticProvider {
    vector: Vec<f32>,
}

struct UnavailableProvider;

impl EmbeddingProvider for StaticProvider {
    fn embed(&self, _text: &str) -> Result<Vec<f32>, MemoryError> {
        Ok(self.vector.clone())
    }

    fn dimension(&self) -> usize {
        self.vector.len()
    }

    fn is_available(&self) -> bool {
        true
    }

    fn model_name(&self) -> &str {
        "test-provider"
    }

    fn provider_name(&self) -> &str {
        "static-test"
    }
}

impl EmbeddingProvider for UnavailableProvider {
    fn embed(&self, _text: &str) -> Result<Vec<f32>, MemoryError> {
        Err(MemoryError::EmbeddingDisabled)
    }

    fn dimension(&self) -> usize {
        384
    }

    fn is_available(&self) -> bool {
        false
    }

    fn unavailable_reason(&self) -> Option<&str> {
        Some("fastembed_initialization_failed:test")
    }

    fn model_name(&self) -> &str {
        "test-unavailable-provider"
    }

    fn provider_name(&self) -> &str {
        "unavailable-test"
    }
}

fn test_db() -> Database {
    let db = Database {
        conn: Mutex::new(Connection::open_in_memory().unwrap()),
    };
    run_migrations(&db).unwrap();
    db
}

fn memory(body: &str, layer: &str) -> AgentMemory {
    AgentMemory {
        id: None,
        body: body.to_string(),
        layer: layer.to_string(),
        lifecycle: "active".to_string(),
        source_refs_json: "[]".to_string(),
        supersedes_id: None,
        producer: "legacy-test".to_string(),
        used_count: 0,
        last_used_at: None,
        created_at: None,
        updated_at: None,
        rejected_reason: None,
        expires_at: None,
    }
}

fn source(source_ref: &str) -> ExperienceSource {
    ExperienceSource {
        source_ref: source_ref.to_string(),
        timestamp: None,
        trace_id: Some("trace-1".to_string()),
        session_id: Some("session-1".to_string()),
        event_kind: "popup_displayed".to_string(),
        window_title: Some("Cozmio".to_string()),
        process_name: Some("cozmio.exe".to_string()),
        factual_text: "Popup text was displayed to the user.".to_string(),
        raw_ref: Some("raw://popup/1".to_string()),
        artifact_refs_json: "[]".to_string(),
    }
}

fn write(body: &str, layer: &str, source_ref: &str) -> MemoryWrite {
    MemoryWrite {
        body: body.to_string(),
        layer: layer.to_string(),
        lifecycle: "active".to_string(),
        source_refs: vec![source_ref.to_string()],
        supersedes_id: None,
        producer: "consolidation-agent".to_string(),
        expires_at: None,
    }
}

#[test]
fn insert_get_and_list_active_round_trip_memory_body() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);

    let id = store
        .insert(&memory(
            "When editing this crate, keep model-facing memory as natural language.",
            "agent",
        ))
        .unwrap();

    let stored = store.get(id).unwrap().unwrap();
    assert_eq!(
        stored.body,
        "When editing this crate, keep model-facing memory as natural language."
    );
    assert_eq!(stored.layer, "agent");
    assert_eq!(stored.lifecycle, "active");
    assert_eq!(store.list_active().unwrap().len(), 1);
}

#[test]
fn reject_removes_memory_from_active_recall() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let id = store
        .insert(&memory(
            "Prefer targeted tests when touching cozmio_memory.",
            "agent",
        ))
        .unwrap();

    store.reject(id).unwrap();

    let stored = store.get(id).unwrap().unwrap();
    assert_eq!(stored.lifecycle, "rejected");
    assert!(store.list_active().unwrap().is_empty());
    assert!(store
        .recall_active_by_text("targeted tests", 10)
        .unwrap()
        .is_empty());
}

#[test]
fn mark_used_updates_usage_and_records_operation() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let id = store
        .insert(&memory(
            "Run the memory crate tests before reporting completion.",
            "agent",
        ))
        .unwrap();

    store.mark_used(id).unwrap();

    let stored = store.get(id).unwrap().unwrap();
    assert_eq!(stored.used_count, 1);
    assert!(stored.last_used_at.is_some());

    let operations = store.operations(id).unwrap();
    assert_eq!(operations.len(), 2);
    assert_eq!(operations[0].operation, "inserted");
    assert_eq!(operations[1].operation, "used");
}

#[test]
fn recall_active_by_text_returns_matching_active_memories_first_by_usage() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let first = store
        .insert(&memory(
            "Use natural language memory bodies for recall.",
            "agent",
        ))
        .unwrap();
    let second = store
        .insert(&memory(
            "Natural language notes should stay readable.",
            "agent",
        ))
        .unwrap();
    store.mark_used(second).unwrap();
    store.mark_used(second).unwrap();
    store.mark_used(first).unwrap();

    let recalled = store.recall_active_by_text("language", 10).unwrap();

    assert_eq!(recalled.len(), 2);
    assert_eq!(recalled[0].id, Some(second));
    assert_eq!(recalled[1].id, Some(first));
}

#[test]
fn recall_active_by_text_matches_partial_context_terms() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let matched = store
        .insert(&memory(
            "Source window: Cozmio - Claude Code. Model wrote: 继续推进自动记忆飞轮。",
            "episode",
        ))
        .unwrap();
    store
        .insert(&memory("A separate note about browser tabs.", "episode"))
        .unwrap();

    let recalled = store
        .recall_active_by_text("current_window title=Cozmio process=Code.exe 自动飞轮", 10)
        .unwrap();

    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].id, Some(matched));
}

#[test]
fn recall_active_hybrid_uses_vector_when_provider_and_embeddings_exist() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let vector_match = store
        .insert(&memory(
            "用户之前排查 Windows 文件资源管理器里的图片路径异常。",
            "episode",
        ))
        .unwrap();
    let other = store
        .insert(&memory("A different browser note.", "episode"))
        .unwrap();
    store
        .set_memory_embedding(vector_match, &[1.0, 0.0], "test-provider")
        .unwrap();
    store
        .set_memory_embedding(other, &[0.0, 1.0], "test-provider")
        .unwrap();
    let provider = StaticProvider {
        vector: vec![1.0, 0.0],
    };

    let recalled = store
        .recall_active_hybrid("图片目录打不开", 2, Some(&provider))
        .unwrap();

    assert_eq!(recalled[0].memory.id, Some(vector_match));
    assert_eq!(recalled[0].source, "hybrid_vector");
    assert_eq!(recalled[0].vector_score, Some(1.0));
    assert_eq!(recalled[0].fallback_reason, None);
}

#[test]
fn recall_active_hybrid_records_text_fallback_when_provider_missing() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let matched = store
        .insert(&memory(
            "Cozmio memory flywheel should enter popup context.",
            "episode",
        ))
        .unwrap();

    let recalled = store
        .recall_active_hybrid("memory flywheel", 2, None)
        .unwrap();

    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].memory.id, Some(matched));
    assert_eq!(recalled[0].source, "text_fallback");
    assert_eq!(
        recalled[0].fallback_reason.as_deref(),
        Some("embedding_provider_not_configured")
    );
    assert!(recalled[0].score > 0.0);
}

#[test]
fn recall_active_hybrid_records_provider_unavailable_reason() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let matched = store
        .insert(&memory(
            "Cozmio memory flywheel should enter popup context.",
            "episode",
        ))
        .unwrap();
    let provider = UnavailableProvider;

    let recalled = store
        .recall_active_hybrid("memory flywheel", 2, Some(&provider))
        .unwrap();

    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].memory.id, Some(matched));
    assert_eq!(recalled[0].source, "text_fallback");
    assert_eq!(
        recalled[0].fallback_reason.as_deref(),
        Some("fastembed_initialization_failed:test")
    );
}

#[test]
fn embed_pending_active_memories_writes_embedding_metadata() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let memory_id = store
        .remember_memory(write(
            "Session feedback fact. 用户点击\u{201c}没用\u{201d}：不要重复建议执行端。",
            "reflection",
            "experience:trace-live-proof:session_feedback_not_useful",
        ))
        .unwrap();
    let provider = StaticProvider {
        vector: vec![0.25, 0.75],
    };

    let result = store
        .embed_pending_active_memories(8, "test", provider.model_name(), &provider)
        .unwrap();

    assert_eq!(result.embedded, 1);
    assert_eq!(result.failed, 0);
    assert_eq!(result.model, "test-provider");
    assert_eq!(result.dimension, 2);
    assert_eq!(result.rows[0].memory_id, memory_id);
    assert_eq!(result.rows[0].status, "embedded");

    let conn = db.conn.lock().unwrap();
    let (embedding_len, model, dimension, generated_at): (i64, String, i64, String) = conn
        .query_row(
            "SELECT length(embedding), embedding_model, embedding_dimension, embedding_generated_at
             FROM agent_memories WHERE id = ?1",
            rusqlite::params![memory_id],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
        .unwrap();
    assert!(embedding_len > 0);
    assert_eq!(model, "test-provider");
    assert_eq!(dimension, 2);
    assert!(!generated_at.trim().is_empty());
}

#[test]
fn schema_migration_adds_target_columns_and_tables_idempotently() {
    let db = test_db();
    run_migrations(&db).unwrap();
    let conn = db.conn.lock().unwrap();
    let tables = [
        ("agent_memories", "source_refs_json"),
        ("agent_memories", "supersedes_id"),
        ("memory_operations", "operation_type"),
        ("memory_operations", "resulting_memory_id"),
        ("agent_memories", "embedding"),
        ("agent_memories", "embedding_dimension"),
        ("consolidation_runs", "packet_json"),
        ("experience_sources", "factual_text"),
    ];
    for (table, column) in tables {
        let found: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = ?1"),
                rusqlite::params![column],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table}.{column}");
    }
}

#[test]
fn source_run_and_operation_rows_round_trip() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    let recent = store.recent_experience_sources(10).unwrap();
    assert_eq!(recent.len(), 1);
    assert_eq!(recent[0].source_ref, "trace-1:event-1");
    assert_eq!(recent[0].event_kind, "popup_displayed");

    let run_id = store
        .create_consolidation_run(
            "after_feedback",
            "local",
            r#"{"source_refs":["trace-1:event-1"]}"#,
            Some("llava"),
        )
        .unwrap();
    store.complete_consolidation_run(run_id, "abstain").unwrap();
    let run = store.get_consolidation_run(run_id).unwrap().unwrap();
    assert_eq!(run.status, "completed");
    assert_eq!(run.output_text.as_deref(), Some("abstain"));
    assert!(run.completed_at.is_some());

    let op_id = store
        .record_operation(MemoryOperationRecord {
            id: None,
            operation_type: "abstain".to_string(),
            target_memory_id: None,
            resulting_memory_id: None,
            body: None,
            layer: None,
            source_refs_json: r#"["trace-1:event-1"]"#.to_string(),
            status: "applied".to_string(),
            error_text: None,
            producer: "consolidation-agent".to_string(),
            created_at: None,
        })
        .unwrap();
    assert!(op_id > 0);
}

#[test]
fn new_memory_writes_require_non_empty_source_refs() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let mut write = write(
        "Remember source-backed facts only.",
        "reflection",
        "trace-1:event-1",
    );
    write.source_refs.clear();

    let err = store.remember_memory(write).unwrap_err().to_string();
    assert!(err.contains("source ref"));
}

#[test]
fn reject_and_supersede_keep_memories_inspectable_but_out_of_recall() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();
    let rejected = store
        .remember_memory(write(
            "Use the old popup phrasing.",
            "reflection",
            "trace-1:event-1",
        ))
        .unwrap();
    let old = store
        .remember_memory(write(
            "Use detailed memory flywheel handoffs.",
            "procedure",
            "trace-1:event-1",
        ))
        .unwrap();

    store
        .reject_with_reason(rejected, Some("user rejected"), "developer")
        .unwrap();
    let replacement = store
        .supersede_memory(
            old,
            write(
                "Use concise memory flywheel handoffs.",
                "procedure",
                "trace-1:event-1",
            ),
        )
        .unwrap();

    assert_eq!(store.get(rejected).unwrap().unwrap().lifecycle, "rejected");
    assert_eq!(store.get(old).unwrap().unwrap().lifecycle, "superseded");
    assert_eq!(
        store.get(replacement).unwrap().unwrap().supersedes_id,
        Some(old)
    );

    let recalled = store
        .recall_active_by_text("memory flywheel handoffs popup", 10)
        .unwrap();
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].id, Some(replacement));
}

#[test]
fn supersede_failure_preserves_original_active_memory() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();
    let original = store
        .remember_memory(write(
            "Keep original active when replacement is invalid.",
            "procedure",
            "trace-1:event-1",
        ))
        .unwrap();
    let mut invalid = write(
        "Replacement without source refs should fail.",
        "procedure",
        "trace-1:event-1",
    );
    invalid.source_refs.clear();

    let err = store
        .supersede_memory(original, invalid)
        .unwrap_err()
        .to_string();

    assert!(err.contains("source ref"));
    assert_eq!(store.get(original).unwrap().unwrap().lifecycle, "active");
    let recalled = store
        .recall_active_by_text("original active replacement", 10)
        .unwrap();
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].id, Some(original));
}

#[test]
fn partial_consolidation_and_experience_schemas_upgrade_idempotently() {
    let db = Database {
        conn: Mutex::new(Connection::open_in_memory().unwrap()),
    };
    {
        let conn = db.conn.lock().unwrap();
        conn.execute(
            "CREATE TABLE consolidation_runs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                status TEXT NOT NULL DEFAULT 'running'
            )",
            [],
        )
        .unwrap();
        conn.execute(
            "CREATE TABLE experience_sources (
                source_ref TEXT PRIMARY KEY
            )",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO consolidation_runs (status) VALUES ('legacy')",
            [],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO experience_sources (source_ref) VALUES ('legacy-source')",
            [],
        )
        .unwrap();
    }

    run_migrations(&db).unwrap();
    run_migrations(&db).unwrap();

    let conn = db.conn.lock().unwrap();
    for (table, column) in [
        ("consolidation_runs", "trigger_kind"),
        ("consolidation_runs", "route"),
        ("consolidation_runs", "packet_json"),
        ("consolidation_runs", "completed_at"),
        ("experience_sources", "timestamp"),
        ("experience_sources", "event_kind"),
        ("experience_sources", "factual_text"),
        ("experience_sources", "artifact_refs_json"),
    ] {
        let found: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = ?1"),
                rusqlite::params![column],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(found, 1, "missing {table}.{column}");
    }
    let packet_json: String = conn
        .query_row(
            "SELECT packet_json FROM consolidation_runs WHERE id = 1",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let factual_text: String = conn
        .query_row(
            "SELECT factual_text FROM experience_sources WHERE source_ref = 'legacy-source'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(packet_json, "{}");
    assert_eq!(factual_text, "");
}

#[test]
fn missing_row_updates_return_errors() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);

    assert!(store
        .mark_used(404)
        .unwrap_err()
        .to_string()
        .contains("Not found"));
    assert!(store
        .reject_with_reason(404, Some("missing"), "test")
        .unwrap_err()
        .to_string()
        .contains("Not found"));
    assert!(store
        .complete_consolidation_run(404, "output")
        .unwrap_err()
        .to_string()
        .contains("Not found"));
    assert!(store
        .fail_consolidation_run(404, "failed")
        .unwrap_err()
        .to_string()
        .contains("Not found"));
}

#[test]
fn legal_lifecycle_transitions_succeed() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    // Draft -> Active
    let draft_id = store
        .remember_memory(MemoryWrite {
            lifecycle: "draft".to_string(),
            ..write("Draft memory.", "agent", "trace-1:event-1")
        })
        .unwrap();
    assert_eq!(store.get(draft_id).unwrap().unwrap().lifecycle, "draft");
    store
        .transition_lifecycle(draft_id, "active", "user", Some("promoted"))
        .unwrap();
    assert_eq!(store.get(draft_id).unwrap().unwrap().lifecycle, "active");

    // Active -> Expired
    store
        .transition_lifecycle(draft_id, "expired", "system", Some("ttl exceeded"))
        .unwrap();
    assert_eq!(store.get(draft_id).unwrap().unwrap().lifecycle, "expired");

    // Expired -> Archived
    store
        .transition_lifecycle(draft_id, "archived", "system", Some("cleanup"))
        .unwrap();
    assert_eq!(store.get(draft_id).unwrap().unwrap().lifecycle, "archived");
}

#[test]
fn draft_can_be_rejected() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    let draft_id = store
        .remember_memory(MemoryWrite {
            lifecycle: "draft".to_string(),
            ..write("Draft to reject.", "agent", "trace-1:event-1")
        })
        .unwrap();
    store
        .transition_lifecycle(draft_id, "rejected", "user", Some("not useful"))
        .unwrap();
    assert_eq!(store.get(draft_id).unwrap().unwrap().lifecycle, "rejected");
}

#[test]
fn rejected_and_superseded_can_be_archived() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    let rejected = store
        .remember_memory(write("Rejected memory.", "agent", "trace-1:event-1"))
        .unwrap();
    store
        .reject_with_reason(rejected, Some("bad data"), "test")
        .unwrap();
    store
        .transition_lifecycle(rejected, "archived", "system", Some("archiving rejected"))
        .unwrap();
    assert_eq!(store.get(rejected).unwrap().unwrap().lifecycle, "archived");

    let old = store
        .remember_memory(write("To be superseded.", "agent", "trace-1:event-1"))
        .unwrap();
    let _new = store
        .supersede_memory(old, write("Replacement.", "agent", "trace-1:event-1"))
        .unwrap();
    store
        .transition_lifecycle(old, "archived", "system", Some("archiving superseded"))
        .unwrap();
    assert_eq!(store.get(old).unwrap().unwrap().lifecycle, "archived");
}

#[test]
fn illegal_lifecycle_transitions_are_rejected() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    let active_id = store
        .remember_memory(write("Active memory.", "agent", "trace-1:event-1"))
        .unwrap();

    // Active -> Draft is illegal
    let err = store
        .transition_lifecycle(active_id, "draft", "system", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("cannot transition from 'active' to 'draft'"));

    // Active -> Rejected must go through reject(), not transition
    let err = store
        .transition_lifecycle(active_id, "rejected", "system", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("cannot transition from 'active' to 'rejected'"));

    // Active -> Archived is illegal (must go through expired first)
    let err = store
        .transition_lifecycle(active_id, "archived", "system", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("cannot transition from 'active' to 'archived'"));
}

#[test]
fn recall_excludes_expired_and_archived() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    let active = store
        .remember_memory(write("Active recall item.", "agent", "trace-1:event-1"))
        .unwrap();
    let expired = store
        .remember_memory(write("Expired recall item.", "agent", "trace-1:event-1"))
        .unwrap();
    store
        .transition_lifecycle(expired, "expired", "system", Some("ttl"))
        .unwrap();

    let recalled = store.recall_active_by_text("recall item", 10).unwrap();
    assert_eq!(recalled.len(), 1);
    assert_eq!(recalled[0].id, Some(active));
    assert_eq!(recalled[0].body, "Active recall item.");
}

#[test]
fn list_by_lifecycle_returns_correct_subset() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    store
        .remember_memory(write("Active one.", "agent", "trace-1:event-1"))
        .unwrap();
    let expired = store
        .remember_memory(write("Expired one.", "agent", "trace-1:event-1"))
        .unwrap();
    store
        .transition_lifecycle(expired, "expired", "system", Some("ttl"))
        .unwrap();

    let active_list = store.list_by_lifecycle("active").unwrap();
    assert_eq!(active_list.len(), 1);
    assert_eq!(active_list[0].body, "Active one.");

    let expired_list = store.list_by_lifecycle("expired").unwrap();
    assert_eq!(expired_list.len(), 1);
    assert_eq!(expired_list[0].body, "Expired one.");

    let archived_list = store.list_by_lifecycle("archived").unwrap();
    assert!(archived_list.is_empty());
}

#[test]
fn list_non_archived_returns_all_non_archived() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    store
        .remember_memory(write("Active.", "agent", "trace-1:event-1"))
        .unwrap();
    let rejected = store
        .remember_memory(write("Rejected.", "agent", "trace-1:event-1"))
        .unwrap();
    store.reject(rejected).unwrap();
    let expired = store
        .remember_memory(write("Expired.", "agent", "trace-1:event-1"))
        .unwrap();
    store
        .transition_lifecycle(expired, "expired", "system", Some("ttl"))
        .unwrap();

    let all = store.list_non_archived().unwrap();
    assert_eq!(all.len(), 3); // active + rejected + expired
    let lifecycles: Vec<&str> = all.iter().map(|m| m.lifecycle.as_str()).collect();
    assert!(lifecycles.contains(&"active"));
    assert!(lifecycles.contains(&"rejected"));
    assert!(lifecycles.contains(&"expired"));
    assert!(!lifecycles.contains(&"archived"));
}

#[test]
fn transition_records_actor_and_reason_in_operations() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&source("trace-1:event-1"))
        .unwrap();

    let id = store
        .remember_memory(MemoryWrite {
            lifecycle: "draft".to_string(),
            ..write("Draft with ops.", "agent", "trace-1:event-1")
        })
        .unwrap();
    store
        .transition_lifecycle(id, "active", "user", Some("approved by user"))
        .unwrap();

    let ops = store.operations(id).unwrap();
    let lifecycle_op = ops
        .iter()
        .find(|op| op.operation == "lifecycle_active")
        .expect("lifecycle_active operation should exist");
    assert_eq!(lifecycle_op.lifecycle, "active");
}
