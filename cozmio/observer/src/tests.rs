use super::*;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

// Mutex to serialize tests that touch the env var / disk state
static DISK_TEST_LOCK: Mutex<()> = Mutex::new(());

fn absolute_test_exe_path() -> String {
    std::env::current_dir()
        .expect("current dir")
        .join("cozmio-hook-test.exe")
        .to_string_lossy()
        .to_string()
}

#[test]
fn hook_event_accepts_required_fields() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _tmp = tempfile::tempdir().expect("failed to create temp dir");
    // Use a unique env var value per test by using the temp dir path.
    // Since OnceLock is process-global, we can only test disk helpers directly.
    // This test validates parsing logic.
    let event = parse_hook_event(serde_json::json!({
        "session_id": "s-1",
        "hook_event_name": "Stop",
        "cwd": "D:/C_Projects/Agent/cozmio",
        "transcript_path": "D:/C_Projects/Agent/cozmio/.claude/transcript.jsonl",
        "permission_mode": "default",
        "last_assistant_message": "done"
    }))
    .unwrap();

    assert_eq!(event.session_id, "s-1");
    assert_eq!(event.hook_event_name, "Stop");
    assert_eq!(event.permission_mode.as_deref(), Some("default"));
    assert_eq!(event.last_assistant_message.as_deref(), Some("done"));
}

#[test]
fn hook_event_rejects_path_traversal() {
    let error = parse_hook_event(serde_json::json!({
        "session_id": "s-1",
        "hook_event_name": "Stop",
        "cwd": "D:/C_Projects/Agent/cozmio/../other",
        "transcript_path": "D:/C_Projects/Agent/cozmio/.claude/transcript.jsonl"
    }))
    .unwrap_err();
    assert!(error.contains("path traversal"));
}

#[test]
fn persistence_roundtrip_write_and_reload() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let dir_path = tmp.path().to_path_buf();

    std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

    let event1 = ClaudeCodeHookEvent {
        session_id: "s-1".to_string(),
        hook_event_name: "Stop".to_string(),
        cwd: "/home/user/project".to_string(),
        transcript_path: "/home/user/transcript.jsonl".to_string(),
        permission_mode: Some("default".to_string()),
        last_assistant_message: Some("done".to_string()),
        received_at: 1000,
    };
    let event2 = ClaudeCodeHookEvent {
        session_id: "s-1".to_string(),
        hook_event_name: "Notification".to_string(),
        cwd: "/home/user/project".to_string(),
        transcript_path: "/home/user/transcript.jsonl".to_string(),
        permission_mode: None,
        last_assistant_message: None,
        received_at: 1001,
    };

    append_event_to_disk(&event1).expect("append event1 failed");
    append_event_to_disk(&event2).expect("append event2 failed");

    let loaded = load_events_from_disk();
    assert_eq!(
        loaded.len(),
        2,
        "expected 2 events on disk, got {}",
        loaded.len()
    );
    assert_eq!(loaded[0], event1);
    assert_eq!(loaded[1], event2);

    std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
}

#[test]
fn persistence_max_events_truncation_on_disk() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let dir_path = tmp.path().to_path_buf();

    std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

    for i in 0..(MAX_CLAUDE_EVENTS + 10) {
        let event = ClaudeCodeHookEvent {
            session_id: format!("s-{}", i),
            hook_event_name: "Stop".to_string(),
            cwd: "/tmp".to_string(),
            transcript_path: "/tmp/t.jsonl".to_string(),
            permission_mode: None,
            last_assistant_message: None,
            received_at: i as i64,
        };
        append_event_to_disk(&event).expect("append failed");
    }

    let loaded = load_events_from_disk();
    assert_eq!(
        loaded.len(),
        MAX_CLAUDE_EVENTS,
        "expected {} events after truncation, got {}",
        MAX_CLAUDE_EVENTS,
        loaded.len()
    );
    // The first 10 events should have been dropped
    assert_eq!(loaded[0].received_at, 10);

    std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
}

#[test]
fn persistence_empty_file_returns_empty_vec() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let dir_path = tmp.path().to_path_buf();

    std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

    let loaded = load_events_from_disk();
    assert!(loaded.is_empty());

    std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
}

