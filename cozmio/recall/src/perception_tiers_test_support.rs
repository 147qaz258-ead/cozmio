//! Test support for tiered perception.
//!
//! These helpers build only an in-memory `screen_memory.db` shape. They do not
//! create, query, or write memory-owned stores.

use rusqlite::Connection;

use super::TimeRange;

pub fn make_screen_db() -> Connection {
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS window_activities (
             activity_id TEXT PRIMARY KEY, window_title TEXT NOT NULL,
             process_name TEXT, start_time TEXT NOT NULL, end_time TEXT NOT NULL,
             duration_seconds INTEGER NOT NULL DEFAULT 0, ocr_summary TEXT,
             activity_score REAL, created_at TEXT NOT NULL);
         CREATE INDEX IF NOT EXISTS idx_wa_time ON window_activities(start_time, end_time);
         CREATE INDEX IF NOT EXISTS idx_wa_title ON window_activities(window_title);
         CREATE TABLE IF NOT EXISTS daily_summaries (
             summary_id TEXT PRIMARY KEY, date TEXT NOT NULL UNIQUE,
             summary_text TEXT NOT NULL, key_activities TEXT,
             created_at TEXT NOT NULL, verified INTEGER NOT NULL DEFAULT 0);
         CREATE INDEX IF NOT EXISTS idx_ds_date ON daily_summaries(date);
         CREATE TABLE IF NOT EXISTS window_events (
             event_id TEXT PRIMARY KEY, timestamp_ms INTEGER NOT NULL,
             trigger_reason TEXT NOT NULL, window_title TEXT,
             process_name TEXT, pid INTEGER, cwd TEXT,
             nearest_frame_id TEXT, screen_rect_x INTEGER,
             screen_rect_y INTEGER, screen_rect_w INTEGER,
             screen_rect_h INTEGER);
         CREATE INDEX IF NOT EXISTS idx_window_events_ts ON window_events(timestamp_ms);",
    )
    .unwrap();
    conn
}

pub fn insert_activity(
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
        "INSERT INTO window_activities
         (activity_id, window_title, process_name, start_time, end_time,
          duration_seconds, ocr_summary, activity_score, created_at)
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

pub fn insert_window_event(conn: &Connection, id: &str, timestamp_ms: i64, reason: &str) {
    conn.execute(
        "INSERT INTO window_events
         (event_id, timestamp_ms, trigger_reason, window_title, process_name, pid, cwd)
         VALUES (?1, ?2, ?3, 'Test Window', 'test.exe', 1234, '/tmp')",
        rusqlite::params![id, timestamp_ms, reason],
    )
    .unwrap();
}

pub fn recent_time_range() -> (String, String) {
    let now = chrono::Utc::now();
    let start = (now - chrono::Duration::minutes(3))
        .format("%Y-%m-%dT%H:%M:%S")
        .to_string();
    let end = now.format("%Y-%m-%dT%H:%M:%S").to_string();
    (start, end)
}

pub fn insert_daily_summary(conn: &Connection, id: &str, text: &str) {
    let today = TimeRange::today_date();
    conn.execute(
        "INSERT INTO daily_summaries
         (summary_id, date, summary_text, key_activities, created_at, verified)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![id, &today, text, "- coding", "2026-06-25T12:00:00Z", 1i64],
    )
    .unwrap();
}
