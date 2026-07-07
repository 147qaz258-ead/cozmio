//! Builds time segments from frames based on mechanical rules.
//!
//! Segment boundary rules (STRICTLY mechanical, no semantic rules):
//! - process_name change triggers a new segment
//! - Time gap > 60 seconds triggers a new segment
//! - window_title changes do NOT trigger a segment split (only update titles list)
//!
//! main_process_name = process with the most frames in the segment.
//! On tie, the process that appeared earliest wins.

use std::collections::HashMap;
use std::sync::mpsc;
use ulid::Ulid;

use crate::storage::writer::WriteRequest;
use crate::types::{FrameFact, SegmentFact};

/// Maximum gap in milliseconds before a new segment is started.
const MAX_GAP_MS: i64 = 60_000;

/// Tracks an in-progress segment that has not yet been finalized.
struct ActiveSegment {
    segment_id: String,
    started_at_ms: i64,
    main_process_name: Option<String>,
    window_titles: Vec<String>,
    frame_count: i32,
    last_frame_ts: i64,
    /// Map of process_name -> frame count for determining main_process_name.
    process_frame_counts: HashMap<String, i32>,
    /// Map of process_name -> first frame index (for tie-breaking).
    process_first_seen: HashMap<String, i32>,
}

/// Builds segments from a stream of frames.
pub struct SegmentBuilder {
    writer_tx: mpsc::Sender<WriteRequest>,
    current_segment: Option<ActiveSegment>,
}

impl SegmentBuilder {
    pub fn new(writer_tx: mpsc::Sender<WriteRequest>) -> Self {
        Self {
            writer_tx,
            current_segment: None,
        }
    }

    /// Feed a frame into the segment builder.
    /// May trigger segment rotation if the process_name changed or gap > 60s.
    pub fn feed_frame(
        &mut self,
        frame: &FrameFact,
        process_name: Option<&str>,
        window_title: Option<&str>,
    ) {
        let should_rotate = if let Some(ref seg) = self.current_segment {
            let process_changed = match (process_name, &seg.main_process_name) {
                (Some(new), Some(old)) => new != old,
                (None, None) => false,
                _ => true,
            };
            let gap = frame.timestamp_ms - seg.last_frame_ts > MAX_GAP_MS;
            process_changed || gap
        } else {
            false
        };

        if should_rotate {
            self.finalize_current_segment();
        }

        // Start a new segment if needed
        if self.current_segment.is_none() {
            self.current_segment = Some(ActiveSegment {
                segment_id: Ulid::new().to_string(),
                started_at_ms: frame.timestamp_ms,
                main_process_name: process_name.map(|s| s.to_string()),
                window_titles: Vec::new(),
                frame_count: 0,
                last_frame_ts: frame.timestamp_ms,
                process_frame_counts: HashMap::new(),
                process_first_seen: HashMap::new(),
            });
        }

        let seg = self.current_segment.as_mut().unwrap();
        seg.frame_count += 1;
        seg.last_frame_ts = frame.timestamp_ms;

        // Track process counts and first-seen for tie-breaking
        if let Some(proc) = process_name {
            let entry = seg
                .process_frame_counts
                .entry(proc.to_string())
                .or_insert(0);
            *entry += 1;

            seg.process_first_seen
                .entry(proc.to_string())
                .or_insert(seg.frame_count);

            // Update main_process_name: most frames, tie-break by earliest
            let best = seg
                .process_frame_counts
                .iter()
                .max_by(|(name_a, count_a), (name_b, count_b)| {
                    count_a.cmp(count_b).then_with(|| {
                        let first_a = seg
                            .process_first_seen
                            .get(name_a.as_str())
                            .unwrap_or(&i32::MAX);
                        let first_b = seg
                            .process_first_seen
                            .get(name_b.as_str())
                            .unwrap_or(&i32::MAX);
                        // Earlier first-seen wins (lower index)
                        first_b.cmp(first_a)
                    })
                })
                .map(|(name, _)| name.clone());
            seg.main_process_name = best;
        }

        // Track window titles (no dedup trigger, just collect)
        if let Some(title) = window_title {
            if !title.is_empty() && !seg.window_titles.contains(&title.to_string()) {
                seg.window_titles.push(title.to_string());
            }
        }
    }

    /// Finalize the current segment by sending it to the writer channel.
    fn finalize_current_segment(&mut self) {
        if let Some(seg) = self.current_segment.take() {
            let segment = SegmentFact {
                segment_id: seg.segment_id,
                started_at_ms: seg.started_at_ms,
                ended_at_ms: seg.last_frame_ts,
                main_process_name: seg.main_process_name,
                window_titles_json: serde_json::to_string(&seg.window_titles)
                    .unwrap_or_else(|_| "[]".to_string()),
                frame_count: seg.frame_count,
            };
            let _ = self.writer_tx.send(WriteRequest::UpsertSegment(segment));
        }
    }

