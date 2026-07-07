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
    ocr_status TEXT NOT NULL DEFAULT 'pending' CHECK(ocr_status IN ('pending','processing','done','done_no_text','failed','skipped_duplicate','inherited','skipped_queue_full','skipped_no_engine')),
    storage_kind TEXT NOT NULL DEFAULT 'mp4',
    ocr_inherited_from_frame_id TEXT,
    ocr_rect_x INTEGER,
    ocr_rect_y INTEGER,
    ocr_rect_w INTEGER,
    ocr_rect_h INTEGER,
    ocr_rect_reason TEXT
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
    nearest_frame_id TEXT,
    screen_rect_x INTEGER,
    screen_rect_y INTEGER,
    screen_rect_w INTEGER,
    screen_rect_h INTEGER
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

-- OCR rows as a normal table for frame-addressed reads.
-- This mirrors ocr_text without adding semantics: FTS remains the search
-- surface, ocr_lines is the cheap Bronze transport for projection/read_frame.
CREATE TABLE IF NOT EXISTS ocr_lines (
    source_rowid INTEGER PRIMARY KEY,
    frame_id TEXT NOT NULL,
    text TEXT NOT NULL,
    bbox_x1 INTEGER,
    bbox_y1 INTEGER,
    bbox_x2 INTEGER,
    bbox_y2 INTEGER,
    confidence REAL
);
CREATE INDEX IF NOT EXISTS idx_ocr_lines_frame_order
    ON ocr_lines(frame_id, bbox_y1, bbox_x1);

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

-- Window activity aggregation (RP-1-1)
-- Aggregated window focus periods: same window within 5 min → update, new window → insert.
CREATE TABLE IF NOT EXISTS window_activities (
    activity_id TEXT PRIMARY KEY,
    window_title TEXT NOT NULL,
    process_name TEXT,
    start_time TEXT NOT NULL,
    end_time TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL DEFAULT 0,
    ocr_summary TEXT,
    activity_score REAL,
    created_at TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_window_activities_time ON window_activities(start_time, end_time);
CREATE INDEX IF NOT EXISTS idx_window_activities_title ON window_activities(window_title);

-- Daily summaries (RP-1-1)
-- Model-produced daily summary of key activities.
CREATE TABLE IF NOT EXISTS daily_summaries (
    summary_id TEXT PRIMARY KEY,
    date TEXT NOT NULL UNIQUE,
    summary_text TEXT NOT NULL,
    key_activities TEXT,
    created_at TEXT NOT NULL,
    verified INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS idx_ds_date ON daily_summaries(date);
"#;

/// Open (or create) the database at `db_path` and ensure all Layer 2 tables exist.
pub fn ensure_schema(db_path: &std::path::Path) -> rusqlite::Result<()> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(SCHEMA_SQL)?;
    backfill_ocr_lines_if_empty(&conn)?;
    migrate_frames_add_ocr_inherited(&conn)?;
    migrate_frames_add_ocr_rect(&conn)?;
    migrate_window_events_add_screen_rect(&conn)?;
    migrate_ocr_lines_add_source(&conn)?;
    migrate_frames_add_ocr_status_check(&conn)?;
    migrate_frames_expand_ocr_status_values(&conn)?;
    Ok(())
}

fn backfill_ocr_lines_if_empty(conn: &Connection) -> rusqlite::Result<()> {
    let existing: i64 = conn.query_row("SELECT COUNT(*) FROM ocr_lines", [], |row| row.get(0))?;
    if existing > 0 {
        return Ok(());
    }
    conn.execute(
        "INSERT OR IGNORE INTO ocr_lines \
         (source_rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence) \
         SELECT rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence \
         FROM ocr_text",
        [],
    )?;
    Ok(())
}

fn migrate_frames_add_ocr_inherited(conn: &Connection) -> rusqlite::Result<()> {
    let has: bool = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('frames') WHERE name='ocr_inherited_from_frame_id'",
        [],
        |row| row.get::<_, i64>(0),
    )? > 0;
    if !has {
        add_column_if_missing(conn, "frames", "ocr_inherited_from_frame_id", "TEXT")?;
    }
    Ok(())
}

/// RP-4.6: Add OCR source region columns to frames table.
fn migrate_frames_add_ocr_rect(conn: &Connection) -> rusqlite::Result<()> {
    let columns = [
        ("ocr_rect_x", "INTEGER"),
        ("ocr_rect_y", "INTEGER"),
        ("ocr_rect_w", "INTEGER"),
        ("ocr_rect_h", "INTEGER"),
        ("ocr_rect_reason", "TEXT"),
    ];
    for (col_name, col_type) in &columns {
        let has: bool = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('frames') WHERE name=?1",
            [col_name],
            |row| row.get::<_, i64>(0),
        )? > 0;
        if !has {
            add_column_if_missing(conn, "frames", col_name, col_type)?;
        }
    }
    Ok(())
}

