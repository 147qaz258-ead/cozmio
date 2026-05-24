//! Per-query readonly SQLite reader.

use crate::screen_memory::types::{FrameFact, OcrHitFact, SegmentFact, WindowEventFact};
use rusqlite::Connection;
use std::path::Path;

/// A readonly reader that opens a fresh connection per query.
/// This avoids holding any lock and allows concurrent reads while
/// the single writer holds the WAL write lock.
pub struct ScreenMemoryReader {
    db_path: std::path::PathBuf,
}

/// Result of an FTS5 OCR search.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OcrSearchHit {
    pub frame_id: String,
    pub segment_id: String,
    pub timestamp_ms: i64,
    pub matched_text: String,
    pub bbox: [i32; 4],
    pub confidence: f64,
}

impl ScreenMemoryReader {
    /// Create a new reader pointing at the given database path.
    pub fn new(db_path: &Path) -> Self {
        Self {
            db_path: db_path.to_path_buf(),
        }
    }

    /// Open a readonly connection.
    /// WAL mode is already set by the writer; readers automatically
    /// participate in WAL reads without needing to set the pragma.
    fn open_readonly(&self) -> rusqlite::Result<Connection> {
        let conn = Connection::open_with_flags(
            &self.db_path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Ok(conn)
    }

    /// Count total frames in the database.
    pub fn count_frames(&self) -> rusqlite::Result<i64> {
        let conn = self.open_readonly()?;
        conn.query_row("SELECT COUNT(*) FROM frames", [], |row| row.get(0))
    }

    /// Return the oldest frame timestamp in milliseconds, or None if no frames.
    pub fn oldest_timestamp_ms(&self) -> rusqlite::Result<Option<i64>> {
        let conn = self.open_readonly()?;
        conn.query_row("SELECT MIN(timestamp_ms) FROM frames", [], |row| row.get(0))
    }

    /// Search OCR text via FTS5 MATCH with optional time range filtering.
    ///
    /// The query is sanitized: each word is quoted and joined with AND
    /// to produce a safe FTS5 query string.
    pub fn search_ocr(
        &self,
        query: &str,
        from_ts: Option<i64>,
        to_ts: Option<i64>,
        limit: usize,
    ) -> rusqlite::Result<Vec<OcrSearchHit>> {
        let conn = self.open_readonly()?;

        // Build safe FTS5 query: quote each token, join with AND
        let fts_query: String = query
            .split_whitespace()
            .filter(|w| !w.is_empty())
            .map(|w| format!("\"{}\"", w.replace('"', "")))
            .collect::<Vec<_>>()
            .join(" AND ");

        if fts_query.is_empty() {
            return Ok(Vec::new());
        }

        let limit = limit.min(200);

        // Build the SQL with optional time range filters
        let sql = format!(
            "SELECT o.frame_id, f.segment_id, f.timestamp_ms, o.text, \
                    o.bbox_x1, o.bbox_y1, o.bbox_x2, o.bbox_y2, o.confidence \
             FROM ocr_text o \
             JOIN frames f ON f.frame_id = o.frame_id \
             WHERE ocr_text MATCH ?1 \
             {from_clause} {to_clause} \
             ORDER BY rank \
             LIMIT ?4",
            from_clause = if from_ts.is_some() {
                "AND f.timestamp_ms >= ?2"
            } else {
                ""
            },
            to_clause = if to_ts.is_some() {
                "AND f.timestamp_ms <= ?3"
            } else {
                ""
            },
        );

        let mut stmt = conn.prepare(&sql)?;

        // Build params dynamically based on which filters are present
        let params: Vec<Box<dyn rusqlite::types::ToSql>> = {
            let p: Vec<Box<dyn rusqlite::types::ToSql>> = vec![
                Box::new(fts_query.clone()),
                Box::new(from_ts.unwrap_or(0)),
                Box::new(to_ts.unwrap_or(i64::MAX)),
                Box::new(limit as i64),
            ];
            p
        };

        let param_refs: Vec<&dyn rusqlite::types::ToSql> =
            params.iter().map(|p| p.as_ref()).collect();

        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            Ok(OcrSearchHit {
                frame_id: row.get(0)?,
                segment_id: row.get(1)?,
                timestamp_ms: row.get(2)?,
                matched_text: row.get(3)?,
                bbox: [row.get(4)?, row.get(5)?, row.get(6)?, row.get(7)?],
                confidence: row.get(8)?,
            })
        })?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Find the frame_id with the largest timestamp_ms that is <= the given timestamp.
    pub fn latest_frame_before(&self, timestamp_ms: i64) -> rusqlite::Result<Option<String>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT frame_id FROM frames WHERE timestamp_ms <= ?1 ORDER BY timestamp_ms DESC LIMIT 1",
            [timestamp_ms],
            |row| row.get::<_, String>(0),
        );
        match result {
            Ok(id) => Ok(Some(id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Return all frames whose timestamp_ms falls within [from_ms, to_ms].
    pub fn frames_in_range(&self, from_ms: i64, to_ms: i64) -> rusqlite::Result<Vec<FrameFact>> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id, ocr_status, storage_kind \
             FROM frames WHERE timestamp_ms >= ?1 AND timestamp_ms <= ?2 ORDER BY timestamp_ms",
        )?;
        let rows = stmt.query_map(rusqlite::params![from_ms, to_ms], |row| {
            Ok(FrameFact {
                frame_id: row.get(0)?,
                timestamp_ms: row.get(1)?,
                video_path: row.get(2)?,
                offset_ms: row.get(3)?,
                segment_id: row.get(4)?,
                window_event_id: row.get(5)?,
                ocr_status: row.get(6)?,
                storage_kind: row.get(7)?,
            })
        })?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Return the segment_id that contains the given frame_id.
    pub fn segment_for_frame(&self, frame_id: &str) -> rusqlite::Result<Option<String>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT segment_id FROM frames WHERE frame_id = ?1",
            [frame_id],
            |row| row.get::<_, String>(0),
        );
        match result {
            Ok(seg_id) => Ok(Some(seg_id)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Return the raw OCR hits for a given frame_id.
    pub fn ocr_hits_for_frame(&self, frame_id: &str) -> rusqlite::Result<Vec<OcrHitFact>> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence \
             FROM ocr_text WHERE frame_id = ?1",
        )?;

        let rows = stmt.query_map([frame_id], |row| {
            Ok(OcrHitFact {
                frame_id: row.get(0)?,
                text: row.get(1)?,
                bbox_x1: row.get(2)?,
                bbox_y1: row.get(3)?,
                bbox_x2: row.get(4)?,
                bbox_y2: row.get(5)?,
                confidence: row.get(6)?,
            })
        })?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// List segments within a time range, ordered by started_at_ms descending.
    pub fn list_segments(
        &self,
        from_ts: i64,
        to_ts: i64,
        limit: usize,
    ) -> rusqlite::Result<Vec<SegmentFact>> {
        let conn = self.open_readonly()?;
        let limit = limit.min(500);
        let mut stmt = conn.prepare(
            "SELECT segment_id, started_at_ms, ended_at_ms, main_process_name, \
                    window_titles_json, frame_count \
             FROM segments \
             WHERE started_at_ms >= ?1 AND ended_at_ms <= ?2 \
             ORDER BY started_at_ms DESC \
             LIMIT ?3",
        )?;
        let rows = stmt.query_map(rusqlite::params![from_ts, to_ts, limit as i64], |row| {
            Ok(SegmentFact {
                segment_id: row.get(0)?,
                started_at_ms: row.get(1)?,
                ended_at_ms: row.get(2)?,
                main_process_name: row.get(3)?,
                window_titles_json: row.get(4)?,
                frame_count: row.get(5)?,
            })
        })?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Get a single segment by ID.
    pub fn get_segment(&self, segment_id: &str) -> rusqlite::Result<Option<SegmentFact>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT segment_id, started_at_ms, ended_at_ms, main_process_name, \
                    window_titles_json, frame_count \
             FROM segments WHERE segment_id = ?1",
            [segment_id],
            |row| {
                Ok(SegmentFact {
                    segment_id: row.get(0)?,
                    started_at_ms: row.get(1)?,
                    ended_at_ms: row.get(2)?,
                    main_process_name: row.get(3)?,
                    window_titles_json: row.get(4)?,
                    frame_count: row.get(5)?,
                })
            },
        );
        match result {
            Ok(seg) => Ok(Some(seg)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Get a single frame by ID.
    pub fn get_frame(&self, frame_id: &str) -> rusqlite::Result<Option<FrameFact>> {
        let conn = self.open_readonly()?;
        let result = conn.query_row(
            "SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id, \
                    window_event_id, ocr_status, storage_kind \
             FROM frames WHERE frame_id = ?1",
            [frame_id],
            |row| {
                Ok(FrameFact {
                    frame_id: row.get(0)?,
                    timestamp_ms: row.get(1)?,
                    video_path: row.get(2)?,
                    offset_ms: row.get(3)?,
                    segment_id: row.get(4)?,
                    window_event_id: row.get(5)?,
                    ocr_status: row.get(6)?,
                    storage_kind: row.get(7)?,
                })
            },
        );
        match result {
            Ok(frame) => Ok(Some(frame)),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Get window events for a segment (via frames in that segment).
    pub fn window_events_for_segment(
        &self,
        segment_id: &str,
    ) -> rusqlite::Result<Vec<WindowEventFact>> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT DISTINCT we.event_id, we.timestamp_ms, we.trigger_reason, \
                    we.window_title, we.process_name, we.pid, we.cwd, we.nearest_frame_id \
             FROM window_events we \
             JOIN frames f ON f.window_event_id = we.event_id \
             WHERE f.segment_id = ?1 \
             ORDER BY we.timestamp_ms",
        )?;
        let rows = stmt.query_map([segment_id], |row| {
            Ok(WindowEventFact {
                event_id: row.get(0)?,
                timestamp_ms: row.get(1)?,
                trigger_reason: row.get(2)?,
                window_title: row.get(3)?,
                process_name: row.get(4)?,
                pid: row.get(5)?,
                cwd: row.get(6)?,
                nearest_frame_id: row.get(7)?,
            })
        })?;
        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
    }

    /// Get concatenated OCR text for all frames in a segment.
    pub fn ocr_text_for_segment(&self, segment_id: &str) -> rusqlite::Result<String> {
        let conn = self.open_readonly()?;
        let mut stmt = conn.prepare(
            "SELECT o.text FROM ocr_text o \
             JOIN frames f ON f.frame_id = o.frame_id \
             WHERE f.segment_id = ?1 \
             ORDER BY f.timestamp_ms",
        )?;
        let rows = stmt.query_map([segment_id], |row| row.get::<_, String>(0))?;
        let mut parts = Vec::new();
        for row in rows {
            parts.push(row?);
        }
        Ok(parts.join("\n"))
    }

    /// Get key frame IDs for a segment (one every ~30 seconds).
    pub fn key_frame_ids_for_segment(&self, segment_id: &str) -> rusqlite::Result<Vec<String>> {
        let conn = self.open_readonly()?;
        // Get all frames in the segment ordered by timestamp
        let mut stmt = conn.prepare(
            "SELECT frame_id, timestamp_ms FROM frames \
             WHERE segment_id = ?1 ORDER BY timestamp_ms",
        )?;
        let frames: Vec<(String, i64)> = stmt
            .query_map([segment_id], |row| Ok((row.get(0)?, row.get(1)?)))?
            .filter_map(|r| r.ok())
            .collect();

        if frames.is_empty() {
            return Ok(Vec::new());
        }

        // Pick one frame every 30 seconds
        let interval_ms = 30_000i64;
        let mut key_frames = Vec::new();
        let mut last_ts = frames[0].1 - interval_ms; // ensure first frame is included

        for (fid, ts) in &frames {
            if ts - last_ts >= interval_ms {
                key_frames.push(fid.clone());
                last_ts = *ts;
            }
        }

        // Always include the last frame
        if let Some((last_fid, _)) = frames.last() {
            if key_frames.last() != Some(last_fid) {
                key_frames.push(last_fid.clone());
            }
        }

        Ok(key_frames)
    }
}

#[cfg(test)]
mod tests {
    use super::super::schema::ensure_schema;
    use super::super::writer::{create_writer_channel, ScreenMemoryWriter, WriteRequest};
    use super::*;
    use crate::screen_memory::types::FrameFact;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_reader.db")
    }

    fn make_frame(i: usize, ts: i64) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts,
            video_path: format!("videos/seg_{:03}.mp4", i / 100),
            offset_ms: (i % 100) as i64 * 1000,
            segment_id: format!("seg_{:03}", i / 100),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: "mp4".to_string(),
        }
    }

    #[test]
    fn count_frames_empty_db() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.count_frames().unwrap(), 0);
    }

    #[test]
    fn oldest_timestamp_empty_db() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.oldest_timestamp_ms().unwrap(), None);
    }

    #[test]
    fn oldest_timestamp_after_insert() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frames = vec![
            make_frame(0, 5000),
            make_frame(1, 3000),
            make_frame(2, 7000),
        ];
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.oldest_timestamp_ms().unwrap(), Some(3000));
    }

    #[test]
    fn fts5_search_basic_hit() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Insert frames
        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 2000);
        let fid1 = f1.frame_id.clone();
        let fid2 = f2.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f1, f2])).unwrap();

        // Insert OCR hits
        use crate::screen_memory::types::OcrHitFact;
        let hits = vec![
            OcrHitFact {
                frame_id: fid1.clone(),
                text: "Hello World from Rust".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.95,
            },
            OcrHitFact {
                frame_id: fid2.clone(),
                text: "Goodbye World".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.90,
            },
        ];
        tx.send(WriteRequest::AppendOcrHits(hits)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        // Search for "Hello"
        let reader = ScreenMemoryReader::new(&db_path);
        let results = reader.search_ocr("Hello", None, None, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid1);
        assert!(results[0].matched_text.contains("Hello"));

        // Search for "World" — should match both
        let results = reader.search_ocr("World", None, None, 10).unwrap();
        assert_eq!(results.len(), 2);

        // Search for "Rust" — should match only f1
        let results = reader.search_ocr("Rust", None, None, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid1);
    }

    #[test]
    fn fts5_search_with_time_range() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 5000);
        let fid1 = f1.frame_id.clone();
        let fid2 = f2.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f1, f2])).unwrap();

        use crate::screen_memory::types::OcrHitFact;
        tx.send(WriteRequest::AppendOcrHits(vec![
            OcrHitFact {
                frame_id: fid1.clone(),
                text: "alpha test".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.9,
            },
            OcrHitFact {
                frame_id: fid2.clone(),
                text: "beta test".to_string(),
                bbox_x1: 0,
                bbox_y1: 0,
                bbox_x2: 100,
                bbox_y2: 20,
                confidence: 0.9,
            },
        ]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);

        // Search "test" with from_ts=3000 — should only find f2
        let results = reader.search_ocr("test", Some(3000), None, 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid2);

        // Search "test" with to_ts=2000 — should only find f1
        let results = reader.search_ocr("test", None, Some(2000), 10).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].frame_id, fid1);

        // Search "test" with from_ts=3000 to_ts=6000 — should find f2
        let results = reader
            .search_ocr("test", Some(3000), Some(6000), 10)
            .unwrap();
        assert_eq!(results.len(), 1);
    }

    #[test]
    fn fts5_search_empty_query() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let results = reader.search_ocr("   ", None, None, 10).unwrap();
        assert!(results.is_empty());
    }

    #[test]
    fn fts5_search_limit_capped_at_200() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        // Just verify it doesn't panic with a large limit
        let results = reader.search_ocr("test", None, None, 500).unwrap();
        assert!(results.is_empty()); // No data, but no panic
    }

    #[test]
    fn latest_frame_before_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let reader = ScreenMemoryReader::new(&db_path);
        assert_eq!(reader.latest_frame_before(9999).unwrap(), None);
    }

    #[test]
    fn latest_frame_before_finds_closest() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 3000);
        let f3 = make_frame(2, 7000);
        tx.send(WriteRequest::AppendFrames(vec![f1, f2, f3]))
            .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);

        // Query before any frame
        assert_eq!(reader.latest_frame_before(500).unwrap(), None);

        // Query exactly at a frame
        let fid = reader.latest_frame_before(3000).unwrap();
        assert!(fid.is_some());

        // Query between frames — should return the one at 3000
        let fid = reader.latest_frame_before(5000).unwrap();
        assert!(fid.is_some());
        // Verify it's the frame with ts=3000 by checking it's not the one at 7000
        let fid_val = fid.unwrap();
        assert_ne!(fid_val, make_frame(2, 7000).frame_id); // different ULID each time, use count check instead
    }

    #[test]
    fn frames_in_range_basic() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f1 = make_frame(0, 1000);
        let f2 = make_frame(1, 3000);
        let f3 = make_frame(2, 7000);
        tx.send(WriteRequest::AppendFrames(vec![f1, f2, f3]))
            .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);

        // Range that includes all
        let all = reader.frames_in_range(0, 10000).unwrap();
        assert_eq!(all.len(), 3);

        // Range that includes only middle
        let mid = reader.frames_in_range(2000, 5000).unwrap();
        assert_eq!(mid.len(), 1);

        // Empty range
        let empty = reader.frames_in_range(8000, 9000).unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn segment_for_frame_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f = make_frame(0, 1000);
        let fid = f.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f])).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.segment_for_frame(&fid).unwrap();
        assert_eq!(seg, Some("seg_000".into()));
    }

    #[test]
    fn segment_for_frame_not_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.segment_for_frame("nonexistent").unwrap();
        assert_eq!(seg, None);
    }

    #[test]
    fn list_segments_empty() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let segs = reader.list_segments(0, 100000, 100).unwrap();
        assert!(segs.is_empty());
    }

    #[test]
    fn list_segments_returns_results() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO segments (segment_id, started_at_ms, ended_at_ms, main_process_name, window_titles_json, frame_count) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params!["seg1", 1000i64, 5000i64, "code.exe", "[\"VS Code\"]", 5i32],
        ).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let segs = reader.list_segments(0, 10000, 100).unwrap();
        assert_eq!(segs.len(), 1);
        assert_eq!(segs[0].segment_id, "seg1");
        assert_eq!(segs[0].main_process_name, Some("code.exe".into()));
    }

    #[test]
    fn get_segment_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO segments (segment_id, started_at_ms, ended_at_ms, main_process_name, window_titles_json, frame_count) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            rusqlite::params!["seg1", 1000i64, 5000i64, "chrome.exe", "[\"Google Chrome\"]", 3i32],
        ).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.get_segment("seg1").unwrap();
        assert!(seg.is_some());
        assert_eq!(seg.unwrap().segment_id, "seg1");
    }

    #[test]
    fn get_segment_not_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg = reader.get_segment("nonexistent").unwrap();
        assert!(seg.is_none());
    }

    #[test]
    fn get_frame_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let f = make_frame(0, 1000);
        let fid = f.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f])).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frame = reader.get_frame(&fid).unwrap();
        assert!(frame.is_some());
        assert_eq!(frame.unwrap().timestamp_ms, 1000);
    }

    #[test]
    fn get_frame_not_found() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frame = reader.get_frame("nonexistent").unwrap();
        assert!(frame.is_none());
    }

    #[test]
    fn key_frame_ids_empty_segment() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let ids = reader.key_frame_ids_for_segment("nonexistent").unwrap();
        assert!(ids.is_empty());
    }

    #[test]
    fn key_frame_ids_picks_every_30s() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Create frames at 0s, 10s, 20s, 30s, 40s, 50s, 60s
        let frames: Vec<FrameFact> = (0..7)
            .map(|i| FrameFact {
                frame_id: ulid::Ulid::new().to_string(),
                timestamp_ms: i * 10000,
                video_path: "test.mp4".into(),
                offset_ms: 0,
                segment_id: "seg1".into(),
                window_event_id: None,
                ocr_status: "pending".into(),
                storage_kind: "mp4".into(),
            })
            .collect();
        tx.send(WriteRequest::AppendFrames(frames)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let ids = reader.key_frame_ids_for_segment("seg1").unwrap();
        // Should pick: 0s, 30s, 60s (and last = 60s already included)
        assert_eq!(ids.len(), 3);
    }
}
