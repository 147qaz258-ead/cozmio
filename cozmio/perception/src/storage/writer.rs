//! Single-writer SQLite writer with mpsc channel and periodic flush.

use rusqlite::Connection;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use crate::activity_aggregator;
use crate::types::{FrameFact, OcrHitFact, SegmentFact, UrlVisitFact, WindowEventFact};
use cozmio_core::errors::recorder::ErrorEntry;

/// A write request sent through the mpsc channel.
pub enum WriteRequest {
    AppendFrames(Vec<FrameFact>),
    AppendOcrHits(Vec<OcrHitFact>),
    /// Atomic frames + OCR hits: both are committed in the same transaction,
    /// eliminating the race where `AppendFrames(done)` flushes before
    /// `AppendOcrHits` and world_projector reads a done frame with no
    /// ocr_lines.
    AppendFramesWithOcr {
        frames: Vec<FrameFact>,
        ocr_hits: Vec<OcrHitFact>,
    },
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
    /// Parent directory of screen_memory.db, used for error_recorder on
    /// aggregation failures. Derived from db_path in `new()`.
    screen_memory_dir: PathBuf,
}

impl ScreenMemoryWriter {
    /// Open the database at `db_path` in WAL mode and attach the receiver.
    pub fn new(db_path: &Path, rx: mpsc::Receiver<WriteRequest>) -> rusqlite::Result<Self> {
        let conn = Connection::open(db_path)?;
        conn.pragma_update(None, "journal_mode", "WAL")?;
        let screen_memory_dir = db_path
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| db_path.to_path_buf());
        Ok(Self {
            conn,
            rx,
            screen_memory_dir,
        })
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

        // RP-1-2: Collect aggregation metadata from AppendFramesWithOcr
        // requests. After the transaction commits, we call
        // aggregate_window_activity for each frame that has a window_event_id.
        // Aggregation is best-effort and outside the transaction.
        let mut aggregation_jobs: Vec<AggregationJob> = Vec::new();

