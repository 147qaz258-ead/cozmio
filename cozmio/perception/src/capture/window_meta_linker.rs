//! Imports Layer 1 fact_stream window snapshots into Layer 2 window_events.

use rusqlite::Connection;
use std::path::PathBuf;
use std::sync::mpsc;
use ulid::Ulid;

use crate::fact_stream::reader::FactStreamReader;
use crate::fact_stream::schema::WindowSnapshot;
use crate::storage::writer::WriteRequest;
use crate::types::WindowEventFact;

const IMPORT_KEY: &str = "fact_stream_window_events";

/// Reads Layer 1 snapshots and imports them into the Layer 2 window_events table.
/// Uses a bookmark in the `import_state` table for deduplication.
pub struct WindowMetaLinker {
    reader: FactStreamReader,
    writer_tx: mpsc::Sender<WriteRequest>,
    db_path: PathBuf,
}

impl WindowMetaLinker {
    pub fn new(
        reader: FactStreamReader,
        writer_tx: mpsc::Sender<WriteRequest>,
        db_path: PathBuf,
    ) -> Self {
        Self {
            reader,
            writer_tx,
            db_path,
        }
    }

    /// Import new window events from Layer 1.
    /// Returns the number of events imported.
    pub fn import_new(&self) -> Result<usize, Box<dyn std::error::Error>> {
        let conn =
            Connection::open_with_flags(&self.db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;

        // Read bookmark (stored in milliseconds)
        let (last_ts_ms, last_id) = self.read_bookmark(&conn)?;

        // Read Layer 1 snapshots. range() uses seconds for from_ts/to_ts,
        // so convert the millisecond bookmark to seconds.
        let from_ts_s = if last_ts_ms > 0 { last_ts_ms / 1000 } else { 0 };
        let now_s = chrono::Local::now().timestamp();
        let snapshots = self.reader.range(from_ts_s, now_s)?;

        // Filter to only snapshots after the bookmark (by timestamp_ms, then id)
        let new_snapshots: Vec<&WindowSnapshot> = snapshots
            .iter()
            .filter(|s| {
                s.timestamp_ms > last_ts_ms || (s.timestamp_ms == last_ts_ms && s.id > last_id)
            })
            .collect();

        if new_snapshots.is_empty() {
            return Ok(0);
        }

        // Convert to WindowEventFact with nearest_frame_id lookup
        let mut events = Vec::new();
        for snap in &new_snapshots {
            let nearest_frame_id = self.find_nearest_frame(snap.timestamp_ms)?;
            events.push(WindowEventFact {
                event_id: Ulid::new().to_string(),
                timestamp_ms: snap.timestamp_ms,
                trigger_reason: format!("{:?}", snap.trigger_reason),
                window_title: Some(snap.window_title.clone()),
                process_name: Some(snap.process_name.clone()),
                pid: Some(snap.pid as i32),
                cwd: snap.cwd.clone(),
                nearest_frame_id,
                screen_rect_x: Some(snap.screen_rect.x),
                screen_rect_y: Some(snap.screen_rect.y),
                screen_rect_w: Some(snap.screen_rect.width.min(i32::MAX as u32) as i32),
                screen_rect_h: Some(snap.screen_rect.height.min(i32::MAX as u32) as i32),
            });
        }

        let count = events.len();

        // Update bookmark to the latest snapshot
        let last_snap = new_snapshots.last().unwrap();

        // Send events to writer channel
        let _ = self
            .writer_tx
            .send(WriteRequest::AppendWindowEvents(events));

        // Update bookmark (needs write access, so use a separate connection)
        self.update_bookmark(last_snap.timestamp_ms, &last_snap.id)?;

        Ok(count)
    }

    fn read_bookmark(
        &self,
        conn: &Connection,
    ) -> Result<(i64, String), Box<dyn std::error::Error>> {
        match conn.query_row(
            "SELECT last_timestamp_ms, last_source_id FROM import_state WHERE import_key = ?1",
            [IMPORT_KEY],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        ) {
            Ok(tuple) => Ok(tuple),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok((0, String::new())),
            Err(e) => Err(e.into()),
        }
    }

    fn update_bookmark(&self, ts_ms: i64, id: &str) -> Result<(), Box<dyn std::error::Error>> {
        let conn = Connection::open(&self.db_path)?;
        conn.execute(
            "INSERT OR REPLACE INTO import_state (import_key, last_timestamp_ms, last_source_id) \
             VALUES (?1, ?2, ?3)",
            rusqlite::params![IMPORT_KEY, ts_ms, id],
        )?;
        Ok(())
    }

    fn find_nearest_frame(
        &self,
        event_ts_ms: i64,
    ) -> Result<Option<String>, Box<dyn std::error::Error>> {
        let conn =
            Connection::open_with_flags(&self.db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let result = conn.query_row(
            "SELECT frame_id FROM frames ORDER BY ABS(timestamp_ms - ?1) LIMIT 1",
            [event_ts_ms],
            |row| row.get::<_, String>(0),
        );
        match result {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fact_stream::schema::{ScreenRect, TriggerReason, WindowSnapshot};
    use crate::storage::schema::ensure_schema;
    use crate::storage::writer::{create_writer_channel, ScreenMemoryWriter};
    use crate::types::FrameFact;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn make_layer1_snapshot(id: &str, ts_ms: i64, process: &str) -> WindowSnapshot {
        WindowSnapshot {
            id: id.into(),
            timestamp: ts_ms / 1000,
            timestamp_ms: ts_ms,
            trigger_reason: TriggerReason::WindowChange,
            window_title: format!("{} - Window", process),
            process_name: process.into(),
            pid: 1000,
            cwd: None,
            screen_rect: ScreenRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            visual_ref: None,
        }
    }

    fn seed_layer1(dir: &std::path::Path, snapshots: &[WindowSnapshot]) {
        use crate::fact_stream::storage::FactStreamStorage;
        let storage = FactStreamStorage::new(dir);
        for snap in snapshots {
            storage.append_snapshot(snap).unwrap();
        }
    }

    fn make_frame(frame_id: &str, ts_ms: i64, seg_id: &str) -> FrameFact {
        FrameFact {
            frame_id: frame_id.into(),
            timestamp_ms: ts_ms,
            video_path: "test.mp4".into(),
            offset_ms: 0,
            segment_id: seg_id.into(),
            window_event_id: None,
            ocr_status: "pending".into(),
            storage_kind: "mp4".into(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    /// Test 1: Bookmark idempotency - import same snapshots twice, count stays same.
    #[test]
    fn bookmark_idempotency() {
        let tmp = temp_dir();
        let data_dir = tmp.path().join("data");
        let db_path = tmp.path().join("test.db");

        // Setup Layer 1
        std::fs::create_dir_all(&data_dir).unwrap();
        let snaps = vec![
            make_layer1_snapshot("s1", 1000000, "code.exe"),
            make_layer1_snapshot("s2", 1001000, "chrome.exe"),
        ];
        seed_layer1(&data_dir, &snaps);

        // Setup Layer 2
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Create reader for Layer 1
        let storage = crate::fact_stream::storage::FactStreamStorage::new(&data_dir);
        let reader = FactStreamReader::new(storage);

        let linker = WindowMetaLinker::new(reader, tx.clone(), db_path.clone());

        // First import
        let count1 = linker.import_new().unwrap();
        assert_eq!(count1, 2);

        // Flush writer so events are in DB
        writer.flush_pending().unwrap();

        // Second import (same data, bookmark should prevent re-import)
        let storage2 = crate::fact_stream::storage::FactStreamStorage::new(&data_dir);
        let reader2 = FactStreamReader::new(storage2);
        let linker2 = WindowMetaLinker::new(reader2, tx.clone(), db_path.clone());
        let count2 = linker2.import_new().unwrap();
        assert_eq!(count2, 0, "second import should return 0 (idempotent)");

        // Verify total events in DB
        let conn = Connection::open(&db_path).unwrap();
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM window_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 2, "window_events count should remain 2");
    }

    /// Test 2: nearest_frame_id - given frames at known timestamps, verify closest match.
    #[test]
    fn nearest_frame_id_lookup() {
        let tmp = temp_dir();
        let data_dir = tmp.path().join("data");
        let db_path = tmp.path().join("test.db");

        std::fs::create_dir_all(&data_dir).unwrap();

        // Layer 1 snapshot at ts_ms = 5000
        let snaps = vec![make_layer1_snapshot("s1", 5000, "code.exe")];
        seed_layer1(&data_dir, &snaps);

        // Layer 2 with frames at 1000, 4000, 8000
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frames = vec![
            make_frame("f-1000", 1000, "seg1"),
            make_frame("f-4000", 4000, "seg1"),
            make_frame("f-8000", 8000, "seg1"),
        ];
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        writer.flush_pending().unwrap();

        // Import
        let storage = crate::fact_stream::storage::FactStreamStorage::new(&data_dir);
        let reader = FactStreamReader::new(storage);
        let linker = WindowMetaLinker::new(reader, tx.clone(), db_path.clone());
        let count = linker.import_new().unwrap();
        assert_eq!(count, 1);
        writer.flush_pending().unwrap();

        // Check nearest_frame_id for event at 5000ms
        // Closest is f-4000 (diff=1000) vs f-8000 (diff=3000) vs f-1000 (diff=4000)
        let conn = Connection::open(&db_path).unwrap();
        let nearest: Option<String> = conn
            .query_row(
                "SELECT nearest_frame_id FROM window_events LIMIT 1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(nearest, Some("f-4000".into()));
    }

    /// Test 3: Multiple imports with new data appended between calls.
    #[test]
    fn incremental_import() {
        let tmp = temp_dir();
        let data_dir = tmp.path().join("data");
        let db_path = tmp.path().join("test.db");

        std::fs::create_dir_all(&data_dir).unwrap();

        // First batch
        let snaps1 = vec![make_layer1_snapshot("s1", 1000000, "code.exe")];
        seed_layer1(&data_dir, &snaps1);

        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let storage = crate::fact_stream::storage::FactStreamStorage::new(&data_dir);
        let reader = FactStreamReader::new(storage);
        let linker = WindowMetaLinker::new(reader, tx.clone(), db_path.clone());

        let count1 = linker.import_new().unwrap();
        assert_eq!(count1, 1);
        writer.flush_pending().unwrap();

        // Append second batch
        let snaps2 = vec![make_layer1_snapshot("s2", 2000000, "chrome.exe")];
        seed_layer1(&data_dir, &snaps2);

        let storage2 = crate::fact_stream::storage::FactStreamStorage::new(&data_dir);
        let reader2 = FactStreamReader::new(storage2);
        let linker2 = WindowMetaLinker::new(reader2, tx.clone(), db_path.clone());

        let count2 = linker2.import_new().unwrap();
        assert_eq!(count2, 1, "should import only the new snapshot");
        writer.flush_pending().unwrap();

        let conn = Connection::open(&db_path).unwrap();
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM window_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 2);
    }
}