#[test]
fn list_hook_events_filters_by_session() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let dir_path = tmp.path().to_path_buf();

    std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", &dir_path);

    let event_a = ClaudeCodeHookEvent {
        session_id: "s-alpha".to_string(),
        hook_event_name: "Stop".to_string(),
        cwd: "/tmp".to_string(),
        transcript_path: "/tmp/t.jsonl".to_string(),
        permission_mode: None,
        last_assistant_message: None,
        received_at: 100,
    };
    let event_b = ClaudeCodeHookEvent {
        session_id: "s-beta".to_string(),
        hook_event_name: "Notification".to_string(),
        cwd: "/tmp".to_string(),
        transcript_path: "/tmp/t.jsonl".to_string(),
        permission_mode: None,
        last_assistant_message: None,
        received_at: 200,
    };
    let event_a2 = ClaudeCodeHookEvent {
        session_id: "s-alpha".to_string(),
        hook_event_name: "Notification".to_string(),
        cwd: "/tmp".to_string(),
        transcript_path: "/tmp/t.jsonl".to_string(),
        permission_mode: None,
        last_assistant_message: None,
        received_at: 300,
    };

    append_event_to_disk(&event_a).unwrap();
    append_event_to_disk(&event_b).unwrap();
    append_event_to_disk(&event_a2).unwrap();

    let loaded = load_events_from_disk();
    let alpha_events: Vec<_> = loaded
        .iter()
        .filter(|e| e.session_id == "s-alpha")
        .collect();
    assert_eq!(alpha_events.len(), 2);
    assert_eq!(alpha_events[0].received_at, 100);
    assert_eq!(alpha_events[1].received_at, 300);

    let beta_events: Vec<_> = loaded.iter().filter(|e| e.session_id == "s-beta").collect();
    assert_eq!(beta_events.len(), 1);
    assert_eq!(beta_events[0].received_at, 200);

    std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
}

#[test]
fn read_from_reader_accepts_valid_json() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _lock2 = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_CLAUDE_EVENTS_DIR", tmp.path());

    let json = r#"{
        "session_id": "stdin-s1",
        "hook_event_name": "Stop",
        "cwd": "/home/user/project",
        "transcript_path": "/home/user/transcript.jsonl",
        "permission_mode": "default",
        "last_assistant_message": "completed"
    }"#;
    let mut cursor = std::io::Cursor::new(json.as_bytes());
    let status = read_and_ingest_hook_from_reader(&mut cursor).expect("ingest failed");

    assert!(status.connected);
    let last = status.last_event.expect("expected a last event");
    assert_eq!(last.session_id, "stdin-s1");
    assert_eq!(last.hook_event_name, "Stop");

    std::env::remove_var("COZMIO_CLAUDE_EVENTS_DIR");
}

#[test]
fn read_from_reader_rejects_empty_input() {
    let mut cursor = std::io::Cursor::new(b"");
    let err = read_and_ingest_hook_from_reader(&mut cursor).unwrap_err();
    assert!(
        err.contains("empty"),
        "expected 'empty' in error, got: {err}"
    );
}

#[test]
fn read_from_reader_rejects_invalid_json() {
    let mut cursor = std::io::Cursor::new(b"not json at all");
    let err = read_and_ingest_hook_from_reader(&mut cursor).unwrap_err();
    assert!(
        err.contains("invalid JSON"),
        "expected 'invalid JSON' in error, got: {err}"
    );
}

#[test]
fn read_from_reader_rejects_missing_fields() {
    let json = r#"{"session_id": "s-1"}"#;
    let mut cursor = std::io::Cursor::new(json.as_bytes());
    let err = read_and_ingest_hook_from_reader(&mut cursor).unwrap_err();
    assert!(
        err.contains("missing required hook field"),
        "expected 'missing required hook field' in error, got: {err}"
    );
}

// ── Hook Installer Tests ─────────────────────────────────────────────────

#[test]
fn build_hook_config_contains_all_events() {
    let config = build_hook_config("/usr/bin/cozmio");
    let hooks = config.as_object().expect("expected object");
    for event in &[
        "SessionStart",
        "UserPromptSubmit",
        "PreToolUse",
        "PostToolUse",
        "Stop",
        "SessionEnd",
    ] {
        assert!(hooks.contains_key(*event), "missing hook event: {event}");
    }
}

#[test]
fn build_hook_config_uses_exe_path() {
    let config = build_hook_config("/usr/bin/cozmio");
    let session_start = config
        .get("SessionStart")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .and_then(|entry| entry.get("hooks"))
        .and_then(|h| h.as_array())
        .and_then(|arr| arr.first())
        .and_then(|h| h.get("command"))
        .and_then(|c| c.as_str())
        .expect("could not extract command");
    assert!(session_start.starts_with("/usr/bin/cozmio"));
    assert!(session_start.contains(COZMIO_HOOK_MARKER));
}

#[test]
fn build_hook_config_pre_tool_use_has_matcher() {
    let config = build_hook_config("/usr/bin/cozmio");
    let pre_tool = config
        .get("PreToolUse")
        .and_then(|v| v.as_array())
        .and_then(|arr| arr.first())
        .expect("missing PreToolUse entry");
    assert_eq!(pre_tool.get("matcher").and_then(|m| m.as_str()), Some("*"));
}

