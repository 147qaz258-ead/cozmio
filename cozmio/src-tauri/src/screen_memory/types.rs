//! Data types for the screen memory subsystem.

use serde::{Deserialize, Serialize};

/// A single video frame captured at ~1 fps.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameFact {
    pub frame_id: String,       // ULID
    pub timestamp_ms: i64,
    pub video_path: String,
    pub offset_ms: i64,
    pub segment_id: String,
    pub window_event_id: Option<String>,
    pub ocr_status: String,     // "pending"|"done"|"failed"
    pub storage_kind: String,   // "mp4"|"jpeg_sequence"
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
    pub event_id: String,       // ULID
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
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UrlVisitFact {
    pub visit_id: String,       // ULID
    pub timestamp_ms: i64,
    pub url: String,
    pub nearest_frame_id: Option<String>,
}
