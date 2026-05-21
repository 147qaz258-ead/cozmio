//! Schema creation for the screen memory SQLite database.

use rusqlite::Connection;

/// All CREATE TABLE / INDEX / VIRTUAL TABLE statements for Layer 2.
const SCHEMA_SQL: &str = r#"
-- Video frames (1 fps)
CREATE TABLE IF NOT EXISTS frames (
    frame_id TEXT PRIMARY KEY,
    timestamp_ms INTEGER NOT NULL,
    video_path TEXT NOT NULL,
    offset_ms INTEGER NOT NULL,
    segment_id TEXT NOT NULL,
    window_event_id TEXT,
    ocr_status TEXT NOT NULL DEFAULT 'pending',
    storage_kind TEXT NOT NULL DEFAULT 'mp4'
);
CREATE INDEX IF NOT EXISTS idx_frames_ts ON frames(timestamp_ms);
CREATE INDEX IF NOT EXISTS idx_frames_segment ON frames(segment_id);

-- Segments (minimal fact aggregation from capture layer)
CREATE TABLE IF NOT EXISTS segments (
    segment_id TEXT PRIMARY KEY,
    started_at_ms INTEGER NOT NULL,
    ended_at_ms INTEGER NOT NULL,
    main_process_name TEXT,
    window_titles_json TEXT NOT NULL,
    frame_count INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_segments_ts ON segments(started_at_ms);

-- Window events
CREATE TABLE IF NOT EXISTS window_events (
    event_id TEXT PRIMARY KEY,
    timestamp_ms INTEGER NOT NULL,
    trigger_reason TEXT NOT NULL,
    window_title TEXT,
    process_name TEXT,
    pid INTEGER,
    cwd TEXT,
    nearest_frame_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_window_events_ts ON window_events(timestamp_ms);

-- OCR text (FTS5 virtual table for full-text search)
CREATE VIRTUAL TABLE IF NOT EXISTS ocr_text USING fts5(
    text,
    frame_id UNINDEXED,
    bbox_x1 UNINDEXED, bbox_y1 UNINDEXED,
    bbox_x2 UNINDEXED, bbox_y2 UNINDEXED,
    confidence UNINDEXED,
    tokenize = 'porter unicode61 remove_diacritics 1'
);

-- URL visits
CREATE TABLE IF NOT EXISTS url_visits (
    visit_id TEXT PRIMARY KEY,
    timestamp_ms INTEGER NOT NULL,
    url TEXT NOT NULL,
    nearest_frame_id TEXT
);
CREATE INDEX IF NOT EXISTS idx_url_visits_ts ON url_visits(timestamp_ms);

-- Tool cache (LRU metadata for screenshots, no semantics)
CREATE TABLE IF NOT EXISTS tool_cache (
    cache_key TEXT PRIMARY KEY,
    value TEXT NOT NULL,
    created_at_ms INTEGER NOT NULL
);

-- Layer 1 import bookmark
CREATE TABLE IF NOT EXISTS import_state (
    import_key TEXT PRIMARY KEY,
    last_timestamp_ms INTEGER NOT NULL,
    last_source_id TEXT NOT NULL
);
"#;

/// Open (or create) the database at `db_path` and ensure all Layer 2 tables exist.
pub fn ensure_schema(db_path: &std::path::Path) -> rusqlite::Result<()> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(SCHEMA_SQL)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.into_path().join("test_screen_memory.db")
    }

    #[test]
    fn ensure_schema_creates_all_tables() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).expect("ensure_schema should succeed");

        let conn = Connection::open(&db_path).unwrap();
        let tables: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT name FROM sqlite_master WHERE type='table' ORDER BY name")
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };

        for expected in &[
            "frames",
            "segments",
            "window_events",
            "url_visits",
            "tool_cache",
            "import_state",
        ] {
            assert!(
                tables.contains(&expected.to_string()),
                "missing table: {expected}"
            );
        }
    }

    #[test]
    fn ensure_schema_creates_fts5_table() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).expect("ensure_schema should succeed");

        let conn = Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='ocr_text'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(count, 1, "ocr_text FTS5 table should exist");
    }

    #[test]
    fn ensure_schema_creates_indexes() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).expect("ensure_schema should succeed");

        let conn = Connection::open(&db_path).unwrap();
        let indexes: Vec<String> = {
            let mut stmt = conn
                .prepare("SELECT name FROM sqlite_master WHERE type='index' AND name LIKE 'idx_%' ORDER BY name")
                .unwrap();
            stmt.query_map([], |row| row.get(0))
                .unwrap()
                .filter_map(|r| r.ok())
                .collect()
        };

        for expected in &[
            "idx_frames_ts",
            "idx_frames_segment",
            "idx_segments_ts",
            "idx_window_events_ts",
            "idx_url_visits_ts",
        ] {
            assert!(
                indexes.contains(&expected.to_string()),
                "missing index: {expected}"
            );
        }
    }

    #[test]
    fn ensure_schema_is_idempotent() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).expect("first call");
        ensure_schema(&db_path).expect("second call should also succeed (IF NOT EXISTS)");
    }
}
