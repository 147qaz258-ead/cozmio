//! Schema types for the fact stream (inlined from cozmio_memory).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowSnapshot {
    pub id: String,
    pub timestamp: i64,
    pub timestamp_ms: i64,
    pub trigger_reason: TriggerReason,
    pub window_title: String,
    pub process_name: String,
    pub pid: u32,
    pub cwd: Option<String>,
    pub screen_rect: ScreenRect,
    pub visual_ref: Option<VisualRef>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum TriggerReason {
    WindowChange,
    Heartbeat,
    Bootstrap,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScreenRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind")]
pub enum VisualRef {
    Png { path: String },
    Jpeg { path: String },
    VideoSegment { path: String, offset_ms: u64 },
    OcrText { text: String, model: String },
}
