//! Health statistics for the screen memory subsystem.

use rusqlite::Connection;
use std::path::Path;

/// Total disk usage in MB for the screen_memory directory tree.
pub fn disk_used_mb(path: &Path) -> u64 {
    let mut total: u64 = 0;
    if path.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_dir() {
                    total += disk_used_mb(&p);
                } else if let Ok(meta) = p.metadata() {
                    total += meta.len();
                }
            }
        }
    } else if let Ok(meta) = path.metadata() {
        total += meta.len();
    }
    total / (1024 * 1024)
}

/// Count total frames in the database.
pub fn frames_total(db_path: &Path) -> rusqlite::Result<i64> {
    let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row("SELECT COUNT(*) FROM frames", [], |row| row.get(0))
}

/// Return the oldest frame day as "YYYY-MM-DD", or None if no frames.
pub fn oldest_day(db_path: &Path) -> rusqlite::Result<Option<String>> {
    let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row("SELECT MIN(timestamp_ms) FROM frames", [], |row| {
        let ts: Option<i64> = row.get(0)?;
        Ok(ts.map(|ms| {
            let dt = chrono::DateTime::from_timestamp_millis(ms).unwrap_or_default();
            dt.format("%Y-%m-%d").to_string()
        }))
    })
}

/// Count total OCR text entries.
pub fn ocr_entries_total(db_path: &Path) -> rusqlite::Result<i64> {
    let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row("SELECT COUNT(*) FROM ocr_text", [], |row| row.get(0))
}

/// Count total window events.
pub fn window_events_total(db_path: &Path) -> rusqlite::Result<i64> {
    let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row("SELECT COUNT(*) FROM window_events", [], |row| row.get(0))
}

/// Count total segments.
pub fn segments_total(db_path: &Path) -> rusqlite::Result<i64> {
    let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.query_row("SELECT COUNT(*) FROM segments", [], |row| row.get(0))
}

#[cfg(test)]
mod tests {
    use super::super::schema::ensure_schema;
    use super::super::writer::{create_writer_channel, ScreenMemoryWriter, WriteRequest};
    use super::*;
    use crate::types::FrameFact;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_stats.db")
    }

    fn make_frame(i: usize, ts: i64) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts,
            video_path: format!("videos/seg.mp4"),
            offset_ms: i as i64 * 1000,
            segment_id: "seg_001".to_string(),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: "mp4".to_string(),

            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    #[test]
    fn disk_used_mb_on_temp_dir() {
        let tmp = tempfile::tempdir().unwrap();
        // Write a small file
        std::fs::write(tmp.path().join("test.bin"), vec![0u8; 1024 * 1024]).unwrap();
        let mb = disk_used_mb(tmp.path());
        assert_eq!(mb, 1);
    }

    #[test]
    fn frames_total_empty_db() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        assert_eq!(frames_total(&db_path).unwrap(), 0);
    }

    #[test]
    fn frames_total_after_insert() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frames: Vec<FrameFact> = (0..50).map(|i| make_frame(i, 1000 + i as i64)).collect();
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        assert_eq!(frames_total(&db_path).unwrap(), 50);
    }

    #[test]
    fn oldest_day_empty_db() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        assert_eq!(oldest_day(&db_path).unwrap(), None);
    }

    #[test]
    fn oldest_day_after_insert() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        // 2025-01-15 00:00:00 UTC in ms
        let ts_ms = 1736899200000;

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frames = vec![make_frame(0, ts_ms), make_frame(1, ts_ms + 86400000)];
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let day = oldest_day(&db_path).unwrap();
        assert!(day.is_some());
        assert_eq!(day.unwrap(), "2025-01-15");
    }

    #[test]
    fn ocr_entries_total_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        assert_eq!(ocr_entries_total(&db_path).unwrap(), 0);
    }

    #[test]
    fn window_events_total_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        assert_eq!(window_events_total(&db_path).unwrap(), 0);
    }

    #[test]
    fn segments_total_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        assert_eq!(segments_total(&db_path).unwrap(), 0);
    }
}
