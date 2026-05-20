use super::*;
use super::runner::*;
use super::inspector::*;
use super::privacy::*;
use cozmio_memory::{run_migrations, Database, ExperienceSource, MemoryWrite};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_DB_COUNTER: AtomicU64 = AtomicU64::new(0);

fn test_db_path(prefix: &str) -> PathBuf {
    let mut path = std::env::temp_dir();
    let id = TEST_DB_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.push(format!("{}_{}_{}.db", prefix, std::process::id(), id));
    let _ = std::fs::remove_file(&path);
    path
}

fn open_test_db_at(path: &PathBuf) -> Database {
    let db = Database::new(path).unwrap();
    run_migrations(&db).unwrap();
    db
}

fn test_db() -> Database {
    let path = test_db_path("cozmio_memory_consolidation");
    open_test_db_at(&path)
}

fn packet() -> ConsolidationPacket {
    prepare_memory_consolidation_impl(vec![
        ConsolidationSourceInput {
            source_kind: "model_output".to_string(),
            source_text: "Model said: use the existing command style.".to_string(),
            source_ref: Some("model:1".to_string()),
            timestamp: Some("2026-05-07T00:00:00Z".to_string()),
        },
        ConsolidationSourceInput {
            source_kind: "executor_result".to_string(),
            source_text: "Executor result: tests passed.".to_string(),
            source_ref: Some("executor:1".to_string()),
            timestamp: Some("2026-05-07T00:00:01Z".to_string()),
        },
    ])
    .unwrap()
}

