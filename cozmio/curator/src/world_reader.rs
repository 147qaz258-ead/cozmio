//! World projection reader for Memory Curator.
//!
//! Reads window activity records from `screen_memory.db:window_activities`
//! starting from a cursor position. The cursor tracks how many events have
//! been consumed so the Curator doesn't re-process old data.
//!
//! Previously read `world/days/<date>.md` files; now queries the
//! `window_activities` table directly for structured data.
//!
//! Anchors:
//! - `docs/superpowers/specs/2026-05-28-memory-compression-flywheel-design.md`
//! - `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md` (Silver -> Gold)

use std::path::Path;

use serde::{Deserialize, Serialize};

// ---------- Cursor ----------

/// Tracks how far the Curator has consumed into the world projection.
/// Stored as JSON at `memory_curator/world_cursor.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorldCursor {
    /// ISO date string, e.g. "2026-05-28"
    pub date: String,
    /// Number of events already consumed (0-based index of next event to read)
    pub last_event_idx: usize,
}

impl WorldCursor {
    pub fn new(date: String) -> Self {
        Self {
            date,
            last_event_idx: 0,
        }
    }
}

/// Read cursor from disk. Returns a fresh cursor (idx=0) if the file doesn't
/// exist or the date has changed (cross-day reset).
pub fn read_cursor(cursor_path: &Path, today: &str) -> WorldCursor {
    let content = match std::fs::read_to_string(cursor_path) {
        Ok(c) => c,
        Err(_) => return WorldCursor::new(today.to_string()),
    };
    let cursor: WorldCursor = match serde_json::from_str(&content) {
        Ok(c) => c,
        Err(_) => return WorldCursor::new(today.to_string()),
    };
    // Cross-day reset: if the cursor's date doesn't match today, start fresh
    if cursor.date != today {
        return WorldCursor::new(today.to_string());
    }
    cursor
}

/// Write cursor to disk (atomic: .tmp + rename).
pub fn write_cursor(cursor_path: &Path, cursor: &WorldCursor) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(cursor)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    let tmp_path = cursor_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)?;
    std::fs::rename(&tmp_path, cursor_path)?;
    Ok(())
}

// ---------- World events ----------

/// A single event read from `window_activities` table.
/// Fields are raw mechanical facts -- no semantic labels.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorldEvent {
    /// 0-based index in the result set (for cursor tracking)
    pub idx: usize,
    /// Start time from the record, e.g. "2026-05-28T17:24:07+00:00"
    pub time: String,
    /// Event type: "WindowActivity"
    pub trigger: String,
    /// Process name from the record, e.g. "chrome.exe"
    pub process_info: String,
    /// Body text (window_title + ocr_summary if available)
    pub body: String,
}

/// Number of events to read per batch (balances context size vs coverage).
pub const DEFAULT_BATCH_SIZE: usize = 200;

/// Parse error for world projection reading.
#[derive(Debug)]
pub enum WorldReadError {
    Io(std::io::Error),
    Sqlite(rusqlite::Error),
}

impl std::fmt::Display for WorldReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WorldReadError::Io(e) => write!(f, "io error: {}", e),
            WorldReadError::Sqlite(e) => write!(f, "sqlite error: {}", e),
        }
    }
}

impl std::error::Error for WorldReadError {}

impl From<std::io::Error> for WorldReadError {
    fn from(e: std::io::Error) -> Self {
        WorldReadError::Io(e)
    }
}

impl From<rusqlite::Error> for WorldReadError {
    fn from(e: rusqlite::Error) -> Self {
        WorldReadError::Sqlite(e)
    }
}