    /// Force finalize any pending segment (e.g., on shutdown).
    pub fn flush(&mut self) {
        self.finalize_current_segment();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::schema::ensure_schema;
    use crate::storage::writer::{create_writer_channel, ScreenMemoryWriter};

    fn temp_db_path() -> std::path::PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_segment_builder.db")
    }

    fn make_frame_at(ts_ms: i64) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts_ms,
            video_path: "test.mp4".into(),
            offset_ms: 0,
            segment_id: "pending".into(),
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

    /// Test 3: process_name change triggers new segment.
    #[test]
    fn process_name_change_triggers_segment() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let mut builder = SegmentBuilder::new(tx.clone());

        let f1 = make_frame_at(1000);
        let f2 = make_frame_at(2000);
        let f3 = make_frame_at(3000); // different process

        builder.feed_frame(&f1, Some("code.exe"), Some("VS Code"));
        builder.feed_frame(&f2, Some("code.exe"), Some("VS Code - main.rs"));
        builder.feed_frame(&f3, Some("chrome.exe"), Some("Google Chrome"));

        // Flush the last segment
        builder.flush();
        writer.flush_pending().unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2, "should have 2 segments due to process change");

        // First segment: code.exe with 2 frames
        let (proc1, fc1): (Option<String>, i32) = conn
            .query_row(
                "SELECT main_process_name, frame_count FROM segments WHERE started_at_ms = 1000",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(proc1, Some("code.exe".into()));
        assert_eq!(fc1, 2);

        // Second segment: chrome.exe with 1 frame
        let (proc2, fc2): (Option<String>, i32) = conn
            .query_row(
                "SELECT main_process_name, frame_count FROM segments WHERE started_at_ms = 3000",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(proc2, Some("chrome.exe".into()));
        assert_eq!(fc2, 1);
    }

    /// Test 4: 60s gap triggers new segment.
    #[test]
    fn gap_triggers_segment() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let mut builder = SegmentBuilder::new(tx.clone());

        let f1 = make_frame_at(1000);
        let f2 = make_frame_at(62000); // 61s gap from f1

        builder.feed_frame(&f1, Some("code.exe"), Some("VS Code"));
        builder.feed_frame(&f2, Some("code.exe"), Some("VS Code"));

        builder.flush();
        writer.flush_pending().unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2, "should have 2 segments due to 61s gap");
    }

    /// Test 5: window_title only change does NOT trigger new segment.
    #[test]
    fn title_change_no_split() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let mut builder = SegmentBuilder::new(tx.clone());

        let f1 = make_frame_at(1000);
        let f2 = make_frame_at(2000);
        let f3 = make_frame_at(3000);

        builder.feed_frame(&f1, Some("code.exe"), Some("VS Code"));
        builder.feed_frame(&f2, Some("code.exe"), Some("VS Code - main.rs"));
        builder.feed_frame(&f3, Some("code.exe"), Some("VS Code - lib.rs"));

        builder.flush();
        writer.flush_pending().unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "title change should NOT split segment");

        // Verify all 3 titles are collected
        let titles_json: String = conn
            .query_row("SELECT window_titles_json FROM segments LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        let titles: Vec<String> = serde_json::from_str(&titles_json).unwrap();
        assert_eq!(titles.len(), 3, "should have 3 distinct titles");
    }

    /// Test: tie-breaking for main_process_name (earliest wins).
    #[test]
    fn main_process_tie_break_earliest() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let mut builder = SegmentBuilder::new(tx.clone());

        // 2 frames for each process, but alpha appeared first
        let f1 = make_frame_at(1000);
        let f2 = make_frame_at(2000);
        let f3 = make_frame_at(3000);
        let f4 = make_frame_at(4000);

        builder.feed_frame(&f1, Some("alpha.exe"), Some("Alpha"));
        builder.feed_frame(&f2, Some("beta.exe"), Some("Beta"));
        builder.feed_frame(&f3, Some("alpha.exe"), Some("Alpha"));
        builder.feed_frame(&f4, Some("beta.exe"), Some("Beta"));

        builder.flush();
        writer.flush_pending().unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let main_proc: Option<String> = conn
            .query_row("SELECT main_process_name FROM segments LIMIT 1", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(
            main_proc,
            Some("alpha.exe".into()),
            "tie should go to earliest process"
        );
    }

    /// Test: empty frames produce no segments.
    #[test]
    fn no_frames_no_segments() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let mut builder = SegmentBuilder::new(tx.clone());
        builder.flush();
        writer.flush_pending().unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        let count: i64 = conn
            .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 0, "no frames = no segments");
    }
}
