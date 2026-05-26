//! Data types for the screen memory subsystem.

use serde::{Deserialize, Serialize};

/// Fields that are NEVER allowed in screen_memory structs.
/// These are semantic/inference fields that violate the "facts only" principle.
/// A unit test scans all public struct field names against this list.
pub const FORBIDDEN_FIELDS: &[&str] = &[
    // From old spec
    "stay_duration",
    "rapid_switch",
    "switches_in_last_minute",
    "foreground_changed_within",
    "is_oscillating",
    "stuck",
    // Screen memory additions
    "importance_score",
    "topic",
    "task_inference",
    "user_intent",
    "workspace_hint",
    "scene_label",
    "activity_type",
    "is_focused",
    "engagement_score",
    "main_topic",
    // recall_agent additions (spec 2026-05-21-recall-agent-design.md §0)
    "quality_score",
    "intent_label",
    "relevance_score",
    "answer_quality",
    "importance",
    "session_label",
];

/// A single video frame captured at ~1 fps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameFact {
    pub frame_id: String, // ULID
    pub timestamp_ms: i64,
    pub video_path: String,
    pub offset_ms: i64,
    pub segment_id: String,
    pub window_event_id: Option<String>,
    pub ocr_status: String,   // "pending"|"done"|"failed"
    pub storage_kind: String, // "mp4"|"jpeg_sequence"
}

/// OCR text detected in a frame.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OcrHitFact {
    pub frame_id: String,
    pub text: String,
    pub bbox_x1: i32,
    pub bbox_y1: i32,
    pub bbox_x2: i32,
    pub bbox_y2: i32,
    pub confidence: f64,
}

/// A window focus/title change event from Layer 1.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowEventFact {
    pub event_id: String, // ULID
    pub timestamp_ms: i64,
    pub trigger_reason: String,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub pid: Option<i32>,
    pub cwd: Option<String>,
    pub nearest_frame_id: Option<String>,
}

/// A contiguous time segment of focused activity.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SegmentFact {
    pub segment_id: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub main_process_name: Option<String>,
    pub window_titles_json: String,
    pub frame_count: i32,
}

/// A browser URL visit event.
///
/// **NOT WIRED IN v1.** No producer writes this fact today.
///
/// Anchors:
/// - `docs/superpowers/specs/2026-05-26-mainline-wiring-anchor.md` §3.4 WIRE-06
/// - `docs/superpowers/specs/2026-05-26-mainline-wiring-fixes-design.md` §3.5
///
/// The schema, the `WriteRequest::AppendUrlVisits` arm in
/// `storage::writer`, and this struct are all retained verbatim so a
/// future browser-UIA / screenpipe-URL producer can light up without a
/// schema migration. Reading `url_visits` is allowed (it returns empty
/// until a producer is wired). v1 is Windows-only and we have not yet
/// committed to UIA or screenpipe URL ingest, so the table is left
/// dormant rather than removed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrlVisitFact {
    pub visit_id: String, // ULID
    pub timestamp_ms: i64,
    pub url: String,
    pub nearest_frame_id: Option<String>,
}

#[cfg(test)]
mod forbidden_field_tests {
    use super::*;

    /// This test manually enumerates all public field names from screen_memory structs
    /// and verifies none match FORBIDDEN_FIELDS. When new types/fields are added,
    /// this test must be updated.
    #[test]
    fn no_forbidden_fields_in_screen_memory_types() {
        let all_fields: Vec<(&str, &str)> = vec![
            // (struct_name, field_name)
            // FrameFact
            ("FrameFact", "frame_id"),
            ("FrameFact", "timestamp_ms"),
            ("FrameFact", "video_path"),
            ("FrameFact", "offset_ms"),
            ("FrameFact", "segment_id"),
            ("FrameFact", "window_event_id"),
            ("FrameFact", "ocr_status"),
            ("FrameFact", "storage_kind"),
            // OcrHitFact
            ("OcrHitFact", "frame_id"),
            ("OcrHitFact", "text"),
            ("OcrHitFact", "bbox_x1"),
            ("OcrHitFact", "bbox_y1"),
            ("OcrHitFact", "bbox_x2"),
            ("OcrHitFact", "bbox_y2"),
            ("OcrHitFact", "confidence"),
            // WindowEventFact
            ("WindowEventFact", "event_id"),
            ("WindowEventFact", "timestamp_ms"),
            ("WindowEventFact", "trigger_reason"),
            ("WindowEventFact", "window_title"),
            ("WindowEventFact", "process_name"),
            ("WindowEventFact", "pid"),
            ("WindowEventFact", "cwd"),
            ("WindowEventFact", "nearest_frame_id"),
            // SegmentFact
            ("SegmentFact", "segment_id"),
            ("SegmentFact", "started_at_ms"),
            ("SegmentFact", "ended_at_ms"),
            ("SegmentFact", "main_process_name"),
            ("SegmentFact", "window_titles_json"),
            ("SegmentFact", "frame_count"),
            // UrlVisitFact
            ("UrlVisitFact", "visit_id"),
            ("UrlVisitFact", "timestamp_ms"),
            ("UrlVisitFact", "url"),
            ("UrlVisitFact", "nearest_frame_id"),
            // OcrSearchHit (in reader.rs but part of screen_memory)
            ("OcrSearchHit", "frame_id"),
            ("OcrSearchHit", "segment_id"),
            ("OcrSearchHit", "timestamp_ms"),
            ("OcrSearchHit", "matched_text"),
            ("OcrSearchHit", "bbox"),
            ("OcrSearchHit", "confidence"),
            // GrepMatchRow (in reader.rs)
            ("GrepMatchRow", "segment_id"),
            ("GrepMatchRow", "frame_id"),
            ("GrepMatchRow", "ts_ms"),
            ("GrepMatchRow", "process"),
            ("GrepMatchRow", "window_title"),
            ("GrepMatchRow", "preview"),
            // FrameFullRow
            ("FrameFullRow", "frame_id"),
            ("FrameFullRow", "ts_ms"),
            ("FrameFullRow", "process"),
            ("FrameFullRow", "window_title"),
            ("FrameFullRow", "ocr_full_text"),
            // SegmentWindowRow
            ("SegmentWindowRow", "process"),
            ("SegmentWindowRow", "window_title"),
            ("SegmentWindowRow", "first_ts_ms"),
            ("SegmentWindowRow", "last_ts_ms"),
            // SegmentFullRow
            ("SegmentFullRow", "segment_id"),
            ("SegmentFullRow", "from_ts_ms"),
            ("SegmentFullRow", "to_ts_ms"),
            ("SegmentFullRow", "frame_count"),
            ("SegmentFullRow", "windows"),
            ("SegmentFullRow", "frames"),
        ];

        for (struct_name, field_name) in &all_fields {
            assert!(
                !FORBIDDEN_FIELDS.contains(field_name),
                "Forbidden field '{}' found in struct '{}'. This violates the semantic boundary principle.",
                field_name,
                struct_name,
            );
        }
    }
}
