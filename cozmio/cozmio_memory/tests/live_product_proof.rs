#![cfg(feature = "fastembed")]

use cozmio_memory::{
    create_provider, run_migrations, AgentMemoryStore, Database, ExperienceSource, MemoryWrite,
    ProviderType,
};

#[test]
fn feedback_memory_embeds_and_recalls_by_vector_with_source_refs() {
    let dir = tempfile::tempdir().expect("temp dir");
    let db_path = dir.path().join("live-product-proof.db");
    let db = Database::new(&db_path).expect("database");
    run_migrations(&db).expect("migrations");
    let store = AgentMemoryStore::new(&db);

    let session_id = "live-proof-session-2026-05-12";
    let trace_id = "live-proof-trace-2026-05-12";
    let source_ref = format!("experience:{trace_id}:session_feedback_correction");
    let episode_ref = format!("episode:{session_id}");
    let event_ref = "executor_event:live-proof-event-2026-05-12";

    store
        .insert_experience_source(&ExperienceSource {
            source_ref: source_ref.clone(),
            timestamp: Some("2026-05-12T09:00:00Z".to_string()),
            trace_id: Some(trace_id.to_string()),
            session_id: Some(session_id.to_string()),
            event_kind: "session_feedback_correction".to_string(),
            window_title: Some("Cozmio coding validation".to_string()),
            process_name: Some("codex".to_string()),
            factual_text: "User correction: when Windows linker reports LNK1104 because a test binary is locked, do not suggest cargo clean first; rerun the specific test sequentially after the lock clears and preserve the original model/executor output as evidence.".to_string(),
            raw_ref: Some(event_ref.to_string()),
            artifact_refs_json: "[]".to_string(),
        })
        .expect("experience source");

    let memory_id = store
        .remember_memory(MemoryWrite {
            body: "Correction from user feedback: for Windows LNK1104 locked test binaries, avoid cargo clean as the first suggestion. Prefer a targeted sequential rerun after the process lock clears, and keep raw model/executor output attached as evidence.".to_string(),
            layer: "hot_context_proposal".to_string(),
            lifecycle: "active".to_string(),
            source_refs: vec![source_ref.clone(), episode_ref.clone(), event_ref.to_string()],
            supersedes_id: None,
            producer: "live-product-proof".to_string(),
            expires_at: None,
        })
        .expect("memory write");

    let provider = create_provider(ProviderType::FastEmbed).expect("fastembed provider");
    let embed_result = store
        .embed_pending_active_memories(8, "fastembed", provider.model_name(), provider.as_ref())
        .expect("embed pending memories");
    assert_eq!(embed_result.embedded, 1, "{embed_result:#?}");
    assert_eq!(embed_result.rows[0].memory_id, memory_id);
    assert_eq!(embed_result.rows[0].status, "embedded");

    let recall = store
        .recall_active_hybrid_with_status(
            "Windows LNK1104 test binary locked cargo clean sequential rerun evidence",
            4,
            Some(provider.as_ref()),
        )
        .expect("hybrid recall");

    assert!(recall.vector_available, "{recall:#?}");
    assert_eq!(recall.fallback_reason, None);
    let hit = recall
        .results
        .iter()
        .find(|result| result.memory.id == Some(memory_id))
        .expect("memory recalled");
    assert_eq!(hit.source, "hybrid_vector");
    assert_eq!(hit.memory.source_refs_json, serde_json::json!([
        source_ref,
        episode_ref,
        event_ref
    ]).to_string());
}
