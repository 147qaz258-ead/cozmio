//! Tests for session_store — extracted to keep session_store.rs under 300 lines.

use super::*;
use crate::ChatMessage;

fn make_store(tmp: &tempfile::TempDir) -> SessionStore {
    SessionStore::new(tmp.path())
}

#[test]
fn test_session_create_and_load() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    let state = store
        .create_session("test-001", "qwen2.5:0.5b", None)
        .unwrap();
    assert_eq!(state.session_id, "test-001");
    assert_eq!(state.metadata.model, "qwen2.5:0.5b");
    assert_eq!(state.metadata.message_count, 0);

    let loaded = store.load_session("test-001").unwrap();
    assert_eq!(loaded.session_id, "test-001");
    assert_eq!(loaded.metadata.model, "qwen2.5:0.5b");
    assert_eq!(loaded.created_at, state.created_at);
}

#[test]
fn test_session_list() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    store.create_session("list-a", "model-a", None).unwrap();
    store.create_session("list-b", "model-b", None).unwrap();
    store.create_session("list-c", "model-c", None).unwrap();

    let metas = store.list_sessions().unwrap();
    assert_eq!(metas.len(), 3, "should list 3 sessions");

    // Verify all session IDs are present.
    let ids: Vec<&str> = metas.iter().map(|m| m.session_id.as_str()).collect();
    assert!(ids.contains(&"list-a"), "list-a must be present");
    assert!(ids.contains(&"list-b"), "list-b must be present");
    assert!(ids.contains(&"list-c"), "list-c must be present");
}

#[test]
fn test_session_delete() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    store.create_session("del-me", "model-x", None).unwrap();
    let loaded = store.load_session("del-me");
    assert!(loaded.is_ok(), "session should exist before delete");

    store.delete_session("del-me").unwrap();

    let loaded = store.load_session("del-me");
    assert!(loaded.is_err(), "session should not exist after delete");
}

#[test]
fn test_session_persistence() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    let mut state = store.create_session("persist-1", "model-p", None).unwrap();

    // Simulate adding messages and saving.
    let messages: Vec<ChatMessage> = vec![
        ChatMessage::User {
            content: "hello".to_string(),
        },
        ChatMessage::Assistant {
            content: Some("hi there".to_string()),
            tool_calls: None,
        },
    ];
    state.messages_json = serde_json::to_string(&messages).unwrap();
    state.metadata.message_count = messages.len();
    state.updated_at = chrono::Utc::now().timestamp_millis();
    store.save_session(&state).unwrap();

    // Create a fresh SessionStore pointing at the same directory.
    let store2 = SessionStore::new(tmp.path());
    let loaded = store2.load_session("persist-1").unwrap();

    assert_eq!(loaded.session_id, "persist-1");
    assert_eq!(loaded.metadata.message_count, 2);
    assert_eq!(loaded.metadata.model, "model-p");

    // Verify messages round-trip.
    let loaded_messages: Vec<ChatMessage> = serde_json::from_str(&loaded.messages_json).unwrap();
    assert_eq!(loaded_messages.len(), 2);
}

#[test]
fn test_delete_nonexistent_returns_error() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    let result = store.delete_session("ghost");
    assert!(result.is_err(), "deleting nonexistent session should fail");
}

#[test]
fn test_load_nonexistent_returns_error() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    let result = store.load_session("no-such-session");
    assert!(result.is_err(), "loading nonexistent session should fail");
}

#[test]
fn test_save_session_atomic_no_tmp_leftover() {
    let tmp = tempfile::tempdir().unwrap();
    let store = make_store(&tmp);

    let state = store.create_session("atomic-1", "model-a", None).unwrap();
    store.save_session(&state).unwrap();

    // No .tmp file should remain after a successful save.
    let tmp_file = store.sessions_dir.join("atomic-1.tmp");
    assert!(
        !tmp_file.exists(),
        "no .tmp file should remain after atomic save"
    );
}
