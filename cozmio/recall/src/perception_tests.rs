//! Tests for the perception interface (RP-3-1).

use super::*;

fn make_screen_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS window_activities (\
             activity_id TEXT PRIMARY KEY, window_title TEXT NOT NULL, \
             process_name TEXT, start_time TEXT NOT NULL, end_time TEXT NOT NULL, \
             duration_seconds INTEGER NOT NULL DEFAULT 0, ocr_summary TEXT, \
             activity_score REAL, created_at TEXT NOT NULL);\
         CREATE INDEX IF NOT EXISTS idx_wa_time ON window_activities(start_time, end_time);\
         CREATE INDEX IF NOT EXISTS idx_wa_title ON window_activities(window_title);\
         CREATE TABLE IF NOT EXISTS daily_summaries (\
             summary_id TEXT PRIMARY KEY, date TEXT NOT NULL UNIQUE, \
             summary_text TEXT NOT NULL, key_activities TEXT, \
             created_at TEXT NOT NULL, verified INTEGER NOT NULL DEFAULT 0);\
         CREATE INDEX IF NOT EXISTS idx_ds_date ON daily_summaries(date);",
    )
    .unwrap();
    conn
}

fn no_historical_entries() -> Vec<HistoricalPerceptionEntry> {
    Vec::new()
}

fn insert_activity(
    conn: &Connection,
    id: &str,
    title: &str,
    process: Option<&str>,
    start: &str,
    end: &str,
    duration: i64,
    ocr: Option<&str>,
) {
    conn.execute(
        "INSERT INTO window_activities \
         (activity_id, window_title, process_name, start_time, end_time, \
          duration_seconds, ocr_summary, activity_score, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![
            id,
            title,
            process,
            start,
            end,
            duration,
            ocr,
            duration as f64 / 300.0,
            start
        ],
    )
    .unwrap();
}

fn recent_time_range() -> (String, String) {
    let now = chrono::Utc::now();
    let start = (now - chrono::Duration::minutes(3))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let end = now.format("%Y-%m-%dT%H:%M:%S").to_string();
    (start, end)
}

#[test]
fn perceive_current_screen_returns_activities() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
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
    let result = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::Medium,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(!result.content.is_empty(), "should have content");
    assert!(result.content.contains("VS Code"));
    assert!(result.content.contains("code"));
    assert_eq!(result.source, "window_activities");
    assert!(result.token_count > 0);
}

#[test]
fn perceive_today_returns_daily_summary() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let today = TimeRange::today_date();
    screen_db.execute(
        "INSERT INTO daily_summaries (summary_id, date, summary_text, key_activities, created_at, verified) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params!["sum1", &today, "Worked on perception interface", "- coding\n- testing", "2026-06-25T12:00:00Z", 1i64],
    ).unwrap();
    let result = perceive(
        PerceptionScope::Today,
        TimeRange::unbounded(),
        DetailLevel::Low,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(!result.content.is_empty());
    assert!(result.content.contains("perception interface"));
    assert_eq!(result.source, "daily_summaries");
}

#[test]
fn perceive_today_generates_realtime_if_no_summary() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let today = TimeRange::today_date();
    insert_activity(
        &screen_db,
        "act1",
        "Terminal",
        Some("bash"),
        &format!("{}T10:00:00", today),
        &format!("{}T10:30:00", today),
        1800,
        None,
    );
    let result = perceive(
        PerceptionScope::Today,
        TimeRange::unbounded(),
        DetailLevel::Low,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(!result.content.is_empty());
    assert!(result.content.contains("Terminal"));
    assert!(result.content.contains("real-time aggregate"));
    assert_eq!(result.source, "window_activities");
}

#[test]
fn perceive_historical_formats_supplied_read_only_entries() {
    let screen_db = make_screen_db();
    let historical_entries = vec![HistoricalPerceptionEntry {
        timestamp: chrono::Utc::now().timestamp() - 86400,
        content: "User prefers dark theme in IDE".to_string(),
    }];
    let tmp = tempfile::tempdir().unwrap();
    let result = perceive(
        PerceptionScope::Historical,
        TimeRange::unbounded(),
        DetailLevel::Medium,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(!result.content.is_empty());
    assert!(result.content.contains("dark theme"));
    assert_eq!(result.source, "historical_entries_read_only");
}

#[test]
fn perceive_error_reads_summary_json() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let errors_dir = tmp.path().join("errors");
    std::fs::create_dir_all(&errors_dir).unwrap();
    let mut by_module = std::collections::HashMap::new();
    by_module.insert("ocr".to_string(), 3);
    by_module.insert("curator".to_string(), 1);
    let mut by_severity = std::collections::HashMap::new();
    by_severity.insert("error".to_string(), 2);
    by_severity.insert("warn".to_string(), 2);
    let summary = cozmio_core::errors::recorder::ErrorSummary {
        total_entries: 4,
        by_module,
        by_severity,
    };
    std::fs::write(
        errors_dir.join("summary.json"),
        serde_json::to_string(&summary).unwrap(),
    )
    .unwrap();
    let result = perceive(
        PerceptionScope::Error,
        TimeRange::unbounded(),
        DetailLevel::Low,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(!result.content.is_empty());
    assert!(result.content.contains("4"));
    assert!(result.content.contains("ocr"));
    assert_eq!(result.source, "errors/summary.json");
}

#[test]
fn perceive_result_token_count_matches_estimate() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "Browser",
        Some("chrome"),
        &start,
        &end,
        120,
        Some("reading docs"),
    );
    let result = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::Medium,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert_eq!(result.token_count, estimate_tokens(&result.content));
}

#[test]
fn perceive_current_screen_empty_when_no_activities() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let result = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::Low,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(result.content.is_empty());
    assert_eq!(result.token_count, 0);
}

#[test]
fn perceive_error_empty_when_no_summary_file() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let result = perceive(
        PerceptionScope::Error,
        TimeRange::unbounded(),
        DetailLevel::Low,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert!(result.content.is_empty());
    assert_eq!(result.token_count, 0);
}

#[test]
fn perceive_result_no_forbidden_fields() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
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
    let result = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::High,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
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
        assert!(
            !result.content.contains(field),
            "forbidden field '{}'",
            field
        );
    }
}

#[test]
fn time_range_last_5min() {
    let range = TimeRange::last_5min();
    assert!(range.from.is_some());
    assert!(range.to.is_none());
    let diff = chrono::Utc::now().timestamp_millis() - range.from.unwrap();
    assert!((diff - 5 * 60 * 1000).abs() < 1000);
}

#[test]
fn estimate_tokens_cjk() {
    assert_eq!(estimate_tokens("浣犲ソ涓栫晫"), 4);
}

#[test]
fn estimate_tokens_latin() {
    assert_eq!(estimate_tokens("Hello world"), 2);
}

#[test]
fn detail_level_does_not_affect_source() {
    let screen_db = make_screen_db();
    let historical_entries = no_historical_entries();
    let tmp = tempfile::tempdir().unwrap();
    let (start, end) = recent_time_range();
    insert_activity(
        &screen_db,
        "act1",
        "Test",
        Some("test_proc"),
        &start,
        &end,
        60,
        Some("ocr text"),
    );
    let low = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::Low,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    let high = perceive(
        PerceptionScope::CurrentScreen,
        TimeRange::last_5min(),
        DetailLevel::High,
        &screen_db,
        &historical_entries,
        tmp.path(),
    )
    .unwrap();
    assert_eq!(low.source, high.source);
    assert!(high.content.len() >= low.content.len());
}