#[test]
fn production_hot_context_loader_reads_known_human_context_file() {
    let path = test_db_path("cozmio_human_context").with_file_name(format!(
        "cozmio_human_context_{}_{}.md",
        std::process::id(),
        TEST_DB_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::write(&path, "\nStable hot context from disk.\n").unwrap();

    let loaded = runner::load_current_hot_context_from_path(&path);

    assert_eq!(loaded, "Stable hot context from disk.");
    let _ = std::fs::remove_file(path);
}

#[test]
fn production_hot_context_loader_marks_missing_source_unavailable() {
    let path = test_db_path("cozmio_missing_human_context").with_file_name(format!(
        "cozmio_missing_human_context_{}_{}.md",
        std::process::id(),
        TEST_DB_COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_file(&path);

    let loaded = runner::load_current_hot_context_from_path(&path);

    assert!(loaded.starts_with("[hot_context_unavailable: human_context.md not found at "));
    assert!(loaded.contains(&path.display().to_string()));
}

#[test]
fn memory_operation_validation_rejects_invalid_operation_type() {
    let packet = packet();
    let input = MemoryOperationInput {
        operation_type: "infer_intent".to_string(),
        layer: Some("episode".to_string()),
        body: Some("Preserve this text.".to_string()),
        source_refs: vec!["model:1".to_string()],
        target_memory_id: None,
        producer: None,
    };

    let err = validate_memory_operation(&input, &packet).unwrap_err();
    assert!(err.starts_with("Unsupported operation_type:"));
}

#[test]
fn memory_operation_validation_rejects_mismatched_required_layers() {
    let packet = packet();
    let cases = [
        (REMEMBER_EPISODE, "reflection", "episode"),
        (REMEMBER_REFLECTION, "episode", "reflection"),
        (REMEMBER_SKILL, "episode", "procedure"),
        (UPDATE_HOT_CONTEXT, "episode", "hot_context_proposal"),
    ];

    for (operation_type, provided_layer, required_layer) in cases {
        let input = MemoryOperationInput {
            operation_type: operation_type.to_string(),
            layer: Some(provided_layer.to_string()),
            body: Some("Body text.".to_string()),
            source_refs: vec!["model:1".to_string()],
            target_memory_id: None,
            producer: None,
        };

        let err = validate_memory_operation(&input, &packet).unwrap_err();
        assert!(
            err.contains(&format!(
                "operation_type {operation_type} requires layer {required_layer}, got {provided_layer}"
            )),
            "unexpected error for {operation_type}: {err}"
        );
    }
}

#[test]
fn memory_operation_validation_defaults_required_layers_when_omitted() {
    let packet = packet();
    let cases = [
        (REMEMBER_EPISODE, "episode"),
        (REMEMBER_REFLECTION, "reflection"),
        (REMEMBER_SKILL, "procedure"),
        (UPDATE_HOT_CONTEXT, "hot_context_proposal"),
    ];

    for (operation_type, required_layer) in cases {
        let input = MemoryOperationInput {
            operation_type: operation_type.to_string(),
            layer: None,
            body: Some("Body text.".to_string()),
            source_refs: vec!["model:1".to_string()],
            target_memory_id: None,
            producer: None,
        };

        let (layer, _, _, _) = validate_memory_operation(&input, &packet).unwrap();
        assert_eq!(layer.as_deref(), Some(required_layer));
    }
}

#[test]
fn apply_episode_creates_draft_memory_preserving_body() {
    let db = test_db();
    let packet = packet();
    let input = MemoryOperationInput {
        operation_type: REMEMBER_EPISODE.to_string(),
        layer: Some("episode".to_string()),
        body: Some("Model said: use the existing command style.".to_string()),
        source_refs: vec!["model:1".to_string()],
        target_memory_id: None,
        producer: None,
    };

    let result = apply_memory_operation_impl(&db, &packet, input).unwrap();
    let memory = result.memory.unwrap();
    assert_eq!(memory.lifecycle, "draft");
    assert_eq!(memory.layer, "episode");
    assert_eq!(memory.body, "Model said: use the existing command style.");
    assert_eq!(memory.source_refs, vec!["model:1".to_string()]);
    assert_eq!(memory.producer, DEFAULT_PRODUCER);
    assert_eq!(list_all_agent_memories_impl(&db, 10).unwrap().len(), 1);
}

#[test]
fn apply_abstain_creates_operation_without_memory() {
    let db = test_db();
    let packet = packet();
    let input = MemoryOperationInput {
        operation_type: ABSTAIN.to_string(),
        layer: None,
        body: Some("Agent output: no memory operation is warranted.".to_string()),
        source_refs: vec![],
        target_memory_id: None,
        producer: None,
    };

    let result = apply_memory_operation_impl(&db, &packet, input).unwrap();
    assert!(result.memory.is_none());
    assert_eq!(result.operation.status, "accepted");
    assert!(list_agent_memories_impl(&db, 10).unwrap().is_empty());
}

#[test]
fn public_apply_memory_operation_supersede_records_experience_source() {
    let db_path = test_db_path("cozmio_memory_command_supersede");
    let db = open_test_db_at(&db_path);
    let store = AgentMemoryStore::new(&db);
    let original_id = store
        .remember_memory(MemoryWrite {
            body: "Original command-facing memory.".to_string(),
            layer: "episode".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    drop(store);
    drop(db);
    let packet = packet();
    let open_path = db_path.clone();
    let result = apply_memory_operation_command_path(
        || Ok(open_test_db_at(&open_path)),
        packet,
        MemoryOperationInput {
            operation_type: REMOVE_OR_SUPERSEDE.to_string(),
            layer: Some("episode".to_string()),
            body: Some("Corrected command-facing memory.".to_string()),
            source_refs: vec!["model:1".to_string(), "executor:1".to_string()],
            target_memory_id: Some(original_id.to_string()),
            producer: Some("command-test".to_string()),
        },
    )
    .unwrap();

    let memory = result.memory.expect("expected successor memory");
    assert_eq!(memory.body, "Corrected command-facing memory.");
    assert_eq!(memory.supersedes, Some(original_id.to_string()));

    let verify_db = open_test_db_at(&db_path);
    let verify_store = AgentMemoryStore::new(&verify_db);
    assert_eq!(
        verify_store.get(original_id).unwrap().unwrap().lifecycle,
        "superseded"
    );
    let feedback = verify_store
        .recent_experience_sources(10)
        .unwrap()
        .into_iter()
        .find(|source| source.event_kind == "memory_superseded")
        .expect("expected command path memory_superseded source");
    assert_eq!(
        feedback.raw_ref.as_deref(),
        Some(format!("agent_memory:{original_id}").as_str())
    );
    assert!(feedback
        .factual_text
        .contains("remove_or_supersede operation superseded"));
    assert!(feedback.artifact_refs_json.contains("model:1"));
    assert!(feedback.artifact_refs_json.contains("executor:1"));
}

#[test]
fn public_apply_memory_operation_reject_only_records_experience_source() {
    let db_path = test_db_path("cozmio_memory_command_reject");
    let db = open_test_db_at(&db_path);
    let store = AgentMemoryStore::new(&db);
    let original_id = store
        .remember_memory(MemoryWrite {
            body: "Command-facing memory to reject.".to_string(),
            layer: "episode".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    drop(store);
    drop(db);
    let packet = packet();
    let open_path = db_path.clone();
    let result = apply_memory_operation_command_path(
        || Ok(open_test_db_at(&open_path)),
        packet,
        MemoryOperationInput {
            operation_type: REMOVE_OR_SUPERSEDE.to_string(),
            layer: None,
            body: None,
            source_refs: vec!["model:1".to_string()],
            target_memory_id: Some(original_id.to_string()),
            producer: Some("command-test".to_string()),
        },
    )
    .unwrap();

    assert!(result.memory.is_none());
    let verify_db = open_test_db_at(&db_path);
    let verify_store = AgentMemoryStore::new(&verify_db);
    let original = verify_store.get(original_id).unwrap().unwrap();
    assert_eq!(original.lifecycle, "rejected");
    let feedback = verify_store
        .recent_experience_sources(10)
        .unwrap()
        .into_iter()
        .find(|source| source.event_kind == "memory_rejected")
        .expect("expected command path memory_rejected source");
    assert_eq!(
        feedback.raw_ref.as_deref(),
        Some(format!("agent_memory:{original_id}").as_str())
    );
    assert!(feedback
        .factual_text
        .contains("remove_or_supersede operation rejected"));
    assert!(feedback
        .factual_text
        .contains(&format!("memory_id={original_id}")));
}
#[test]
fn apply_remove_or_supersede_records_feedback_and_creates_successor() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let original_id = store
        .remember_memory(MemoryWrite {
            body: "Original memory text.".to_string(),
            layer: "episode".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    let packet = packet();
    let input = MemoryOperationInput {
        operation_type: REMOVE_OR_SUPERSEDE.to_string(),
        layer: Some("episode".to_string()),
        body: Some("Corrected memory text.".to_string()),
        source_refs: vec!["model:1".to_string(), "executor:1".to_string()],
        target_memory_id: Some(original_id.to_string()),
        producer: Some("test-consolidator".to_string()),
    };

    let result = apply_memory_operation_impl(&db, &packet, input).unwrap();
    let successor = result.memory.unwrap();
    assert_eq!(successor.body, "Corrected memory text.");
    assert_eq!(successor.layer, "episode");
    assert_eq!(successor.supersedes, Some(original_id.to_string()));
    assert_eq!(
        successor.source_refs,
        vec!["executor:1".to_string(), "model:1".to_string()]
    );
    assert_eq!(
        store.get(original_id).unwrap().unwrap().lifecycle,
        "superseded"
    );

    let recent = store.recent_experience_sources(10).unwrap();
    let feedback = recent
        .iter()
        .find(|source| source.event_kind == "memory_superseded")
        .expect("expected memory_superseded experience source");
    assert_eq!(
        feedback.raw_ref.as_deref(),
        Some(format!("agent_memory:{original_id}").as_str())
    );
    assert!(feedback
        .factual_text
        .contains("remove_or_supersede operation superseded"));
    assert!(feedback
        .factual_text
        .contains(&format!("memory_id={original_id}")));
    assert!(feedback.artifact_refs_json.contains("model:1"));
    assert!(feedback.artifact_refs_json.contains("executor:1"));
}

#[test]
fn apply_remove_or_supersede_without_body_records_rejection_feedback() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let original_id = store
        .remember_memory(MemoryWrite {
            body: "Memory to reject.".to_string(),
            layer: "episode".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    let packet = packet();
    let input = MemoryOperationInput {
        operation_type: REMOVE_OR_SUPERSEDE.to_string(),
        layer: None,
        body: None,
        source_refs: vec!["model:1".to_string()],
        target_memory_id: Some(original_id.to_string()),
        producer: Some("test-consolidator".to_string()),
    };

    let result = apply_memory_operation_impl(&db, &packet, input).unwrap();
    assert!(result.memory.is_none());
    let original = store.get(original_id).unwrap().unwrap();
    assert_eq!(original.lifecycle, "rejected");
    assert_eq!(
        original.rejected_reason.as_deref(),
        Some("remove_or_supersede operation without successor body")
    );

    let recent = store.recent_experience_sources(10).unwrap();
    let feedback = recent
        .iter()
        .find(|source| source.event_kind == "memory_rejected")
        .expect("expected memory_rejected experience source");
    assert_eq!(
        feedback.raw_ref.as_deref(),
        Some(format!("agent_memory:{original_id}").as_str())
    );
    assert!(feedback
        .factual_text
        .contains("remove_or_supersede operation rejected"));
    assert!(feedback
        .factual_text
        .contains(&format!("memory_id={original_id}")));
}

#[test]
fn packet_builder_includes_recent_sources_related_memories_and_hot_context() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&ExperienceSource {
            source_ref: "experience:trace-1:popup_confirmed:abc".to_string(),
            timestamp: Some("2026-05-07T00:00:00Z".to_string()),
            trace_id: Some("trace-1".to_string()),
            session_id: None,
            event_kind: "popup_confirmed".to_string(),
            window_title: Some("Cozmio memory".to_string()),
            process_name: Some("Code.exe".to_string()),
            factual_text: "Popup was confirmed for Cozmio memory task.".to_string(),
            raw_ref: None,
            artifact_refs_json: "[]".to_string(),
        })
        .unwrap();
    store
        .remember_memory(MemoryWrite {
            body: "Cozmio memory task used targeted tests.".to_string(),
            layer: "episode".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["experience:trace-1:popup_confirmed:abc".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();

    let packet =
        build_consolidation_packet_from_store(&store, 10, "stable hot context".to_string())
            .unwrap();
    assert_eq!(packet.sources.len(), 1);
    assert_eq!(
        packet.sources[0].source_ref,
        "experience:trace-1:popup_confirmed:abc"
    );
    assert!(packet.sources[0]
        .source_text
        .contains("factual_text=Popup was confirmed"));
    assert_eq!(packet.current_hot_context, "stable hot context");
    assert_eq!(packet.related_memories.len(), 1);
    assert_eq!(packet.related_memories[0].layer, "episode");
}

#[test]
fn consolidation_prompt_contains_required_boundaries_and_tool_contract() {
    let prompt = build_consolidation_prompt(&packet()).unwrap().prompt;
    assert!(prompt.contains("Do not invent motives"));
    assert!(prompt.contains("Preserve uncertainty"));
    assert!(prompt.contains("Write only if future Cozmio behavior should change"));
    assert!(prompt.contains("Cite source_refs"));
    assert!(prompt.contains("Prefer feedback-bearing experience"));
    assert!(prompt.contains("Avoid stable conclusions from screenshot-only evidence"));
    assert!(prompt.contains("update_hot_context"));
    assert!(prompt.contains("hot_context_proposal only"));
    assert!(prompt.contains("FACTUAL_PACKET"));
}

#[test]
fn manual_consolidation_run_applies_multiple_operations_and_records_run() {
    let db = test_db();
    let packet = packet();
    let run = run_manual_consolidation_with_packet(
        &db,
        "manual_dev",
        packet,
        vec![
            MemoryOperationInput {
                operation_type: REMEMBER_EPISODE.to_string(),
                layer: Some("episode".to_string()),
                body: Some("Model suggested existing command style.".to_string()),
                source_refs: vec!["model:1".to_string()],
                target_memory_id: None,
                producer: Some("test-consolidator".to_string()),
            },
            MemoryOperationInput {
                operation_type: REMEMBER_SKILL.to_string(),
                layer: None,
                body: Some(
                    "When command style matters, inspect existing command-facing tests first."
                        .to_string(),
                ),
                source_refs: vec!["model:1".to_string(), "executor:1".to_string()],
                target_memory_id: None,
                producer: Some("test-consolidator".to_string()),
            },
        ],
    )
    .unwrap();

    assert_eq!(run.status, "completed");
    assert_eq!(run.operations.len(), 2);
    let memories = list_all_agent_memories_impl(&db, 10).unwrap();
    assert_eq!(memories.len(), 2);
    assert!(memories.iter().any(|memory| memory.layer == "episode"));
    assert!(memories.iter().any(|memory| memory.layer == "procedure"));
}

#[test]
fn manual_consolidation_run_records_abstain_without_memory() {
    let db = test_db();
    let run = run_manual_consolidation_with_packet(
        &db,
        "manual_dev",
        packet(),
        vec![MemoryOperationInput {
            operation_type: ABSTAIN.to_string(),
            layer: None,
            body: Some("No durable behavior change should be written.".to_string()),
            source_refs: vec![],
            target_memory_id: None,
            producer: Some("test-consolidator".to_string()),
        }],
    )
    .unwrap();

    assert_eq!(run.status, "completed");
    assert_eq!(run.operations[0].operation.operation_type, ABSTAIN);
    assert!(run.operations[0].memory.is_none());
    assert!(list_agent_memories_impl(&db, 10).unwrap().is_empty());
}

#[test]
fn apply_hot_context_proposal_command_archives_memory_and_records_feedback() {
    let db_path = test_db_path("cozmio_apply_hot_context_proposal");
    let hot_context_path = db_path.with_extension("md");
    let db = open_test_db_at(&db_path);
    let store = AgentMemoryStore::new(&db);
    let proposal_id = store
        .remember_memory(MemoryWrite {
            body: "Applied draft hot guide.".to_string(),
            layer: crate::memory_layers::HOT_CONTEXT_PROPOSAL_LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string(), "executor:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    drop(store);
    drop(db);

    let open_path = db_path.clone();
    let write_path = hot_context_path.clone();
    apply_hot_context_proposal_command_path(
        || Ok(open_test_db_at(&open_path)),
        || Ok(write_path),
        &proposal_id.to_string(),
    )
    .unwrap();

    assert_eq!(
        std::fs::read_to_string(&hot_context_path).unwrap(),
        "Applied draft hot guide."
    );

    let verify_db = open_test_db_at(&db_path);
    let verify_store = AgentMemoryStore::new(&verify_db);
    let proposal = verify_store.get(proposal_id).unwrap().unwrap();
    assert_eq!(proposal.lifecycle, "archived");
    let feedback = verify_store
        .recent_experience_sources(10)
        .unwrap()
        .into_iter()
        .find(|source| source.event_kind == "hot_context_proposal_applied")
        .expect("expected proposal applied experience source");
    assert_eq!(
        feedback.raw_ref.as_deref(),
        Some(format!("agent_memory:{proposal_id}").as_str())
    );
    assert!(feedback
        .factual_text
        .contains("hot context proposal applied to human_context.md and archived"));
    assert!(feedback.artifact_refs_json.contains("model:1"));
    assert!(feedback.artifact_refs_json.contains("executor:1"));
    assert!(feedback.artifact_refs_json.contains("human_context.md"));

    let _ = std::fs::remove_file(&hot_context_path);
    let _ = std::fs::remove_file(&db_path);
}

#[test]
fn apply_hot_context_proposal_command_rejects_non_proposal_memory() {
    let db_path = test_db_path("cozmio_apply_hot_context_reject_nonproposal");
    let hot_context_path = db_path.with_extension("md");
    let db = open_test_db_at(&db_path);
    let store = AgentMemoryStore::new(&db);
    let memory_id = store
        .remember_memory(MemoryWrite {
            body: "Stable memory should not apply as proposal.".to_string(),
            layer: crate::memory_layers::EPISODE_LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    drop(store);
    drop(db);

    let open_path = db_path.clone();
    let write_path = hot_context_path.clone();
    let error = apply_hot_context_proposal_command_path(
        || Ok(open_test_db_at(&open_path)),
        || Ok(write_path),
        &memory_id.to_string(),
    )
    .unwrap_err();

    assert!(error.contains("is not a hot context proposal"));
    assert!(!hot_context_path.exists());

    let verify_db = open_test_db_at(&db_path);
    let verify_store = AgentMemoryStore::new(&verify_db);
    assert_eq!(
        verify_store.get(memory_id).unwrap().unwrap().lifecycle,
        "active"
    );
    assert!(verify_store
        .recent_experience_sources(10)
        .unwrap()
        .into_iter()
        .all(|source| source.event_kind != "hot_context_proposal_applied"));

    let _ = std::fs::remove_file(&db_path);
}

#[test]
fn related_memories_for_packet_excludes_hot_context_proposals() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    let packet = packet();

    let episode_id = store
        .remember_memory(MemoryWrite {
            body: "Model said: use the existing command style.".to_string(),
            layer: crate::memory_layers::EPISODE_LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    store
        .set_memory_embedding(episode_id, &[1.0, 0.0, 0.0], "test-model")
        .unwrap();

    let proposal_id = store
        .remember_memory(MemoryWrite {
            body: "Draft hot guide proposal based on the same evidence.".to_string(),
            layer: crate::memory_layers::HOT_CONTEXT_PROPOSAL_LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    store
        .set_memory_embedding(proposal_id, &[1.0, 0.0, 0.0], "test-model")
        .unwrap();

    let related = related_memories_for_packet(&store, &packet, 10).unwrap();

    assert!(related
        .iter()
        .any(|memory| memory.memory_id == episode_id.to_string()));
    assert!(related
        .iter()
        .all(|memory| memory.layer != crate::memory_layers::HOT_CONTEXT_PROPOSAL_LAYER));
    assert!(related
        .iter()
        .all(|memory| memory.memory_id != proposal_id.to_string()));
}

#[test]
fn inspector_snapshot_splits_hot_context_proposals() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);

    store
        .remember_memory(MemoryWrite {
            body: "Stable memory.".to_string(),
            layer: crate::memory_layers::EPISODE_LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();
    let proposal_id = store
        .remember_memory(MemoryWrite {
            body: "Draft hot guide proposal.".to_string(),
            layer: crate::memory_layers::HOT_CONTEXT_PROPOSAL_LAYER.to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec!["model:1".to_string()],
            supersedes_id: None,
            producer: DEFAULT_PRODUCER.to_string(),
            expires_at: None,
        })
        .unwrap();

    let snapshot = get_memory_inspector_snapshot_impl(&db, 20).unwrap();

    assert_eq!(snapshot.memories.len(), 1);
    assert_eq!(snapshot.hot_context_proposals.len(), 1);
    assert_eq!(
        snapshot.hot_context_proposals[0].memory_id,
        proposal_id.to_string()
    );
    assert!(snapshot
        .memories
        .iter()
        .all(|memory| !crate::memory_layers::is_hot_context_proposal_layer(&memory.layer)));
}

#[test]
fn inspector_snapshot_exposes_sources_runs_operations_and_memory_rows() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);
    store
        .insert_experience_source(&ExperienceSource {
            source_ref: "experience:test:popup_confirmed".to_string(),
            timestamp: Some("2026-05-07 00:00:00".to_string()),
            trace_id: Some("trace-inspector".to_string()),
            session_id: None,
            event_kind: "popup_confirmed".to_string(),
            window_title: Some("Cozmio".to_string()),
            process_name: Some("Code.exe".to_string()),
            factual_text: "popup_confirmed trace_id=trace-inspector".to_string(),
            raw_ref: None,
            artifact_refs_json: "[]".to_string(),
        })
        .unwrap();

    let run = run_manual_consolidation_with_packet(
        &db,
        "manual_dev",
        packet(),
        vec![MemoryOperationInput {
            operation_type: REMEMBER_REFLECTION.to_string(),
            layer: None,
            body: Some("Agent-written memory body with cited facts.".to_string()),
            source_refs: vec!["model:1".to_string()],
            target_memory_id: None,
            producer: Some("test-consolidator".to_string()),
        }],
    )
    .unwrap();

    let memory_id = run.operations[0].memory.as_ref().unwrap().memory_id.clone();
    reject_agent_memory_impl(&db, &memory_id, Some("test rejection")).unwrap();

    let snapshot = get_memory_inspector_snapshot_impl(&db, 20).unwrap();

    assert!(snapshot
        .recent_experience_sources
        .iter()
        .any(|source| source.source_ref == "experience:test:popup_confirmed"));
    assert!(snapshot
        .recent_consolidation_runs
        .iter()
        .any(|candidate| candidate.run_id == run.run_id && candidate.packet_source_count == 2));
    assert!(snapshot
        .recent_operations
        .iter()
        .any(|operation| operation.operation_type == "rejected"));
    assert!(snapshot.hot_context_proposals.is_empty());
    assert!(snapshot
        .memories
        .iter()
        .any(|memory| memory.memory_id == memory_id && memory.lifecycle == "rejected"));
}

#[test]
fn duplicate_exact_active_memory_is_not_appended_repeatedly() {
    let db = test_db();
    let packet = packet();
    let input = MemoryOperationInput {
        operation_type: REMEMBER_REFLECTION.to_string(),
        layer: Some("reflection".to_string()),
        body: Some("Use the same command-facing test path next time.".to_string()),
        source_refs: vec!["model:1".to_string(), "executor:1".to_string()],
        target_memory_id: None,
        producer: Some("test-consolidator".to_string()),
    };

    let first = apply_memory_operation_impl(&db, &packet, input.clone()).unwrap();
    let second = apply_memory_operation_impl(&db, &packet, input).unwrap();
    assert_eq!(
        first.memory.unwrap().memory_id,
        second.memory.unwrap().memory_id
    );
    assert_eq!(list_all_agent_memories_impl(&db, 10).unwrap().len(), 1);
}

#[test]
fn hot_context_update_creates_draft_proposal_memory() {
    let db = test_db();
    let result = apply_memory_operation_impl(
        &db,
        &packet(),
        MemoryOperationInput {
            operation_type: UPDATE_HOT_CONTEXT.to_string(),
            layer: None,
            body: Some("Potential stable context update; requires acceptance.".to_string()),
            source_refs: vec!["executor:1".to_string()],
            target_memory_id: None,
            producer: Some("test-consolidator".to_string()),
        },
    )
    .unwrap();

    let memory = result.memory.unwrap();
    assert_eq!(memory.layer, "hot_context_proposal");
    assert_eq!(memory.lifecycle, "draft");
    assert!(memory.body.contains("requires acceptance"));
}

#[test]
fn automatic_flywheel_gate_disables_experience_and_model_memory_writes() {
    let db = test_db();
    let store = AgentMemoryStore::new(&db);

    let source = crate::experience_recorder::record_experience_with_store_if_enabled(
        &store,
        crate::experience_recorder::ExperienceEventInput::new(
            "popup_model_output",
            "Popup model output captured for gate test.",
        ),
        false,
    )
    .unwrap();
    assert_eq!(source, None);

    let memory_id = auto_remember_model_output_with_db_if_enabled(
        &db,
        false,
        "Cozmio - Claude Code",
        "Code.exe",
        Some("trace-disabled"),
        "This model output should not be persisted automatically.",
        1002,
    )
    .unwrap();
    assert_eq!(memory_id, None);

    assert!(store.recent_experience_sources(10).unwrap().is_empty());
    assert!(list_agent_memories_impl(&db, 10).unwrap().is_empty());
}

#[test]
fn auto_remember_model_output_no_longer_writes_direct_episode_memory() {
    let db = test_db();
    let empty = auto_remember_model_output_with_db(
        &db,
        "Cozmio - Claude Code",
        "Code.exe",
        Some("trace-empty"),
        "   ",
        1000,
    )
    .unwrap();
    assert_eq!(empty, None);

    let non_empty = auto_remember_model_output_with_db(
        &db,
        "Cozmio - Claude Code",
        "Code.exe",
        Some("trace-1"),
        "继续推进自动记忆飞轮。",
        1001,
    )
    .unwrap();
    assert_eq!(non_empty, None);
    assert!(list_agent_memories_impl(&db, 10).unwrap().is_empty());
}
