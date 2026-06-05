use super::*;
use tempfile::tempdir;

#[test]
fn test_app_state_new() {
    let state = AppState::new();
    assert!(
        state
            .config
            .read()
            .unwrap()
            .ollama_url
            .starts_with("http://"),
        "ollama_url should be a valid HTTP URL"
    );
    assert_eq!(*state.tray_state.read().unwrap(), TrayState::Idle);
}

#[test]
fn test_app_state_with_rwlock() {
    let state = AppState::new();
    *state.tray_state.write().unwrap() = TrayState::Processing;
    assert_eq!(*state.tray_state.read().unwrap(), TrayState::Processing);
}

#[test]
fn test_tray_state_serialize() {
    use serde_json;
    let state = TrayState::Idle;
    let json = serde_json::to_string(&state).unwrap();
    let parsed: TrayState = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, TrayState::Idle);
}

fn test_memory_db() -> cozmio_memory::Database {
    let dir = tempdir().unwrap();
    let path = dir.path().join("executor_suggestions.db");
    let db = cozmio_memory::Database::new(&path).unwrap();
    cozmio_memory::schema::run_migrations(&db).unwrap();
    db
}

#[cfg(feature = "legacy_popup_loop")]
fn executor_event(event_id: &str, body: &str) -> crate::archive::legacy_executor_layer::executor_adapter::ExecutorEvent {
    crate::archive::legacy_executor_layer::executor_adapter::ExecutorEvent {
        event_id: event_id.to_string(),
        cozmio_session_id: "session-1".to_string(),
        executor_id: "relay".to_string(),
        provider_session_id: "provider-1".to_string(),
        trace_id: "trace-1".to_string(),
        timestamp: 42,
        kind: "stdout".to_string(),
        title: "Executor output".to_string(),
        body: body.to_string(),
        severity: "info".to_string(),
        raw_ref: Some(crate::archive::legacy_executor_layer::executor_adapter::SourceRef {
            source_type: "executor_event".to_string(),
            locator: event_id.to_string(),
            timestamp: Some(42),
        }),
    }
}

#[cfg(feature = "legacy_popup_loop")]
#[test]
fn executor_event_with_marker_creates_pending_suggestion_row() {
    let db = test_memory_db();
    let body = "Done.\nCozmio 记忆建议：\n- Preserve this exact text.\n";
    let event = executor_event("event-1", body);

    let ids =
        session_commands::capture_executor_memory_suggestions_from_events_with_db(&[event], &db)
            .unwrap();

    assert_eq!(ids.len(), 1);
    let store = cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(&db);
    let suggestion = store.get(ids[0]).unwrap().unwrap();
    assert_eq!(
        suggestion.raw_text,
        "Cozmio 记忆建议：\n- Preserve this exact text.\n"
    );
    assert_eq!(suggestion.lifecycle, "pending");
    assert_eq!(suggestion.session_id, Some("session-1".to_string()));
    assert_eq!(suggestion.executor_id, Some("relay".to_string()));
    assert_eq!(suggestion.provider, Some("provider-1".to_string()));
    assert_eq!(suggestion.trace_id, Some("trace-1".to_string()));
    assert_eq!(suggestion.event_id, Some("event-1".to_string()));
    assert_eq!(suggestion.accepted_memory_id, None);
}

#[cfg(feature = "legacy_popup_loop")]
#[test]
fn executor_event_without_marker_creates_no_suggestion_row() {
    let db = test_memory_db();
    let event = executor_event("event-2", "Done without a memory suggestion.");

    let ids =
        session_commands::capture_executor_memory_suggestions_from_events_with_db(&[event], &db)
            .unwrap();

    assert!(ids.is_empty());
    let store = cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(&db);
    assert!(store.list_all().unwrap().is_empty());
}

#[cfg(feature = "legacy_popup_loop")]
#[test]
fn executor_event_capture_is_idempotent_and_accept_writes_agent_memory() {
    let db = test_memory_db();
    let event = executor_event(
        "event-3",
        "Done.\nCozmio Memory Suggestion: keep cargo test evidence",
    );

    let first = session_commands::capture_executor_memory_suggestions_from_events_with_db(
        &[event.clone()],
        &db,
    )
    .unwrap();
    let second =
        session_commands::capture_executor_memory_suggestions_from_events_with_db(&[event], &db)
            .unwrap();
    assert_eq!(first, second);

    let store = cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(&db);
    assert_eq!(store.list_all().unwrap().len(), 1);

    let memory_id = store.accept(first[0], None).unwrap();
    let memory_store = cozmio_memory::agent_memory::AgentMemoryStore::new(&db);
    let memory = memory_store.get(memory_id).unwrap().unwrap();
    assert_eq!(
        memory.body,
        "Cozmio Memory Suggestion: keep cargo test evidence"
    );
    assert_eq!(memory.lifecycle, "active");
    assert_eq!(memory.producer, "executor-memory-suggestion-channel");
    let source_refs: Vec<String> = serde_json::from_str(&memory.source_refs_json).unwrap();
    assert!(source_refs.contains(&"session:session-1".to_string()));
    assert!(source_refs.contains(&"executor:relay".to_string()));
    assert!(source_refs.contains(&"provider:provider-1".to_string()));
    assert!(source_refs.contains(&"trace:trace-1".to_string()));
    assert!(source_refs.contains(&"event:event-3".to_string()));
}
