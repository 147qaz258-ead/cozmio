//! Per-query readonly SQLite reader.

use std::path::Path;
use rusqlite::Connection;
use crate::screen_memory::types::OcrHitFact;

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
            from_clause = if from_ts.is_some() { "AND f.timestamp_ms >= ?2" } else { "" },
            to_clause = if to_ts.is_some() { "AND f.timestamp_ms <= ?3" } else { "" },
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

        let param_refs: Vec<&dyn rusqlite::types::ToSql> = params.iter().map(|p| p.as_ref()).collect();

        let rows = stmt.query_map(param_refs.as_slice(), |row| {
            Ok(OcrSearchHit {
                frame_id: row.get(0)?,
                segment_id: row.get(1)?,
                timestamp_ms: row.get(2)?,
                matched_text: row.get(3)?,
                bbox: [
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                ],
                confidence: row.get(8)?,
            })
        })?;

        let mut results = Vec::new();
        for row in rows {
            results.push(row?);
        }
        Ok(results)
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::schema::ensure_schema;
    use super::super::writer::{ScreenMemoryWriter, create_writer_channel, WriteRequest};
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
                bbox_x1: 0, bbox_y1: 0, bbox_x2: 100, bbox_y2: 20,
                confidence: 0.95,
            },
            OcrHitFact {
                frame_id: fid2.clone(),
                text: "Goodbye World".to_string(),
                bbox_x1: 0, bbox_y1: 0, bbox_x2: 100, bbox_y2: 20,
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
                bbox_x1: 0, bbox_y1: 0, bbox_x2: 100, bbox_y2: 20,
                confidence: 0.9,
            },
            OcrHitFact {
                frame_id: fid2.clone(),
                text: "beta test".to_string(),
                bbox_x1: 0, bbox_y1: 0, bbox_x2: 100, bbox_y2: 20,
                confidence: 0.9,
            },
        ])).unwrap();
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
        let results = reader.search_ocr("test", Some(3000), Some(6000), 10).unwrap();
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
}
