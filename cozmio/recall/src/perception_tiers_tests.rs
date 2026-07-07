//! Tests for perception_tiers (RP-3-2).
//!
//! Contains the 5 acceptance tests plus supporting unit tests.

use super::*;

#[path = "perception_tiers_test_support.rs"]
mod test_support;

use test_support::{
    insert_activity, insert_daily_summary, insert_window_event, make_screen_db, recent_time_range,
};

// ---- Test 1: hot_perception_always_injected ----

#[test]
fn hot_perception_always_injected() {
    let screen_db = make_screen_db();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "VS Code",
        Some("code"),
        &start,
        &end,
        180,
        Some("editing main.rs"),
    );

    let result = build_tiered_perception(tmp.path(), &screen_db, None, false);

    assert!(
        result.hot.is_some(),
        "hot tier should always be injected when data exists"
    );
    let hot = result.hot.unwrap();
    assert!(!hot.content.is_empty());
    assert!(hot.content.contains("VS Code"));
    assert!(result.warm.is_none(), "warm should be None without trigger");
    assert!(result.cold.is_none(), "cold should be None by default");
    assert!(result.total_token_count > 0);
}

// ---- Test 2: warm_perception_injected_on_task_switch ----

#[test]
fn warm_perception_injected_on_task_switch() {
    let screen_db = make_screen_db();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "Browser",
        Some("chrome"),
        &start,
        &end,
        60,
        None,
    );
    insert_window_event(
        &screen_db,
        "evt1",
        chrono::Utc::now().timestamp_millis(),
        "WindowChange",
    );
    insert_daily_summary(&screen_db, "sum1", "Working on tiered perception");

    let result = build_tiered_perception(tmp.path(), &screen_db, None, false);

    assert!(result.hot.is_some(), "hot should be injected");
    assert!(
        result.warm.is_some(),
        "warm should be injected on task switch"
    );
}

// ---- Test 3: warm_perception_injected_on_today_keyword ----

#[test]
fn warm_perception_injected_on_today_keyword() {
    let screen_db = make_screen_db();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "Terminal",
        Some("bash"),
        &start,
        &end,
        30,
        None,
    );
    insert_daily_summary(&screen_db, "sum2", "Reviewed PR feedback");

    let result =
        build_tiered_perception(tmp.path(), &screen_db, Some("what happened today?"), false);

    assert!(result.hot.is_some(), "hot should be injected");
    assert!(
        result.warm.is_some(),
        "warm should be injected on today keyword"
    );
}

// ---- Test 4: downsample_preserves_headers_and_errors ----

#[test]
fn downsample_preserves_headers_and_errors() {
    let content = "\
# Today

## Summary
Worked on perception interface.

## Activities
- coded for 2 hours
- error: database connection failed
- reviewed PR
- panic in test runner
- had lunch
- crash in ocr pipeline
- answered emails";

    let result = downsample(content, 15);

    assert!(
        result.contains("# Today"),
        "should preserve top-level header"
    );
    assert!(result.contains("## Summary"), "should preserve sub-header");
    assert!(
        result.contains("## Activities"),
        "should preserve sub-header"
    );
    assert!(
        result.contains("error: database connection failed"),
        "should preserve error line"
    );
    assert!(
        result.contains("panic in test runner"),
        "should preserve panic line"
    );
    assert!(
        result.contains("crash in ocr pipeline"),
        "should preserve crash line"
    );
    assert!(result.contains("(truncated)"), "should indicate truncation");
}

// ---- Test 5: total_tokens_respects_budget ----

#[test]
fn total_tokens_respects_budget() {
    let screen_db = make_screen_db();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "VS Code",
        Some("code"),
        &start,
        &end,
        180,
        None,
    );

    let result = build_tiered_perception(tmp.path(), &screen_db, None, true);

    assert!(
        result.total_token_count <= LOCAL_MODEL_TOKEN_BUDGET,
        "total tokens ({}) should respect local model budget ({})",
        result.total_token_count,
        LOCAL_MODEL_TOKEN_BUDGET,
    );
}