fn migrate_window_events_add_screen_rect(conn: &Connection) -> rusqlite::Result<()> {
    for (name, ty) in [
        ("screen_rect_x", "INTEGER"),
        ("screen_rect_y", "INTEGER"),
        ("screen_rect_w", "INTEGER"),
        ("screen_rect_h", "INTEGER"),
    ] {
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM pragma_table_info('window_events') WHERE name=?1",
            [name],
            |row| row.get(0),
        )?;
        if exists == 0 {
            add_column_if_missing(conn, "window_events", name, ty)?;
        }
    }
    Ok(())
}

fn add_column_if_missing(
    conn: &Connection,
    table_name: &str,
    column_name: &str,
    column_type: &str,
) -> rusqlite::Result<()> {
    match conn.execute(
        &format!("ALTER TABLE {table_name} ADD COLUMN {column_name} {column_type}"),
        [],
    ) {
        Ok(_) => Ok(()),
        Err(e) if is_duplicate_column_error(&e) => Ok(()),
        Err(e) => Err(e),
    }
}

fn is_duplicate_column_error(e: &rusqlite::Error) -> bool {
    e.to_string()
        .to_ascii_lowercase()
        .contains("duplicate column name")
}

/// Add source column to ocr_lines table for tracking text extraction origin.
fn migrate_ocr_lines_add_source(conn: &Connection) -> rusqlite::Result<()> {
    let has: bool = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('ocr_lines') WHERE name='source'",
        [],
        |row| row.get::<_, i64>(0),
    )? > 0;
    if !has {
        add_column_if_missing(
            conn,
            "ocr_lines",
            "source",
            "TEXT NOT NULL DEFAULT 'paddle'",
        )?;
    }
    Ok(())
}

/// RP-9: Add CHECK constraint on `frames.ocr_status` for valid values.
///
/// SQLite does not support ALTER TABLE ADD CONSTRAINT, so we must
/// recreate the table. This migration:
/// 1. Checks if the CHECK already exists (by probing an invalid value).
/// 2. If not, creates a new table with the CHECK, copies data, and swaps.
fn migrate_frames_add_ocr_status_check(conn: &Connection) -> rusqlite::Result<()> {
    // Probe: try to insert an invalid ocr_status into a temp table with the CHECK.
    // If the existing frames table already has the CHECK, skip migration.
    let has_check: bool = conn
        .execute(
            "INSERT INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status) \
             VALUES ('__rp9_probe__', 0, '', 0, '', '__invalid_probe__')",
            [],
        )
        .is_err(); // If insert fails, CHECK exists

    if has_check {
        // Clean up the probe row if it somehow got in (shouldn't happen).
        let _ = conn.execute("DELETE FROM frames WHERE frame_id = '__rp9_probe__'", []);
        return Ok(());
    }

    // Remove the probe row that succeeded (no CHECK yet).
    conn.execute("DELETE FROM frames WHERE frame_id = '__rp9_probe__'", [])?;

    // Recreate the frames table with the CHECK constraint.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS frames_new (
            frame_id TEXT PRIMARY KEY,
            timestamp_ms INTEGER NOT NULL,
            video_path TEXT NOT NULL,
            offset_ms INTEGER NOT NULL,
            segment_id TEXT NOT NULL,
            window_event_id TEXT,
            ocr_status TEXT NOT NULL DEFAULT 'pending' CHECK(ocr_status IN ('pending','processing','done','done_no_text','failed','skipped_duplicate','inherited','skipped_queue_full','skipped_no_engine')),
            storage_kind TEXT NOT NULL DEFAULT 'mp4',
            ocr_inherited_from_frame_id TEXT,
            ocr_rect_x INTEGER,
            ocr_rect_y INTEGER,
            ocr_rect_w INTEGER,
            ocr_rect_h INTEGER,
            ocr_rect_reason TEXT
        );
        INSERT OR IGNORE INTO frames_new
            (frame_id, timestamp_ms, video_path, offset_ms, segment_id,
             window_event_id, ocr_status, storage_kind,
             ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason)
            SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id,
                   window_event_id, ocr_status, storage_kind,
                   ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason
            FROM frames;
        DROP TABLE frames;
        ALTER TABLE frames_new RENAME TO frames;",
    )?;

    // Recreate indexes that were on the old frames table.
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_frames_ts ON frames(timestamp_ms);
         CREATE INDEX IF NOT EXISTS idx_frames_segment ON frames(segment_id);",
    )?;

    Ok(())
}

