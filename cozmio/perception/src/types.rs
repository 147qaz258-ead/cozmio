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
    pub ocr_status: String, // "pending"|"processing"|"done"|"failed"|"skipped_duplicate"|"inherited"|"skipped_queue_full"
    pub storage_kind: String, // "mp4"|"jpeg_sequence"
    pub ocr_inherited_from_frame_id: Option<String>,
    /// OCR source region: x offset in full-frame coordinates.
    pub ocr_rect_x: Option<i32>,
    /// OCR source region: y offset in full-frame coordinates.
    pub ocr_rect_y: Option<i32>,
    /// OCR source region: width.
    pub ocr_rect_w: Option<i32>,
    /// OCR source region: height.
    pub ocr_rect_h: Option<i32>,
    /// Why this rect was chosen: "active_window" / "fullscreen_no_window_link" / "manual_fixture" / "fallback_error".
    pub ocr_rect_reason: Option<String>,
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
    pub source: String, // "paddle" | "winocr" | "uia"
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
    pub screen_rect_x: Option<i32>,
    pub screen_rect_y: Option<i32>,
    pub screen_rect_w: Option<i32>,
    pub screen_rect_h: Option<i32>,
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

/// Aggregated window activity period (RP-1-1).
///
/// Same window within 5 minutes → update end_time/duration; new window → insert.
/// `activity_score` is a pure mechanical ratio: `duration_seconds / 300`.
/// No semantic fields (importance, urgency, focus, intent) are present.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowActivity {
    pub activity_id: String,
    pub window_title: String,
    pub process_name: Option<String>,
    pub start_time: String,
    pub end_time: String,
    pub duration_seconds: i64,
    pub ocr_summary: Option<String>,
    /// Pure mechanical score: duration_seconds / 300. No semantic judgment.
    pub activity_score: Option<f64>,
    pub created_at: String,
}

/// Model-produced daily summary of key activities (RP-1-1).
///
/// `summary_text` and `key_activities` are model-produced content with
/// source/provenance. `verified` tracks whether the summary has been
/// confirmed by a downstream check.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DailySummary {
    pub summary_id: String,
    pub date: String,
    pub summary_text: String,
    pub key_activities: Option<String>,
    pub created_at: String,
    pub verified: bool,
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
            ("FrameFact", "ocr_inherited_from_frame_id"),
            ("FrameFact", "ocr_inherited_from_frame_id"),
            ("FrameFact", "ocr_rect_x"),
            ("FrameFact", "ocr_rect_y"),
            ("FrameFact", "ocr_rect_w"),
            ("FrameFact", "ocr_rect_h"),
            ("FrameFact", "ocr_rect_reason"),
            // OcrHitFact
            ("OcrHitFact", "frame_id"),
            ("OcrHitFact", "text"),
            ("OcrHitFact", "bbox_x1"),
            ("OcrHitFact", "bbox_y1"),
            ("OcrHitFact", "bbox_x2"),
            ("OcrHitFact", "bbox_y2"),
            ("OcrHitFact", "confidence"),
            ("OcrHitFact", "source"),
            // WindowEventFact
            ("WindowEventFact", "event_id"),
            ("WindowEventFact", "timestamp_ms"),
            ("WindowEventFact", "trigger_reason"),
            ("WindowEventFact", "window_title"),
            ("WindowEventFact", "process_name"),
            ("WindowEventFact", "pid"),
            ("WindowEventFact", "cwd"),
            ("WindowEventFact", "nearest_frame_id"),
            ("WindowEventFact", "screen_rect_x"),
            ("WindowEventFact", "screen_rect_y"),
            ("WindowEventFact", "screen_rect_w"),
            ("WindowEventFact", "screen_rect_h"),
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
            // WindowActivity (RP-1-1)
            ("WindowActivity", "activity_id"),
            ("WindowActivity", "window_title"),
            ("WindowActivity", "process_name"),
            ("WindowActivity", "start_time"),
            ("WindowActivity", "end_time"),
            ("WindowActivity", "duration_seconds"),
            ("WindowActivity", "ocr_summary"),
            ("WindowActivity", "activity_score"),
            ("WindowActivity", "created_at"),
            // DailySummary (RP-1-1)
            ("DailySummary", "summary_id"),
            ("DailySummary", "date"),
            ("DailySummary", "summary_text"),
            ("DailySummary", "key_activities"),
            ("DailySummary", "created_at"),
            ("DailySummary", "verified"),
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