#[test]
fn install_and_remove_hooks_roundtrip() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let project_root = tmp.path();
    let exe_path = absolute_test_exe_path();

    // Install
    let install_result = install_hooks(&exe_path, Some(project_root)).unwrap();
    assert!(install_result
        .get("installed")
        .and_then(|v| v.as_bool())
        .unwrap());

    // Verify file exists and contains hooks
    let path = settings_local_path(Some(project_root));
    assert!(path.exists());
    let content = fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
    let hooks = settings.get("hooks").expect("missing hooks");
    assert!(hooks.get("SessionStart").is_some());
    assert!(hooks.get("Stop").is_some());

    // No backup on first install (no existing file to back up)
    let bak = path.with_extension("json.bak");
    assert!(!bak.exists(), "no backup on first install");

    // Reinstall: backup should be created from the existing file
    install_hooks(&exe_path, Some(project_root)).unwrap();
    assert!(bak.exists(), "backup file should exist after reinstall");

    // Remove
    let remove_result = remove_hooks(Some(project_root)).unwrap();
    assert!(remove_result
        .get("removed")
        .and_then(|v| v.as_bool())
        .unwrap());

    // Verify hooks are gone
    let content = fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(
        settings.get("hooks").is_none(),
        "hooks should be removed after remove_hooks"
    );
}

#[test]
fn install_preserves_other_fields() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let project_root = tmp.path();
    let path = settings_local_path(Some(project_root));
    let exe_path = absolute_test_exe_path();

    // Write initial settings with other fields
    let initial = serde_json::json!({
        "permissions": {"allow": ["Read"], "deny": []},
        "env": {"MY_VAR": "hello"}
    });
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

    // Install
    install_hooks(&exe_path, Some(project_root)).unwrap();

    // Verify other fields preserved
    let content = fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(settings.get("permissions").is_some());
    assert!(settings.get("env").is_some());
    assert!(settings.get("hooks").is_some());
}

#[test]
fn install_merges_with_existing_hooks() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let project_root = tmp.path();
    let path = settings_local_path(Some(project_root));
    let exe_path = absolute_test_exe_path();

    // Write initial settings with existing (non-Cozmio) hooks
    let initial = serde_json::json!({
        "hooks": {
            "SessionStart": [{"hooks": [{"type": "command", "command": "other-tool setup"}]}],
            "Stop": [{"hooks": [{"type": "command", "command": "other-tool cleanup"}]}]
        }
    });
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

    // Install
    install_hooks(&exe_path, Some(project_root)).unwrap();

    // Verify both hooks present
    let content = fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
    let hooks = settings.get("hooks").unwrap();

    let session_hooks = hooks
        .get("SessionStart")
        .and_then(|v| v.as_array())
        .unwrap();
    assert_eq!(session_hooks.len(), 2, "should have 2 SessionStart hooks");

    // First should be the other tool, second should be Cozmio
    let first_cmd = session_hooks[0]
        .get("hooks")
        .and_then(|h| h.as_array())
        .and_then(|a| a.first())
        .and_then(|h| h.get("command"))
        .and_then(|c| c.as_str())
        .unwrap();
    assert!(first_cmd.contains("other-tool"));

    let second_cmd = session_hooks[1]
        .get("hooks")
        .and_then(|h| h.as_array())
        .and_then(|a| a.first())
        .and_then(|h| h.get("command"))
        .and_then(|c| c.as_str())
        .unwrap();
    assert!(second_cmd.contains(COZMIO_HOOK_MARKER));
}

#[test]
fn install_replaces_old_cozmio_hooks() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let project_root = tmp.path();
    let path = settings_local_path(Some(project_root));
    let exe_path = absolute_test_exe_path();

    // Write initial settings with old Cozmio hooks
    let initial = serde_json::json!({
        "hooks": {
            "SessionStart": [
                {"hooks": [{"type": "command", "command": "/old/path cozmio-hook"}]},
                {"hooks": [{"type": "command", "command": "other-tool"}]}
            ]
        }
    });
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

    // Install with new path
    install_hooks(&exe_path, Some(project_root)).unwrap();

    let content = fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
    let session_hooks = settings
        .get("hooks")
        .and_then(|h| h.get("SessionStart"))
        .and_then(|v| v.as_array())
        .unwrap();

    // Should have: other-tool + new cozmio (old cozmio replaced)
    assert_eq!(session_hooks.len(), 2);
    let commands: Vec<&str> = session_hooks
        .iter()
        .filter_map(|entry| {
            entry
                .get("hooks")
                .and_then(|h| h.as_array())
                .and_then(|a| a.first())
                .and_then(|h| h.get("command"))
                .and_then(|c| c.as_str())
        })
        .collect();
    assert!(commands.iter().any(|c| c.contains("other-tool")));
    assert!(commands.iter().any(|c| c.starts_with(&exe_path)));
    assert!(!commands.iter().any(|c| c.starts_with("/old/path")));
}