        for req in requests {
            match req {
                WriteRequest::AppendFrames(frames) => {
                    for f in &frames {
                        tx.execute(
                            "INSERT OR REPLACE INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id, ocr_status, storage_kind, ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                            rusqlite::params![f.frame_id, f.timestamp_ms, f.video_path, f.offset_ms, f.segment_id, f.window_event_id, f.ocr_status, f.storage_kind, f.ocr_inherited_from_frame_id, f.ocr_rect_x, f.ocr_rect_y, f.ocr_rect_w, f.ocr_rect_h, f.ocr_rect_reason],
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
                             (source_rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence, source) \
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                            rusqlite::params![
                                source_rowid,
                                h.frame_id,
                                h.text,
                                h.bbox_x1,
                                h.bbox_y1,
                                h.bbox_x2,
                                h.bbox_y2,
                                h.confidence,
                                h.source
                            ],
                        )?;
                    }
                    ocr_hits_n += hits.len();
                }
                WriteRequest::AppendFramesWithOcr { frames, ocr_hits } => {
                    // Frames first (so frame rows exist for FK / JOIN),
                    // then OCR hits — all in the same transaction.
                    for f in &frames {
                        tx.execute(
                            "INSERT OR REPLACE INTO frames (frame_id, timestamp_ms, video_path, offset_ms, segment_id, window_event_id, ocr_status, storage_kind, ocr_inherited_from_frame_id, ocr_rect_x, ocr_rect_y, ocr_rect_w, ocr_rect_h, ocr_rect_reason) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",
                            rusqlite::params![f.frame_id, f.timestamp_ms, f.video_path, f.offset_ms, f.segment_id, f.window_event_id, f.ocr_status, f.storage_kind, f.ocr_inherited_from_frame_id, f.ocr_rect_x, f.ocr_rect_y, f.ocr_rect_w, f.ocr_rect_h, f.ocr_rect_reason],
                        )?;
                    }
                    frames_n += frames.len();

                    // Build OCR summary per frame_id for aggregation.
                    let mut ocr_summary_by_frame: std::collections::HashMap<String, String> =
                        std::collections::HashMap::new();
                    for h in &ocr_hits {
                        ocr_summary_by_frame
                            .entry(h.frame_id.clone())
                            .or_default()
                            .push_str(&format!("{} ", h.text));
                    }
                    // Trim trailing space from each summary.
                    for v in ocr_summary_by_frame.values_mut() {
                        let trimmed = v.trim_end().to_string();
                        *v = trimmed;
                    }

                    for h in &ocr_hits {
                        tx.execute(
                            "INSERT INTO ocr_text (text, frame_id, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                            rusqlite::params![h.text, h.frame_id, h.bbox_x1, h.bbox_y1, h.bbox_x2, h.bbox_y2, h.confidence],
                        )?;
                        let source_rowid = tx.last_insert_rowid();
                        tx.execute(
                            "INSERT OR REPLACE INTO ocr_lines \
                             (source_rowid, frame_id, text, bbox_x1, bbox_y1, bbox_x2, bbox_y2, confidence, source) \
                             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                            rusqlite::params![
                                source_rowid,
                                h.frame_id,
                                h.text,
                                h.bbox_x1,
                                h.bbox_y1,
                                h.bbox_x2,
                                h.bbox_y2,
                                h.confidence,
                                h.source
                            ],
                        )?;
                    }
                    ocr_hits_n += ocr_hits.len();

                    // RP-1-2: Collect aggregation metadata for post-commit.
                    for f in &frames {
                        if f.window_event_id.is_some() {
                            aggregation_jobs.push(AggregationJob {
                                frame_id: f.frame_id.clone(),
                                timestamp_ms: f.timestamp_ms,
                                window_event_id: f.window_event_id.clone(),
                                ocr_summary: ocr_summary_by_frame
                                    .get(&f.frame_id)
                                    .cloned()
                                    .unwrap_or_default(),
                            });
                        }
                    }
                }
                WriteRequest::AppendWindowEvents(events) => {
                    for e in &events {
                        tx.execute(
                            "INSERT OR IGNORE INTO window_events (event_id, timestamp_ms, trigger_reason, window_title, process_name, pid, cwd, nearest_frame_id, screen_rect_x, screen_rect_y, screen_rect_w, screen_rect_h) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
                            rusqlite::params![e.event_id, e.timestamp_ms, e.trigger_reason, e.window_title, e.process_name, e.pid, e.cwd, e.nearest_frame_id, e.screen_rect_x, e.screen_rect_y, e.screen_rect_w, e.screen_rect_h],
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

        // RP-1-2: Post-commit window activity aggregation (best-effort).
        // Aggregation runs outside the transaction so a failure does not
        // affect the frame/OCR write that already committed.
        if !aggregation_jobs.is_empty() {
            self.run_aggregation_jobs(&aggregation_jobs);
        }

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

    /// RP-1-2: Run window activity aggregation for frames that were just
    /// committed with AppendFramesWithOcr.
    ///
    /// For each frame with a `window_event_id`, look up the window_title and
    /// process_name from the window_events table, then call
    /// `aggregate_window_activity`. This is best-effort: failures are recorded
    /// to the error_recorder but do not affect the committed frame data.
    fn run_aggregation_jobs(&self, jobs: &[AggregationJob]) {
        for job in jobs {
            let Some(ref event_id) = job.window_event_id else {
                continue;
            };

            // Look up window_title and process_name from window_events.
            let result: rusqlite::Result<Option<(String, Option<String>)>> = self.conn.query_row(
                "SELECT COALESCE(window_title, ''), process_name \
                 FROM window_events WHERE event_id = ?1",
                [event_id],
                |row| {
                    let title: String = row.get(0)?;
                    let process: Option<String> = row.get(1)?;
                    if title.is_empty() {
                        Ok(None)
                    } else {
                        Ok(Some((title, process)))
                    }
                },
            );

            let (window_title, process_name) = match result {
                Ok(Some((t, p))) => (t, p),
                Ok(None) => {
                    // No window_title — skip aggregation, not an error.
                    continue;
                }
                Err(rusqlite::Error::QueryReturnedNoRows) => {
                    // window_event_id references a row that doesn't exist yet
                    // (race with AppendWindowEvents). Skip silently.
                    continue;
                }
                Err(e) => {
                    log::warn!(
                        "[ScreenMemoryWriter] aggregation lookup failed for event {}: {}",
                        event_id,
                        e
                    );
                    self.record_aggregation_failure(
                        &job.frame_id,
                        &format!("window_event lookup failed: {e}"),
                    );
                    continue;
                }
            };

            // Convert timestamp_ms to ISO 8601 for the aggregator.
            let timestamp = match ms_to_iso8601(job.timestamp_ms) {
                Ok(ts) => ts,
                Err(e) => {
                    log::warn!(
                        "[ScreenMemoryWriter] timestamp conversion failed for frame {}: {}",
                        job.frame_id,
                        e
                    );
                    self.record_aggregation_failure(
                        &job.frame_id,
                        &format!("timestamp conversion failed: {e}"),
                    );
                    continue;
                }
            };

            match activity_aggregator::aggregate_window_activity(
                &self.conn,
                &window_title,
                process_name.as_deref(),
                &job.ocr_summary,
                &timestamp,
            ) {
                Ok(()) => {
                    log::debug!(
                        "[ScreenMemoryWriter] aggregated window activity for frame {} (title={})",
                        job.frame_id,
                        window_title
                    );
                }
                Err(e) => {
                    log::warn!(
                        "[ScreenMemoryWriter] aggregate_window_activity failed for frame {}: {}",
                        job.frame_id,
                        e
                    );
                    self.record_aggregation_failure(
                        &job.frame_id,
                        &format!("aggregation failed: {e}"),
                    );
                }
            }
        }
    }

    /// Record an aggregation failure to errors/capture/aggregation_failure.jsonl.
    fn record_aggregation_failure(&self, frame_id: &str, message: &str) {
        cozmio_core::errors::recorder::record_error(
            &self.screen_memory_dir,
            "capture",
            "aggregation_failure",
            ErrorEntry {
                timestamp: cozmio_core::errors::recorder::now_iso8601(),
                module: "capture".to_string(),
                error_type: "aggregation_failure".to_string(),
                severity: "warn".to_string(),
                payload: serde_json::json!({
                    "frame_id": frame_id,
                    "message": message,
                }),
            },
        );
    }
}

/// RP-1-2: Metadata collected during AppendFramesWithOcr processing,
/// used for post-commit window activity aggregation.
struct AggregationJob {
    frame_id: String,
    timestamp_ms: i64,
    window_event_id: Option<String>,
    ocr_summary: String,
}

/// Convert epoch milliseconds to ISO 8601 / RFC 3339 string.
fn ms_to_iso8601(timestamp_ms: i64) -> Result<String, String> {
    use chrono::TimeZone;
    let secs = timestamp_ms / 1000;
    let nsecs = ((timestamp_ms % 1000).unsigned_abs() as u32) * 1_000_000;
    chrono::Utc
        .timestamp_opt(secs, nsecs)
        .single()
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
        .ok_or_else(|| format!("timestamp out of range: {timestamp_ms}"))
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
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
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
            screen_rect_x: None,
            screen_rect_y: None,
            screen_rect_w: None,
            screen_rect_h: None,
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
                source: "paddle".to_string(),
            },
            OcrHitFact {
                frame_id: fid.clone(),
                text: "Test Document".to_string(),
                bbox_x1: 10,
                bbox_y1: 60,
                bbox_x2: 300,
                bbox_y2: 90,
                confidence: 0.88,
                source: "paddle".to_string(),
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

    /// RP-1-2: Verify that AppendFramesWithOcr triggers window activity
    /// aggregation after the transaction commits.
    #[test]
    fn append_frames_with_ocr_triggers_aggregation() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        // First insert a window event that the frame will reference.
        let event_id = ulid::Ulid::new().to_string();
        let events = vec![WindowEventFact {
            event_id: event_id.clone(),
            timestamp_ms: 5000,
            trigger_reason: "focus_change".to_string(),
            window_title: Some("VS Code".to_string()),
            process_name: Some("code.exe".to_string()),
            pid: Some(1234),
            cwd: None,
            nearest_frame_id: None,
            screen_rect_x: Some(0),
            screen_rect_y: Some(0),
            screen_rect_w: Some(1920),
            screen_rect_h: Some(1080),
        }];
        tx.send(WriteRequest::AppendWindowEvents(events)).unwrap();
        writer.flush_pending().unwrap();

        // Now send AppendFramesWithOcr referencing that window event.
        let frame_id = ulid::Ulid::new().to_string();
        // Use a fixed epoch ms that converts to a known ISO 8601.
        // 2026-06-24T10:00:00Z = 1782362400000 ms (approximate; we just need
        // a valid timestamp for the aggregator).
        let ts_ms = 1782362400_000i64;
        let frame = FrameFact {
            frame_id: frame_id.clone(),
            timestamp_ms: ts_ms,
            video_path: "videos/seg_000.mp4".to_string(),
            offset_ms: 0,
            segment_id: "seg_000".to_string(),
            window_event_id: Some(event_id),
            ocr_status: "done".to_string(),
            storage_kind: "mp4".to_string(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        };
        let hits = vec![OcrHitFact {
            frame_id: frame_id.clone(),
            text: "fn main()".to_string(),
            bbox_x1: 10,
            bbox_y1: 20,
            bbox_x2: 200,
            bbox_y2: 50,
            confidence: 0.95,
            source: "uia".to_string(),
        }];
        tx.send(WriteRequest::AppendFramesWithOcr {
            frames: vec![frame],
            ocr_hits: hits,
        })
        .unwrap();
        drop(tx);

        writer.flush_pending().unwrap();

        // Verify window_activities was populated by the aggregation.
        let conn = Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM window_activities", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            count, 1,
            "aggregation should insert one window_activity row"
        );

        let title: String = conn
            .query_row("SELECT window_title FROM window_activities", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(title, "VS Code");

        let ocr_summary: String = conn
            .query_row("SELECT ocr_summary FROM window_activities", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!(
            ocr_summary.contains("fn main()"),
            "ocr_summary should contain OCR text, got: {ocr_summary}"
        );
    }

    /// RP-1-2: Frames without window_event_id should not trigger aggregation.
    #[test]
    fn append_frames_with_ocr_no_event_skips_aggregation() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let frame_id = ulid::Ulid::new().to_string();
        let frame = FrameFact {
            frame_id: frame_id.clone(),
            timestamp_ms: 1000,
            video_path: "videos/seg_000.mp4".to_string(),
            offset_ms: 0,
            segment_id: "seg_000".to_string(),
            window_event_id: None, // no window event
            ocr_status: "done".to_string(),
            storage_kind: "mp4".to_string(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        };
        let hits = vec![OcrHitFact {
            frame_id: frame_id.clone(),
            text: "some text".to_string(),
            bbox_x1: 10,
            bbox_y1: 20,
            bbox_x2: 200,
            bbox_y2: 50,
            confidence: 0.9,
            source: "uia".to_string(),
        }];
        tx.send(WriteRequest::AppendFramesWithOcr {
            frames: vec![frame],
            ocr_hits: hits,
        })
        .unwrap();
        drop(tx);

        writer.flush_pending().unwrap();

        // No window_activities should be created.
        let conn = Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM window_activities", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "no aggregation when no window_event_id");
    }

    #[test]
    fn ms_to_iso8601_converts_valid_timestamp() {
        // 2026-06-24T10:00:00Z in epoch ms.
        let ts = chrono::DateTime::parse_from_rfc3339("2026-06-24T10:00:00Z")
            .unwrap()
            .timestamp_millis();
        let result = ms_to_iso8601(ts).unwrap();
        // The result should be a valid RFC 3339 string ending in Z.
        assert!(result.ends_with('Z'), "result should end with Z: {result}");
        // Round-trip: parse it back and compare.
        let parsed = chrono::DateTime::parse_from_rfc3339(&result).unwrap();
        assert_eq!(parsed.timestamp_millis() / 1000, ts / 1000);
    }
}
