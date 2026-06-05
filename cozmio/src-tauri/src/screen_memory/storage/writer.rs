//! Single-writer SQLite writer with mpsc channel and periodic flush.

use rusqlite::Connection;
use std::path::Path;
use std::sync::mpsc;

use crate::screen_memory::types::{
    FrameFact, OcrHitFact, SegmentFact, UrlVisitFact, WindowEventFact,
};

/// A write request sent through the mpsc channel.
pub enum WriteRequest {
    AppendFrames(Vec<FrameFact>),
    AppendOcrHits(Vec<OcrHitFact>),
    AppendWindowEvents(Vec<WindowEventFact>),
    UpsertSegment(SegmentFact),
    AppendUrlVisits(Vec<UrlVisitFact>),
}

/// Create a new mpsc channel pair for write requests.
pub fn create_writer_channel() -> (mpsc::Sender<WriteRequest>, mpsc::Receiver<WriteRequest>) {
    mpsc::channel()
}

/// Single-writer that owns the SQLite connection and drains write requests
/// from an mpsc receiver via periodic `flush_pending` calls.
pub struct ScreenMemoryWriter {
    conn: Connection,
    rx: mpsc::Receiver<WriteRequest>,
}

impl ScreenMemoryWriter {
    /// Open the database at `db_path` in WAL mode and attach the receiver.
    pub fn new(db_path: &Path, rx: mpsc::Receiver<WriteRequest>) -> rusqlite::Result<Self> {
        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Ok(Self { conn, rx })
    }

    /// Drain all pending write requests in a single transaction.
    /// Returns the number of rows affected. If no requests are pending, returns 0.
    pub fn flush_pending(&mut self) -> rusqlite::Result<usize> {
        // Collect all pending requests without holding a transaction lock
        // during the channel drain (avoids holding tx open too long if
        // producers are slow).
        let mut requests: Vec<WriteRequest> = Vec::new();
        while let Ok(req) = self.rx.try_recv() {
            requests.push(req);
        }

        if requests.is_empty() {
            return Ok(0);
        }

        let tx = self.conn.transaction()?;

        // Per-table counters for Phase 1 diagnostics (specs/§2 OCR-chain
        // visibility). External return type stays `usize` total count so
        // call-sites are unaffected.
        let mut frames_n = 0usize;
        let mut ocr_hits_n = 0usize;
        let mut window_events_n = 0usize;
        let mut segments_n = 0usize;
        let mut url_visits_n = 0usize;

        for req in requests {
            match req {
                WriteRequest::AppendFrames(frames) => {
                    for f in &frames {
                        tx.execute(
                            "INSERT OR REPLACE INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id, ocr_status, storage_kind) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                            rusqlite::params![f.frame_id, f.timestamp_ms, f.video_path, f.offset_ms, f.segment_id, f.window_event_id, f.ocr_status, f.storage_kind],
                        )?;
                    }
                    frames_n += frames.len();
                }
                WriteRequest::AppendOcrHits(hits) => {
                    for h in &hits {
                        tx.execute(
                            "INSERT INTO ocr_text (text, frame_id, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                            rusqlite::params![h.text, h.frame_id, h.bbox_x1, h.bbox_y1, h.bbox_x2, h.bbox_y2, h.confidence],
                        )?;
                        let source_rowid = tx.last_insert_rowid();
                        tx.execute(
                            "INSERT OR REPLACE INTO ocr_lines \
                             (source_rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence) \
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                            rusqlite::params![
                                source_rowid,
                                h.frame_id,
                                h.text,
                                h.bbox_x1,
                                h.bbox_y1,
                                h.bbox_x2,
                                h.bbox_y2,
                                h.confidence
                            ],
                        )?;
                    }
                    ocr_hits_n += hits.len();
                }
                WriteRequest::AppendWindowEvents(events) => {
                    for e in &events {
                        tx.execute(
                            "INSERT OR IGNORE INTO window_events (event_id, timestamp_ms, trigger_reason, window_title, process_name, pid, cwd, nearest_frame_id) VALUES (?1,?2,?3,?4,?5,?6,?7,?8)",
                            rusqlite::params![e.event_id, e.timestamp_ms, e.trigger_reason, e.window_title, e.process_name, e.pid, e.cwd, e.nearest_frame_id],
                        )?;
                    }
                    window_events_n += events.len();
                }
                WriteRequest::UpsertSegment(seg) => {
                    tx.execute(
                        "INSERT OR REPLACE INTO segments (segment_id, started_at_ms, ended_at_ms, main_process_name, window_titles_json, frame_count) VALUES (?1,?2,?3,?4,?5,?6)",
                        rusqlite::params![seg.segment_id, seg.started_at_ms, seg.ended_at_ms, seg.main_process_name, seg.window_titles_json, seg.frame_count],
                    )?;
                    segments_n += 1;
                }
                WriteRequest::AppendUrlVisits(visits) => {
                    // NOT WIRED IN v1 — see types::UrlVisitFact doc comment.
                    // Path retained so a future browser-UIA / screenpipe-URL
                    // producer can light up without schema migration.
                    // mainline-wiring-anchor §3.4 WIRE-06.
                    for v in &visits {
                        tx.execute(
                            "INSERT OR IGNORE INTO url_visits (visit_id, timestamp_ms, url, nearest_frame_id) VALUES (?1,?2,?3,?4)",
                            rusqlite::params![v.visit_id, v.timestamp_ms, v.url, v.nearest_frame_id],
                        )?;
                    }
                    url_visits_n += visits.len();
                }
            }
        }