#[test]
fn remove_hooks_no_file_returns_noop() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let result = remove_hooks(Some(tmp.path())).unwrap();
    assert!(!result.get("removed").and_then(|v| v.as_bool()).unwrap());
}

#[test]
fn remove_hooks_no_cozmio_hooks_returns_noop() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let project_root = tmp.path();
    let path = settings_local_path(Some(project_root));

    let initial = serde_json::json!({
        "hooks": {
            "SessionStart": [{"hooks": [{"type": "command", "command": "other-tool"}]}]
        }
    });
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, serde_json::to_string_pretty(&initial).unwrap()).unwrap();

    let result = remove_hooks(Some(project_root)).unwrap();
    assert!(!result.get("removed").and_then(|v| v.as_bool()).unwrap());

    // Other hooks should still be there
    let content = fs::read_to_string(&path).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&content).unwrap();
    assert!(settings.get("hooks").is_some());
}

#[test]
fn preview_hooks_shows_diff() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let exe_path = absolute_test_exe_path();
    let result = preview_hooks(&exe_path, Some(tmp.path())).unwrap();

    assert!(result.get("before").is_some());
    assert!(result.get("after").is_some());
    assert!(result.get("hooks_to_install").is_some());
}

#[test]
fn preview_hooks_rejects_invalid_exe_path() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");

    let empty = preview_hooks("  ", Some(tmp.path())).unwrap_err();
    assert!(empty.contains("exe_path is required"));

    let relative = preview_hooks("bin/cozmio-hook.exe", Some(tmp.path())).unwrap_err();
    assert!(relative.contains("absolute path"));

    let traversal_path = std::env::current_dir()
        .expect("current dir")
        .join("..")
        .join("cozmio-hook.exe");
    let traversal = preview_hooks(&traversal_path.to_string_lossy(), Some(tmp.path())).unwrap_err();
    assert!(traversal.contains("path traversal"));
}

#[test]
fn install_hooks_rejects_invalid_exe_path_without_writing_settings() {
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    let result = install_hooks("relative/cozmio-hook.exe", Some(tmp.path()));
    assert!(result.is_err());
    assert!(!settings_local_path(Some(tmp.path())).exists());
}

#[test]
fn hook_array_has_cozmio_detects_marker() {
    let with_cozmio = vec![serde_json::json!({
        "hooks": [{"type": "command", "command": "/usr/bin/cozmio cozmio-hook"}]
    })];
    assert!(hook_array_has_cozmio(&with_cozmio));

    let without_cozmio = vec![serde_json::json!({
        "hooks": [{"type": "command", "command": "other-tool"}]
    })];
    assert!(!hook_array_has_cozmio(&without_cozmio));
}

// ── Transcript Import Tests ──────────────────────────────────────────────

#[test]
fn classify_event_type_maps_user() {
    assert_eq!(classify_event_type("user"), "user_message");
    assert_eq!(classify_event_type("human"), "user_message");
}

#[test]
fn classify_event_type_maps_assistant() {
    assert_eq!(classify_event_type("assistant"), "assistant_message");
}

#[test]
fn classify_event_type_maps_tool_use() {
    assert_eq!(classify_event_type("tool_use"), "tool_use");
}

#[test]
fn classify_event_type_maps_tool_result() {
    assert_eq!(classify_event_type("tool_result"), "tool_result");
    assert_eq!(classify_event_type("toolresult"), "tool_result");
}

#[test]
fn classify_event_type_maps_system() {
    assert_eq!(classify_event_type("system"), "system_event");
    assert_eq!(classify_event_type("meta"), "system_event");
}

#[test]
fn classify_event_type_unknown_for_unrecognized() {
    assert_eq!(classify_event_type("something_else"), "unknown");
    assert_eq!(classify_event_type(""), "unknown");
}

#[test]
fn classify_event_type_rejects_semantic_terms() {
    assert_eq!(classify_event_type("stuck"), "unknown");
    assert_eq!(classify_event_type("wrong_direction"), "unknown");
    assert_eq!(classify_event_type("user_confused"), "unknown");
    assert_eq!(classify_event_type("high_value_task"), "unknown");
    assert_eq!(classify_event_type("task_stage"), "unknown");
}

#[test]
fn classify_event_type_is_case_insensitive() {
    assert_eq!(classify_event_type("User"), "user_message");
    assert_eq!(classify_event_type("ASSISTANT"), "assistant_message");
    assert_eq!(classify_event_type("Tool_Use"), "tool_use");
}

