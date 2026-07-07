//! Maps recording timestamps to frame metadata (FrameFact).

use chrono::Local;
use ulid::Ulid;

use crate::types::FrameFact;

/// Tracks the current recording segment and generates FrameFacts.
pub struct FrameCatalog {
    segment_id: String,
    segment_start_ts_ms: i64,
    frame_count: i32,
}

impl FrameCatalog {
    pub fn new() -> Self {
        let now_ms = Local::now().timestamp_millis();
        Self {
            segment_id: Ulid::new().to_string(),
            segment_start_ts_ms: now_ms,
            frame_count: 0,
        }
    }

    /// Create a FrameFact for the current moment.
    pub fn record_frame(&mut self, video_path: &str, storage_kind: &str) -> FrameFact {
        let now_ms = Local::now().timestamp_millis();
        let offset_ms = (now_ms - self.segment_start_ts_ms).max(0);
        self.frame_count += 1;

        FrameFact {
            frame_id: Ulid::new().to_string(),
            timestamp_ms: now_ms,
            video_path: video_path.to_string(),
            offset_ms,
            segment_id: self.segment_id.clone(),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: storage_kind.to_string(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    /// Start a new segment. Called when the video segment rotates.
    pub fn rotate_segment(&mut self) {
        let now_ms = Local::now().timestamp_millis();
        self.segment_id = Ulid::new().to_string();
        self.segment_start_ts_ms = now_ms;
        self.frame_count = 0;
    }

    pub fn segment_id(&self) -> &str {
        &self.segment_id
    }

    pub fn frame_count(&self) -> i32 {
        self.frame_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn record_60_frames_monotonic_timestamps() {
        let mut catalog = FrameCatalog::new();
        let mut prev_ts = 0i64;

        for _ in 0..60 {
            // Small sleep to ensure timestamp_ms differs
            std::thread::sleep(std::time::Duration::from_millis(2));
            let frame = catalog.record_frame("test/video.mp4", "mp4");
            assert!(
                frame.timestamp_ms >= prev_ts,
                "timestamps must be monotonic"
            );
            assert!(frame.offset_ms >= 0, "offset_ms must be non-negative");
            prev_ts = frame.timestamp_ms;
        }
    }

    #[test]
    fn record_60_frames_unique_ids() {
        let mut catalog = FrameCatalog::new();
        let mut ids = HashSet::new();

        for _ in 0..60 {
            let frame = catalog.record_frame("test/video.mp4", "mp4");
            assert!(
                ids.insert(frame.frame_id.clone()),
                "frame_id must be unique"
            );
            // Verify it's a valid ULID (26 chars, Crockford base32)
            assert_eq!(frame.frame_id.len(), 26, "ULID must be 26 chars");
        }
    }

    #[test]
    fn rotate_segment_changes_id() {
        let mut catalog = FrameCatalog::new();
        let old_id = catalog.segment_id().to_string();

        // Record a frame so frame_count > 0
        catalog.record_frame("test/video.mp4", "mp4");
        assert!(catalog.frame_count() > 0);

        catalog.rotate_segment();

        assert_ne!(catalog.segment_id(), old_id);
        assert_eq!(catalog.frame_count(), 0, "frame_count resets on rotate");
    }

    #[test]
    fn frame_has_correct_fields() {
        let mut catalog = FrameCatalog::new();
        let frame = catalog.record_frame("2026-05-21/1432.mp4", "mp4");

        assert_eq!(frame.video_path, "2026-05-21/1432.mp4");
        assert_eq!(frame.storage_kind, "mp4");
        assert_eq!(frame.ocr_status, "pending");
        assert!(frame.window_event_id.is_none());
        assert_eq!(frame.segment_id, catalog.segment_id());
    }

    #[test]
    fn jpeg_sequence_storage_kind() {
        let mut catalog = FrameCatalog::new();
        let frame = catalog.record_frame("2026-05-21/1432/", "jpeg_sequence");
        assert_eq!(frame.storage_kind, "jpeg_sequence");
    }
}