        tx.commit()?;

        let total = frames_n + ocr_hits_n + window_events_n + segments_n + url_visits_n;
        log::info!(
            "[ScreenMemoryWriter] flushed frames={} ocr_hits={} window_events={} segments={} url_visits={}",
            frames_n,
            ocr_hits_n,
            window_events_n,
            segments_n,
            url_visits_n
        );
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::super::reader::ScreenMemoryReader;
    use super::super::schema::ensure_schema;
    use super::*;
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_writer.db")
    }

    fn make_frame(i: usize) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: 1000 + i as i64,
            video_path: format!("videos/seg_{:03}.mp4", i / 100),
            offset_ms: (i % 100) as i64 * 1000,
            segment_id: format!("seg_{:03}", i / 100),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: "mp4".to_string(),
        }
    }

    #[test]
    fn insert_1000_frames_and_count() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Send 1000 frames in batches of 100
        for batch_start in (0..1000).step_by(100) {
            let batch: Vec<FrameFact> = (batch_start..batch_start + 100).map(make_frame).collect();
            tx.send(WriteRequest::AppendFrames(batch)).unwrap();
        }
        drop(tx); // Close the sender

        let flushed = writer.flush_pending().unwrap();
        assert_eq!(flushed, 1000);

        // Read back via reader
        let reader = ScreenMemoryReader::new(&db_path);
        let count = reader.count_frames().unwrap();
        assert_eq!(count, 1000);
    }

    #[test]
    fn flush_empty_is_noop() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        drop(tx);
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let flushed = writer.flush_pending().unwrap();
        assert_eq!(flushed, 0);
    }

    #[test]
    fn insert_window_events() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let events = vec![WindowEventFact {
            event_id: ulid::Ulid::new().to_string(),
            timestamp_ms: 5000,
            trigger_reason: "focus_change".to_string(),
            window_title: Some("My Document".to_string()),
            process_name: Some("code.exe".to_string()),
            pid: Some(1234),
            cwd: Some("/home/user/project".to_string()),
            nearest_frame_id: None,
        }];
        tx.send(WriteRequest::AppendWindowEvents(events)).unwrap();
        drop(tx);

        let count = writer.flush_pending().unwrap();
        assert_eq!(count, 1);

        // Verify row exists
        let conn = Connection::open(&db_path).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM window_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
    }

    #[test]
    fn upsert_segment() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let seg = SegmentFact {
            segment_id: "seg_001".to_string(),
            started_at_ms: 1000,
            ended_at_ms: 5000,
            main_process_name: Some("code.exe".to_string()),
            window_titles_json: r#"["My Doc"]"#.to_string(),
            frame_count: 4,
        };
        tx.send(WriteRequest::UpsertSegment(seg.clone())).unwrap();

        // Upsert with updated frame_count
        let mut seg2 = seg.clone();
        seg2.frame_count = 5;
        tx.send(WriteRequest::UpsertSegment(seg2)).unwrap();
        drop(tx);

        writer.flush_pending().unwrap();

        let conn = Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "upsert should keep one row");

        let fc: i32 = conn
            .query_row(
                "SELECT frame_count FROM segments WHERE segment_id = 'seg_001'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fc, 5, "upsert should update frame_count");
    }

    #[test]
    fn insert_ocr_hits() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frame = make_frame(0);
        let fid = frame.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![frame])).unwrap();

        let hits = vec![
            OcrHitFact {
                frame_id: fid.clone(),
                text: "Hello World".to_string(),
                bbox_x1: 10,
                bbox_y1: 20,
                bbox_x2: 200,
                bbox_y2: 50,
                confidence: 0.95,
            },
            OcrHitFact {
                frame_id: fid.clone(),
                text: "Test Document".to_string(),
                bbox_x1: 10,
                bbox_y1: 60,
                bbox_x2: 300,
                bbox_y2: 90,
                confidence: 0.88,
            },
        ];
        tx.send(WriteRequest::AppendOcrHits(hits)).unwrap();
        drop(tx);

        writer.flush_pending().unwrap();

        // Verify FTS5 table has rows
        let conn = Connection::open(&db_path).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM ocr_text", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2);
    }

    #[test]
    fn concurrent_read_while_writing() {
        use std::thread;

        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // Write 500 frames first
        let batch: Vec<FrameFact> = (0..500).map(make_frame).collect();
        tx.send(WriteRequest::AppendFrames(batch)).unwrap();
        writer.flush_pending().unwrap();

        // Now spawn a reader thread while we write more
        let db_path_clone = db_path.clone();
        let reader_handle = thread::spawn(move || {
            let reader = ScreenMemoryReader::new(&db_path_clone);
            // Read count -- should see at least 500
            let count = reader.count_frames().unwrap();
            assert!(
                count >= 500,
                "reader should see at least 500 frames, got {count}"
            );
            count
        });

        // Write 500 more in the main thread
        let batch2: Vec<FrameFact> = (500..1000).map(make_frame).collect();
        tx.send(WriteRequest::AppendFrames(batch2)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader_count = reader_handle.join().unwrap();
        // Reader may have seen 500 or 1000 depending on timing -- both are valid
        assert!(reader_count >= 500);
    }
}