#[test]
fn parse_transcript_line_extracts_basic_fields() {
    let value = serde_json::json!({
        "type": "assistant",
        "message": {"role": "assistant", "content": "Hello world"},
        "timestamp": 1700000000
    });
    let line = parse_transcript_line(&value, 5).unwrap();
    assert_eq!(line.line_number, 5);
    assert_eq!(line.event_type, "assistant_message");
    assert_eq!(line.role.as_deref(), Some("assistant"));
    assert_eq!(line.content, "Hello world");
    assert_eq!(line.timestamp, Some(1700000000));
    assert_eq!(line.raw_type.as_deref(), Some("assistant"));
}

#[test]
fn parse_transcript_line_handles_content_array() {
    let value = serde_json::json!({
        "type": "assistant",
        "message": {
            "role": "assistant",
            "content": [
                {"type": "text", "text": "First block"},
                {"type": "text", "text": "Second block"}
            ]
        }
    });
    let line = parse_transcript_line(&value, 0).unwrap();
    assert_eq!(line.content, "First block\nSecond block");
}

#[test]
fn parse_transcript_line_handles_tool_use_result() {
    let value = serde_json::json!({
        "type": "tool_result",
        "toolUseResult": {"stdout": "command output here"}
    });
    let line = parse_transcript_line(&value, 0).unwrap();
    assert_eq!(line.event_type, "tool_result");
    assert_eq!(line.content, "command output here");
}

#[test]
fn parse_transcript_line_handles_missing_type() {
    let value = serde_json::json!({"message": {"content": "hi"}});
    let line = parse_transcript_line(&value, 0).unwrap();
    assert_eq!(line.event_type, "unknown");
    assert_eq!(line.content, "hi");
}

#[test]
fn parse_transcript_line_truncates_long_content() {
    let long_text = "x".repeat(3000);
    let value = serde_json::json!({
        "type": "user",
        "message": {"role": "user", "content": long_text}
    });
    let line = parse_transcript_line(&value, 0).unwrap();
    assert!(line.content.len() <= MAX_MESSAGE_CHARS + 20); // +20 for "...[truncated]"
    assert!(line.content.ends_with("...[truncated]"));
}

#[test]
fn redact_sensitive_redacts_api_keys() {
    let text = "Use key sk-abcdefgh1234567890 for the API";
    let redacted = redact_sensitive(text);
    assert!(redacted.contains("[REDACTED]"));
    assert!(!redacted.contains("sk-abcdefgh"));
}

#[test]
fn redact_sensitive_redacts_bearer_tokens() {
    let text = "Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9";
    let redacted = redact_sensitive(text);
    assert!(redacted.contains("[REDACTED]"));
    assert!(!redacted.contains("eyJhbGci"));
}

#[test]
fn redact_sensitive_redacts_env_assignments() {
    let text = "MY_SECRET_KEY=supersecretvalue123";
    let redacted = redact_sensitive(text);
    assert!(redacted.contains("[REDACTED]"));
    assert!(!redacted.contains("supersecretvalue"));
}

#[test]
fn redact_sensitive_redacts_password_field() {
    let text = "password=mysecretpw123";
    let redacted = redact_sensitive(text);
    assert!(redacted.contains("[REDACTED]"));
    assert!(!redacted.contains("mysecretpw"));
}

#[test]
fn redact_sensitive_leaves_normal_text_unchanged() {
    let text = "The user asked about Rust lifetimes.";
    let redacted = redact_sensitive(text);
    assert_eq!(redacted, text);
}

#[test]
fn truncate_content_no_truncation_when_under_limit() {
    let text = "short text";
    assert_eq!(truncate_content(text, 100), text);
}

#[test]
fn truncate_content_truncates_and_appends_indicator() {
    let text = "a".repeat(100);
    let result = truncate_content(&text, 50);
    assert!(result.starts_with(&"a".repeat(50)));
    assert!(result.ends_with("...[truncated]"));
}

#[test]
fn import_transcript_reads_jsonl_file() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("temp dir");
    std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
    let path = tmp.path().join("transcript.jsonl");
    let line1 = serde_json::json!({
        "type": "user",
        "message": {"role": "user", "content": "Hello"}
    });
    let line2 = serde_json::json!({
        "type": "assistant",
        "message": {"role": "assistant", "content": "Hi there"}
    });
    let content = format!("{}\n{}\n", line1, line2);
    fs::write(&path, content).unwrap();

    let state = import_transcript("test-session-1", path.to_str().unwrap()).unwrap();
    assert_eq!(state.import_status, "imported");
    assert_eq!(state.last_imported_offset, 2);
    assert!(state.error_text.is_none());
    std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
}