/// Expand ocr_status CHECK constraint to include 'done_no_text' and
/// 'skipped_no_engine'. These values were already used in code but not
/// in the CHECK constraint, causing INSERT failures on constrained tables.
fn migrate_frames_expand_ocr_status_values(conn: &Connection) -> rusqlite::Result<()> {
    // Probe: try inserting 'done_no_text'. If it succeeds, the CHECK
    // constraint doesn't include it yet and we need to migrate.
    let needs_migration: bool = conn
        .execute(
            "INSERT INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status) \
             VALUES ('__expand_probe__', 0, '', 0, '', 'done_no_text')",
            [],
        )
        .is_ok();

    if !needs_migration {
        // CHECK already includes done_no_text — nothing to do.
        return Ok(());
    }

    // Remove the probe row.
    conn.execute("DELETE FROM frames WHERE frame_id = '__expand_probe__'", [])?;

    // Recreate the frames table with the expanded CHECK constraint.
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS frames_new (
            frame_id TEXT PRIMARY KEY,
            timestamp_ms INTEGER NOT NULL,
            video_path TEXT NOT NULL,
            offset_ms INTEGER NOT NULL,
            segment_id TEXT NOT NULL,
            window_event_id TEXT,
            ocr_status TEXT NOT NULL DEFAULT 'pending' CHECK(ocr_status IN ('pending','processing','done','done_no_text','failed','skipped_duplicate','inherited','skipped_queue_full','skipped_no_engine')),
            storage_kind TEXT NOT NULL DEFAULT 'mp4',
            ocr_inherited_from_frame_id TEXT,
            ocr_rect_x INTEGER,
            ocr_rect_y INTEGER,
            ocr_rect_w INTEGER,
            ocr_rect_h INTEGER,
            ocr_rect_reason TEXT
        );
        INSERT OR IGNORE INTO frames_new
            (frame_id, timestamp_ms, video_path, offset_ms, segment_id,
             window_event_id, ocr_status, storage_kind,
             ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason)
            SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id,
                   window_event_id, ocr_status, storage_kind,
                   ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason
            FROM frames;
        DROP TABLE frames;
        ALTER TABLE frames_new RENAME TO frames;",
    )?;

    // Recreate indexes.
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_frames_ts ON frames(timestamp_ms);
         CREATE INDEX IF NOT EXISTS idx_frames_segment ON frames(segment_id);",
    )?;

    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_screen_memory.db")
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
            "ocr_lines",
            "url_visits",
            "tool_cache",
            "import_state",
            "window_activities",
            "daily_summaries",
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
            "idx_ocr_lines_frame_order",
            "idx_url_visits_ts",
            "idx_window_activities_time",
            "idx_window_activities_title",
            "idx_ds_date",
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

    /// RP-9: Verify the CHECK constraint on ocr_status rejects invalid values.
    #[test]
    fn ocr_status_check_rejects_invalid_values() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).expect("ensure_schema");

        let conn = Connection::open(&db_path).unwrap();
        // Valid values should succeed.
        for valid in &[
            "pending",
            "processing",
            "done",
            "failed",
            "skipped_duplicate",
            "inherited",
            "skipped_queue_full",
        ] {
            conn.execute(
                "INSERT INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status) \
                 VALUES (?1, 0, '', 0, '', ?2)",
                rusqlite::params![format!("test_{}", valid), valid],
            ).expect(&format!("valid ocr_status '{}' should be accepted", valid));
        }
        // Invalid value should be rejected by CHECK constraint.
        let result = conn.execute(
            "INSERT INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status) \
             VALUES ('bad', 0, '', 0, '', 'invalid_status')",
            [],
        );
        assert!(
            result.is_err(),
            "invalid ocr_status should be rejected by CHECK constraint"
        );
        let err_msg = result.unwrap_err().to_string();
        assert!(
            err_msg.contains("CHECK constraint failed"),
            "error should mention CHECK constraint: {err_msg}"
        );
    }

    /// RP-9: Verify the migration adds the CHECK constraint to an existing database.
    #[test]
    fn migrate_adds_ocr_status_check_to_existing_db() {
        // Create a schema without the CHECK constraint first.
        let db_path = temp_db_path();
        let conn = Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS frames (
                frame_id TEXT PRIMARY KEY,
                timestamp_ms INTEGER NOT NULL,
                video_path TEXT NOT NULL,
                offset_ms INTEGER NOT NULL,
                segment_id TEXT NOT NULL,
                window_event_id TEXT,
                ocr_status TEXT NOT NULL DEFAULT 'pending',
                storage_kind TEXT NOT NULL DEFAULT 'mp4',
                ocr_inherited_from_frame_id TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_frames_ts ON frames(timestamp_ms);
            CREATE INDEX IF NOT EXISTS idx_frames_segment ON frames(segment_id);",
        )
        .unwrap();

        // Insert a valid row and an invalid ocr_status (no CHECK yet, should succeed).
        conn.execute(
            "INSERT INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status) \
             VALUES ('pre_existing', 0, '', 0, '', 'done')",
            [],
        ).unwrap();

        // Now run ensure_schema which includes the migration.
        ensure_schema(&db_path).expect("migration should succeed");

        // Verify the CHECK constraint now exists — invalid value should be rejected.
        let conn = Connection::open(&db_path).unwrap();
        let result = conn.execute(
            "INSERT INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status) \
             VALUES ('bad2', 0, '', 0, '', 'totally_invalid')",
            [],
        );
        assert!(
            result.is_err(),
            "CHECK constraint should reject invalid ocr_status after migration"
        );

        // Verify the pre-existing row was preserved.
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM frames WHERE frame_id = 'pre_existing'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "pre-existing data should be preserved after migration"
        );
    }
}
