//! Tests for daily summary generator (RP-2-2).

use super::*;
use crate::perception::activity_aggregator::query_daily_summary;
use rusqlite::Connection;

const SCREEN_SCHEMA: &str = "\
    CREATE TABLE IF NOT EXISTS window_activities (\
        activity_id TEXT PRIMARY KEY, window_title TEXT NOT NULL, \
        process_name TEXT, start_time TEXT NOT NULL, end_time TEXT NOT NULL, \
        duration_seconds INTEGER NOT NULL DEFAULT 0, ocr_summary TEXT, \
        activity_score REAL, created_at TEXT NOT NULL);\
    CREATE TABLE IF NOT EXISTS daily_summaries (\
        summary_id TEXT PRIMARY KEY, date TEXT NOT NULL UNIQUE, \
        summary_text TEXT NOT NULL, key_activities TEXT, \
        created_at TEXT NOT NULL, verified INTEGER NOT NULL DEFAULT 0);";

const MEMORY_SCHEMA: &str = "\
    CREATE TABLE IF NOT EXISTS memory_entries (\
        id TEXT PRIMARY KEY, source TEXT NOT NULL, timestamp INTEGER NOT NULL, \
        content TEXT NOT NULL, tags TEXT NOT NULL, provenance TEXT, \
        content_hash TEXT NOT NULL, valid_from INTEGER, valid_to INTEGER, \
        access_count INTEGER NOT NULL DEFAULT 0, \
        created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL);";

fn setup_screen_db() -> Connection {
    let conn = Connection::open_in_memory().expect("in-memory db");
    conn.execute_batch(SCREEN_SCHEMA).expect("create tables");
    conn
}

fn setup_memory_db() -> Connection {
    let conn = Connection::open_in_memory().expect("in-memory db");
    conn.execute_batch(MEMORY_SCHEMA).expect("create memory_entries table");
    conn
}

fn insert_activity(
    conn: &Connection, id: &str, title: &str, proc: Option<&str>,
    start: &str, end: &str, dur: i64,
) {
    conn.execute(
        "INSERT INTO window_activities \
         (activity_id, window_title, process_name, start_time, end_time, \
          duration_seconds, ocr_summary, activity_score, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 0.0, ?7)",
        rusqlite::params![id, title, proc, start, end, dur, start],
    ).expect("insert activity");
}

fn insert_memory_entry(
    conn: &Connection, id: &str, content: &str,
    source: &str, access_count: i64, created_at: i64,
) {
    conn.execute(
        "INSERT INTO memory_entries \
         (id, source, timestamp, content, tags, provenance, content_hash, \
          valid_from, valid_to, access_count, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, '[]', NULL, ?5, NULL, NULL, ?6, ?7, ?7)",
        rusqlite::params![id, source, created_at, content, id, access_count, created_at],
    ).expect("insert memory entry");
}

#[test]
fn generate_creates_summary_from_activities() {
    let db = setup_screen_db();
    insert_activity(&db, "act1", "VS Code", Some("code"),
        "2026-06-24T09:00:00", "2026-06-24T10:30:00", 5400);
    insert_activity(&db, "act2", "Chrome", Some("chrome"),
        "2026-06-24T11:00:00", "2026-06-24T12:00:00", 3600);

    let gen = generate_daily_summary(&db, None, "2026-06-24").expect("should succeed");
    assert_eq!(gen.activity_count, 2);
    assert_eq!(gen.memory_entry_count, 0);
    assert_eq!(gen.summary.date, "2026-06-24");
    assert!(gen.summary.key_activities.is_some());

    let fetched = query_daily_summary(&db, "2026-06-24").expect("query").unwrap();
    assert!(fetched.summary_text.contains("VS Code"));
    assert!(fetched.summary_text.contains("Chrome"));
}

#[test]
fn generate_handles_empty_activities() {
    let db = setup_screen_db();
    let err = generate_daily_summary(&db, None, "2026-06-24").unwrap_err();
    assert!(err.contains("no activities"));
}

#[test]
fn summary_text_is_structured_markdown() {
    let db = setup_screen_db();
    insert_activity(&db, "act1", "Terminal", Some("bash"),
        "2026-06-24T14:00:00", "2026-06-24T14:30:00", 1800);

    let text = generate_daily_summary(&db, None, "2026-06-24").unwrap().summary.summary_text;
    assert!(text.starts_with("# Daily Summary"));
    assert!(text.contains("## Activity Stats"));
    assert!(text.contains("## Window Activities"));
    assert!(text.contains("| # | Window | Process | Duration | Time Range |"));
    assert!(text.contains("Terminal"));
    assert!(text.contains("30m"));
}

#[test]
fn generate_includes_memory_entries() {
    let sdb = setup_screen_db();
    let mdb = setup_memory_db();
    insert_activity(&sdb, "act1", "Editor", Some("editor"),
        "2026-06-24T09:00:00", "2026-06-24T10:00:00", 3600);
    let ds = date_to_unix_start("2026-06-24");
    insert_memory_entry(&mdb, "m1", "Rust ownership", "learn", 5, ds + 100);
    insert_memory_entry(&mdb, "m2", "Fixed async bug", "fix", 3, ds + 200);

    let gen = generate_daily_summary(&sdb, Some(&mdb), "2026-06-24").unwrap();
    assert_eq!(gen.memory_entry_count, 2);
    assert!(gen.summary.summary_text.contains("## Memory Entries"));
    assert!(gen.summary.summary_text.contains("Rust ownership"));
}

#[test]
fn generate_with_no_memory_db_succeeds() {
    let db = setup_screen_db();
    insert_activity(&db, "act1", "Slack", Some("slack"),
        "2026-06-24T09:00:00", "2026-06-24T09:15:00", 900);
    assert_eq!(generate_daily_summary(&db, None, "2026-06-24").unwrap().memory_entry_count, 0);
}

#[test]
fn daily_summary_exists_returns_false_when_absent() {
    assert!(!daily_summary_exists(&setup_screen_db(), "2026-06-24"));
}

#[test]
fn daily_summary_exists_returns_true_after_generation() {
    let db = setup_screen_db();
    insert_activity(&db, "act1", "Editor", Some("editor"),
        "2026-06-24T09:00:00", "2026-06-24T10:00:00", 3600);
    generate_daily_summary(&db, None, "2026-06-24").unwrap();
    assert!(daily_summary_exists(&db, "2026-06-24"));
}

#[test]
fn key_activities_is_valid_json_array() {
    let db = setup_screen_db();
    insert_activity(&db, "act1", "VS Code", Some("code"),
        "2026-06-24T09:00:00", "2026-06-24T10:00:00", 3600);
    let ka = generate_daily_summary(&db, None, "2026-06-24").unwrap().summary.key_activities.unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&ka).expect("valid JSON");
    assert!(parsed.is_array());
    assert_eq!(parsed.as_array().unwrap().len(), 1);
}

#[test]
fn retry_records_error_on_persistent_failure() {
    let db = setup_screen_db();
    let tmp = tempfile::tempdir().expect("tempdir");
    assert!(generate_daily_summary_with_retry(&db, None, "2026-06-24", tmp.path()).is_err());
    let path = tmp.path().join("errors/daily_summary/generation_failure.jsonl");
    assert!(path.exists());
    assert!(std::fs::read_to_string(path).unwrap().contains("no activities"));
}

#[test]
fn truncate_str_shortens_long_strings() {
    assert_eq!(truncate_str("hello", 10), "hello");
    assert_eq!(truncate_str("hello world!", 8), "hello...");
}
