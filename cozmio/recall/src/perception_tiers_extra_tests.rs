use super::*;

#[path = "perception_tiers_test_support.rs"]
mod test_support;

use test_support::{
    insert_activity, insert_daily_summary, insert_window_event, make_screen_db, recent_time_range,
};

#[test]
fn is_task_switch_detects_recent_window_change() {
    let screen_db = make_screen_db();
    insert_window_event(
        &screen_db,
        "evt1",
        chrono::Utc::now().timestamp_millis() - 5000,
        "WindowChange",
    );
    assert!(is_task_switch(&screen_db));
}

#[test]
fn is_task_switch_ignores_old_events() {
    let screen_db = make_screen_db();
    insert_window_event(
        &screen_db,
        "evt1",
        chrono::Utc::now().timestamp_millis() - 60_000,
        "WindowChange",
    );
    assert!(!is_task_switch(&screen_db));
}

#[test]
fn is_task_switch_ignores_heartbeat() {
    let screen_db = make_screen_db();
    insert_window_event(
        &screen_db,
        "evt1",
        chrono::Utc::now().timestamp_millis() - 5000,
        "Heartbeat",
    );
    assert!(!is_task_switch(&screen_db));
}

#[test]
fn today_keyword_detection() {
    for text in [
        "what happened today?",
        "recent changes",
        "what's happening now",
        "just now",
        "current status",
    ] {
        assert!(user_message_contains_today_keyword(Some(text)));
    }
    assert!(!user_message_contains_today_keyword(Some("hello world")));
    assert!(!user_message_contains_today_keyword(Some(
        "rust programming"
    )));
    assert!(!user_message_contains_today_keyword(None));
    assert!(!user_message_contains_today_keyword(Some("")));
}

#[test]
fn downsample_noop_when_under_budget() {
    let content = "# Title\n\nSmall content.";
    let result = downsample(content, 100);
    assert_eq!(result, content);
    assert!(!result.contains("truncated"));
}

#[test]
fn no_forbidden_fields_in_tiered_perception() {
    let screen_db = make_screen_db();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "Editor",
        Some("vim"),
        &start,
        &end,
        60,
        Some("writing code"),
    );
    insert_window_event(
        &screen_db,
        "evt1",
        chrono::Utc::now().timestamp_millis(),
        "WindowChange",
    );
    insert_daily_summary(&screen_db, "sum3", "Working on tests");

    let result = build_tiered_perception(tmp.path(), &screen_db, Some("today"), false);

    for field in [
        "importance",
        "urgency",
        "focus",
        "is_focused",
        "user_intent",
        "task_stage",
        "is_oscillating",
        "stuck",
        "auto_remember_model_output",
    ] {
        if let Some(ref hot) = result.hot {
            assert!(
                !hot.content.contains(field),
                "hot: forbidden field '{field}'"
            );
        }
        if let Some(ref warm) = result.warm {
            assert!(
                !warm.content.contains(field),
                "warm: forbidden field '{field}'"
            );
        }
    }
}

#[test]
fn hot_perception_empty_when_no_activities() {
    let screen_db = make_screen_db();
    let tmp = tempfile::tempdir().unwrap();
    let result = build_tiered_perception(tmp.path(), &screen_db, None, false);
    assert!(result.hot.is_none());
    assert_eq!(result.total_token_count, 0);
}