#[test]
fn import_transcript_skips_invalid_json_lines() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("temp dir");
    std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
    let path = tmp.path().join("transcript.jsonl");
    let line1 = r#"{"type":"user","message":{"role":"user","content":"ok"}}"#;
    let content = format!("{line1}\nnot valid json\n{line1}\n");
    fs::write(&path, content).unwrap();

    let state = import_transcript("test-session-2", path.to_str().unwrap()).unwrap();
    assert_eq!(state.import_status, "imported");
    // 3 lines total, 1 invalid, so offset = 3 but only 2 imported
    assert_eq!(state.last_imported_offset, 3);
    std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
}

#[test]
fn import_transcript_handles_missing_file() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let state = import_transcript("test-session-3", "/nonexistent/path.jsonl").unwrap();
    assert_eq!(state.import_status, "failed");
    assert!(state.error_text.as_ref().unwrap().contains("not found"));
}

#[test]
fn import_transcript_rejects_path_traversal() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let result = import_transcript("test-session-4", "/tmp/../etc/passwd");
    assert!(result.is_err());
    assert!(result.unwrap_err().contains("path traversal"));
}

#[test]
fn import_transcript_resumes_from_offset() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("temp dir");
    std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
    let path = tmp.path().join("transcript.jsonl");
    let line = r#"{"type":"user","message":{"role":"user","content":"msg"}}"#;
    let content = format!("{line}\n{line}\n{line}\n{line}\n{line}\n");
    fs::write(&path, content).unwrap();

    // First import: reads all 5 lines
    let state1 = import_transcript("test-session-5", path.to_str().unwrap()).unwrap();
    assert_eq!(state1.last_imported_offset, 5);
    assert_eq!(state1.import_status, "imported");

    // Append more lines
    let mut f = OpenOptions::new().append(true).open(&path).unwrap();
    writeln!(f, "{line}").unwrap();
    writeln!(f, "{line}").unwrap();

    // Second import: should resume from offset 5
    let state2 = import_transcript("test-session-5", path.to_str().unwrap()).unwrap();
    assert_eq!(state2.last_imported_offset, 7);
    assert_eq!(state2.import_status, "imported");
    std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
}

#[test]
fn import_transcript_respects_max_import_lines() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("temp dir");
    std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
    let path = tmp.path().join("transcript.jsonl");
    let line = r#"{"type":"user","message":{"role":"user","content":"msg"}}"#;
    // Write more lines than MAX_IMPORT_LINES
    let mut content = String::new();
    for _ in 0..(MAX_IMPORT_LINES + 50) {
        content.push_str(line);
        content.push('\n');
    }
    fs::write(&path, &content).unwrap();

    let state = import_transcript("test-session-6", path.to_str().unwrap()).unwrap();
    // Should have imported exactly MAX_IMPORT_LINES and marked as partial
    assert_eq!(state.last_imported_offset, MAX_IMPORT_LINES);
    assert_eq!(state.import_status, "partial");
    std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
}

#[test]
fn get_import_state_returns_none_for_unknown_session() {
    assert!(get_import_state("nonexistent-session").is_none());
}