/// Read events from `window_activities` table for a given date,
/// starting at `from_event_idx`.
///
/// Returns `(events, new_cursor_idx)` where `new_cursor_idx` is the number of
/// total events seen so far (cursor should be updated to this value).
///
/// If the database doesn't exist or the table is empty, returns
/// `(vec![], from_event_idx)` -- no change.
pub fn read_world_projection(
    db_path: &Path,
    date: &str,
    from_event_idx: usize,
    batch_size: usize,
) -> Result<(Vec<WorldEvent>, usize), WorldReadError> {
    if !db_path.exists() {
        return Ok((vec![], from_event_idx));
    }

    let conn =
        rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;

    // Query window_activities for the given date.
    // start_time is ISO 8601, so we match on the date prefix.
    let date_prefix = format!("{}%", date);
    let mut stmt = conn.prepare(
        "SELECT activity_id, window_title, process_name, start_time, end_time, \
         duration_seconds, ocr_summary \
         FROM window_activities \
         WHERE start_time LIKE ?1 \
         ORDER BY start_time ASC",
    )?;

    let rows: Vec<WorldEvent> = stmt
        .query_map([&date_prefix], |row| {
            let _activity_id: String = row.get(0)?;
            let window_title: String = row.get(1)?;
            let process_name: Option<String> = row.get(2)?;
            let start_time: String = row.get(3)?;
            let _end_time: String = row.get(4)?;
            let duration_seconds: i64 = row.get(5)?;
            let ocr_summary: Option<String> = row.get(6)?;

            let process_info = process_name.unwrap_or_default();
            let mut body = format!("window_title: {}\n", window_title);
            body.push_str(&format!("duration: {}s\n", duration_seconds));
            if let Some(ref ocr) = ocr_summary {
                if !ocr.is_empty() {
                    body.push_str(&format!("ocr_summary: {}\n", ocr));
                }
            }

            Ok(WorldEvent {
                idx: 0, // Will be set after collecting all rows
                time: start_time,
                trigger: "WindowActivity".to_string(),
                process_info,
                body,
            })
        })?
        .filter_map(|r| r.ok())
        .enumerate()
        .map(|(idx, mut evt)| {
            evt.idx = idx;
            evt
        })
        .collect();

    let total_events = rows.len();
    if from_event_idx >= total_events {
        return Ok((vec![], total_events));
    }

    let end_idx = std::cmp::min(from_event_idx + batch_size, total_events);
    let batch = rows[from_event_idx..end_idx].to_vec();

    Ok((batch, end_idx))
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_contract::paths::CuratorPaths;

    #[test]
    fn cursor_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cursor.json");
        let cursor = WorldCursor {
            date: "2026-05-28".to_string(),
            last_event_idx: 42,
        };
        write_cursor(&path, &cursor).unwrap();
        let loaded = read_cursor(&path, "2026-05-28");
        assert_eq!(loaded, cursor);
    }

    #[test]
    fn cursor_cross_day_reset() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("cursor.json");
        let cursor = WorldCursor {
            date: "2026-05-28".to_string(),
            last_event_idx: 100,
        };
        write_cursor(&path, &cursor).unwrap();
        // Reading with a different date -> reset to 0
        let loaded = read_cursor(&path, "2026-05-29");
        assert_eq!(loaded.date, "2026-05-29");
        assert_eq!(loaded.last_event_idx, 0);
    }

    #[test]
    fn cursor_missing_file_returns_fresh() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("nonexistent.json");
        let cursor = read_cursor(&path, "2026-05-28");
        assert_eq!(cursor.date, "2026-05-28");
        assert_eq!(cursor.last_event_idx, 0);
    }

    #[test]
    fn read_world_projection_batch() {
        let tmp = tempfile::tempdir().unwrap();
        let app_paths = cozmio_memory::utils::paths::AppPaths::new(tmp.path());
        let db_path = &app_paths.perception.screen.db_path;

        // Create the database with schema and test data
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        crate::perception::storage::schema::ensure_schema(db_path).unwrap();

        {
            let conn = rusqlite::Connection::open(db_path).unwrap();
            for i in 0..5 {
                conn.execute(
                    "INSERT INTO window_activities (activity_id, window_title, process_name, start_time, end_time, duration_seconds, created_at) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    (
                        format!("act-{}", i),
                        format!("Test Window {}", i),
                        "test.exe",
                        format!("2026-05-28T10:00:{:02}+00:00", i),
                        format!("2026-05-28T10:01:{:02}+00:00", i),
                        60,
                        "2026-05-28T10:01:00+00:00",
                    ),
                ).unwrap();
            }
        }

        // Read first batch (3 events)
        let (batch, cursor) = read_world_projection(db_path, "2026-05-28", 0, 3).unwrap();
        assert_eq!(batch.len(), 3);
        assert_eq!(cursor, 3);
        assert_eq!(batch[0].trigger, "WindowActivity");
        assert!(batch[0].body.contains("Test Window 0"));

        // Read second batch from cursor
        let (batch2, cursor2) = read_world_projection(db_path, "2026-05-28", cursor, 3).unwrap();
        assert_eq!(batch2.len(), 2);
        assert_eq!(cursor2, 5);
        assert!(batch2[0].body.contains("Test Window 3"));

        // Read beyond end
        let (batch3, cursor3) = read_world_projection(db_path, "2026-05-28", cursor2, 3).unwrap();
        assert_eq!(batch3.len(), 0);
        assert_eq!(cursor3, 5);
    }

    #[test]
    fn read_world_projection_missing_db() {
        let (batch, cursor) = read_world_projection(
            Path::new("/nonexistent/screen_memory.db"),
            "2026-05-28",
            0,
            200,
        )
        .unwrap();
        assert_eq!(batch.len(), 0);
        assert_eq!(cursor, 0);
    }

    #[test]
    fn world_cursor_path_is_correct() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = CuratorPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(&base));
        assert_eq!(
            p.world_cursor_path(),
            base.join("memory_curator").join("world_cursor.json")
        );
    }
}