#[test]
fn get_import_state_returns_state_after_import() {
    let _lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("temp dir");
    std::env::set_var("COZMIO_IMPORT_STATES_DIR", tmp.path());
    let path = tmp.path().join("transcript.jsonl");
    fs::write(&path, r#"{"type":"user","message":{"content":"hi"}}"#).unwrap();

    // Use a unique session id to avoid collisions with disk state from previous runs
    let session_id = format!(
        "test-session-get-state-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    assert!(get_import_state(&session_id).is_none());

    import_transcript(&session_id, path.to_str().unwrap()).unwrap();

    let state = get_import_state(&session_id).unwrap();
    assert_eq!(state.claude_session_id, session_id);
    assert_eq!(state.import_status, "imported");
    std::env::remove_var("COZMIO_IMPORT_STATES_DIR");
}

#[test]
fn transcript_line_to_executor_parts_maps_user_message() {
    let line = TranscriptLine {
        line_number: 0,
        event_type: String::from("user_message"),
        role: Some(String::from("user")),
        content: String::from("Hello"),
        timestamp: None,
        raw_type: Some(String::from("user")),
    };
    let (kind, title, body) = transcript_line_to_executor_parts(&line, "s1");
    assert_eq!(kind, "assistant_message");
    assert!(title.contains("user message"));
    assert_eq!(body, "Hello");
}

#[test]
fn transcript_line_to_executor_parts_maps_assistant() {
    let line = TranscriptLine {
        line_number: 0,
        event_type: String::from("assistant_message"),
        role: None,
        content: String::from("Response"),
        timestamp: None,
        raw_type: None,
    };
    let (kind, _, _) = transcript_line_to_executor_parts(&line, "s1");
    assert_eq!(kind, "assistant_message");
}

#[test]
fn transcript_line_to_executor_parts_maps_tool_use() {
    let line = TranscriptLine {
        line_number: 0,
        event_type: String::from("tool_use"),
        role: None,
        content: String::from("Bash: ls"),
        timestamp: None,
        raw_type: None,
    };
    let (kind, _, _) = transcript_line_to_executor_parts(&line, "s1");
    assert_eq!(kind, "tool_call");
}

#[test]
fn transcript_line_to_executor_parts_maps_tool_result() {
    let line = TranscriptLine {
        line_number: 0,
        event_type: String::from("tool_result"),
        role: None,
        content: String::new(),
        timestamp: None,
        raw_type: None,
    };
    let (kind, _, body) = transcript_line_to_executor_parts(&line, "s1");
    assert_eq!(kind, "tool_result");
    assert!(body.contains("tool_result"));
}

#[test]
fn transcript_line_to_executor_parts_maps_system_event() {
    let line = TranscriptLine {
        line_number: 0,
        event_type: String::from("system_event"),
        role: None,
        content: String::from("system notice"),
        timestamp: None,
        raw_type: None,
    };
    let (kind, _, _) = transcript_line_to_executor_parts(&line, "s1");
    assert_eq!(kind, "stdout");
}

#[test]
fn extract_transcript_timestamp_handles_rfc3339() {
    let value = serde_json::json!({
        "timestamp": "2026-05-01T12:00:00Z"
    });
    let ts = extract_transcript_timestamp(&value).unwrap();
    assert!(ts > 0);
}

#[test]
fn extract_transcript_timestamp_handles_milliseconds() {
    let value = serde_json::json!({
        "timestamp": 1700000000000_i64
    });
    let ts = extract_transcript_timestamp(&value).unwrap();
    assert_eq!(ts, 1700000000);
}

#[test]
fn extract_transcript_timestamp_handles_seconds() {
    let value = serde_json::json!({
        "timestamp": 1700000000
    });
    let ts = extract_transcript_timestamp(&value).unwrap();
    assert_eq!(ts, 1700000000);
}

#[test]
fn extract_message_content_from_string_content() {
    let value = serde_json::json!({
        "message": {"content": "simple text"}
    });
    assert_eq!(extract_message_content(&value), "simple text");
}

#[test]
fn extract_message_content_from_array_content() {
    let value = serde_json::json!({
        "message": {
            "content": [
                {"type": "text", "text": "block one"},
                {"type": "text", "text": "block two"}
            ]
        }
    });
    assert_eq!(extract_message_content(&value), "block one\nblock two");
}

#[test]
fn extract_message_content_from_tool_use_result() {
    let value = serde_json::json!({
        "toolUseResult": {"stdout": "output text"}
    });
    assert_eq!(extract_message_content(&value), "output text");
}

#[test]
fn extract_message_content_returns_empty_for_no_content() {
    let value = serde_json::json!({"type": "user"});
    assert_eq!(extract_message_content(&value), "");
}

// ── Session Linkage Tests ────────────────────────────────────────────────────

#[test]
fn link_and_find_trace_roundtrip() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

    // Fresh store: link should not exist yet
    // Note: OnceLock means we can't reset the in-memory store between tests,
    // so we test the disk helpers directly and the function contract.

    let link = SessionLink {
        claude_session_id: "claude-s-1".to_string(),
        cozmio_trace_id: "trace-abc".to_string(),
        link_method: "manual".to_string(),
        linked_at: 1000,
    };
    append_link_to_disk(&link).expect("append failed");

    let loaded = load_links_from_disk();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].claude_session_id, "claude-s-1");
    assert_eq!(loaded[0].cozmio_trace_id, "trace-abc");
    assert_eq!(loaded[0].link_method, "manual");

    std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
}

#[test]
fn link_rejects_empty_ids() {
    assert!(link_claude_session_to_cozmio_trace("", "trace-1").is_err());
    assert!(link_claude_session_to_cozmio_trace("  ", "trace-1").is_err());
    assert!(link_claude_session_to_cozmio_trace("s-1", "").is_err());
    assert!(link_claude_session_to_cozmio_trace("s-1", "  ").is_err());
}

#[test]
fn load_links_from_disk_returns_empty_when_no_file() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

    let loaded = load_links_from_disk();
    assert!(loaded.is_empty());

    std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
}

#[test]
fn load_links_from_disk_ignores_malformed_lines() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

    let path = session_links_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "not json\n{\"claude_session_id\":\"s1\",\"cozmio_trace_id\":\"t1\",\"link_method\":\"manual\",\"linked_at\":1}\n\nalso bad\n").unwrap();

    let loaded = load_links_from_disk();
    assert_eq!(loaded.len(), 1);
    assert_eq!(loaded[0].claude_session_id, "s1");

    std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
}

#[test]
fn session_links_keep_latest_entries_after_load_and_append() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

    let path = session_links_path();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut content = String::new();
    for i in 0..(MAX_SESSION_LINKS + 5) {
        let link = SessionLink {
            claude_session_id: format!("s-{i}"),
            cozmio_trace_id: format!("t-{i}"),
            link_method: "manual".to_string(),
            linked_at: i as i64,
        };
        content.push_str(&serde_json::to_string(&link).unwrap());
        content.push('\n');
    }
    fs::write(&path, content).unwrap();

    let loaded = load_links_from_disk();
    assert_eq!(loaded.len(), MAX_SESSION_LINKS);
    assert_eq!(loaded[0].claude_session_id, "s-5");

    let appended = SessionLink {
        claude_session_id: "s-new".to_string(),
        cozmio_trace_id: "t-new".to_string(),
        link_method: "manual".to_string(),
        linked_at: 10_000,
    };
    append_link_to_disk(&appended).unwrap();

    let loaded_after_append = load_links_from_disk();
    assert_eq!(loaded_after_append.len(), MAX_SESSION_LINKS);
    assert_eq!(
        loaded_after_append.last().unwrap().claude_session_id,
        "s-new"
    );

    let line_count = fs::read_to_string(&path).unwrap().lines().count();
    assert_eq!(line_count, MAX_SESSION_LINKS);

    std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
}

#[test]
fn multiple_links_persist_independently() {
    let _lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

    let link1 = SessionLink {
        claude_session_id: "s-1".to_string(),
        cozmio_trace_id: "t-1".to_string(),
        link_method: "manual".to_string(),
        linked_at: 100,
    };
    let link2 = SessionLink {
        claude_session_id: "s-2".to_string(),
        cozmio_trace_id: "t-2".to_string(),
        link_method: "auto".to_string(),
        linked_at: 200,
    };
    append_link_to_disk(&link1).unwrap();
    append_link_to_disk(&link2).unwrap();

    let loaded = load_links_from_disk();
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].claude_session_id, "s-1");
    assert_eq!(loaded[1].claude_session_id, "s-2");
    assert_eq!(loaded[1].link_method, "auto");

    std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
}

#[test]
fn auto_link_by_cwd_returns_none_for_empty_cwd() {
    assert!(auto_link_by_cwd("").is_none());
    assert!(auto_link_by_cwd("/").is_none());
}

#[test]
fn ingest_hook_json_auto_links_by_cwd_when_dispatch_trace_matches() {
    let _trace_lock = cozmio_core::traces::ledger::DISK_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let _link_lock = DISK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let tmp = tempfile::tempdir().expect("failed to create temp dir");
    std::env::set_var("COZMIO_SESSION_LINKS_DIR", tmp.path());

    let unique = format!(
        "cozmio-auto-link-{}",
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
    );
    let cwd = tmp.path().join(&unique);
    fs::create_dir_all(&cwd).unwrap();
    let trace_id = format!("trace-{unique}");
    let session_id = format!("claude-{unique}");

    cozmio_core::traces::ledger::append_trace_event(cozmio_core::traces::ledger::TraceEventInput {
        trace_id: Some(trace_id.clone()),
        session_id: Some("relay-session".to_string()),
        event_kind: "relay_dispatch".to_string(),
        source: "test".to_string(),
        window_title: Some(format!("Working in {unique}")),
        process_name: Some("claude-code".to_string()),
        detail: Some("dispatch fact".to_string()),
    })
    .unwrap();

    ingest_hook_json(serde_json::json!({
        "session_id": session_id,
        "hook_event_name": "Stop",
        "cwd": cwd.to_string_lossy(),
        "transcript_path": cwd.join("transcript.jsonl").to_string_lossy()
    }))
    .unwrap();

    assert_eq!(
        find_linked_trace(&format!("claude-{unique}")),
        Some(trace_id.clone())
    );
    let events = cozmio_core::traces::ledger::list_events(Some(&trace_id)).unwrap();
    assert!(events.iter().any(|event| {
        event.event_kind == "claude_code_hook"
            && event.session_id.as_deref() == Some(&format!("claude-{unique}"))
    }));

    std::env::remove_var("COZMIO_SESSION_LINKS_DIR");
}

#[test]
fn session_link_struct_serializes_and_deserializes() {
    let link = SessionLink {
        claude_session_id: "s-1".to_string(),
        cozmio_trace_id: "t-1".to_string(),
        link_method: "manual".to_string(),
        linked_at: 12345,
    };
    let json = serde_json::to_string(&link).unwrap();
    let deserialized: SessionLink = serde_json::from_str(&json).unwrap();
    assert_eq!(link, deserialized);
}
