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

pub const FORBIDDEN_FIELDS: &[&str] = &[
    "stay_duration",
    "stay_duration_seconds",
    "switches_in_last_minute",
    "rapid_switch_intervals",
    "rapid_switch_intervals_under_5s",
    "foreground_changed_within_5s",
    "is_oscillating",
    "stuck",
    "task_stage",
    "user_intent",
    "intent_label",
    "intent_confidence",
    "recommended_action",
    "value_judgment",
    "rescue_decision",
    "current_activity",
    "task_summary",
    "just_arrived",
    "last_switch_direction",
    "workspace_hint",
    "urgency",
    "importance",
    "is_focused",
    "auto_remember_model_output",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trigger_reason_serde_roundtrip() {
        for reason in [
            TriggerReason::WindowChange,
            TriggerReason::Heartbeat,
            TriggerReason::Bootstrap,
        ] {
            let json = serde_json::to_string(&reason).unwrap();
            let back: TriggerReason = serde_json::from_str(&json).unwrap();
            assert_eq!(reason, back);
        }
    }

    #[test]
    fn visual_ref_serde_roundtrip() {
        for vref in [
            VisualRef::Png {
                path: "01HXXXX.png".into(),
            },
            VisualRef::Jpeg {
                path: "01HXXXX.jpg".into(),
            },
            VisualRef::VideoSegment {
                path: "segment.mp4".into(),
                offset_ms: 5000,
            },
            VisualRef::OcrText {
                text: "hello".into(),
                model: "tesseract".into(),
            },
        ] {
            let json = serde_json::to_string(&vref).unwrap();
            let back: VisualRef = serde_json::from_str(&json).unwrap();
            assert_eq!(vref, back);
        }
    }

    #[test]
    fn forbidden_fields_not_in_schema() {
        let schema_fields = [
            "id",
            "timestamp",
            "timestamp_ms",
            "trigger_reason",
            "window_title",
            "process_name",
            "pid",
            "cwd",
            "screen_rect",
            "visual_ref",
        ];
        for forbidden in FORBIDDEN_FIELDS {
            assert!(
                !schema_fields.contains(forbidden),
                "FORBIDDEN field '{}' found in WindowSnapshot schema",
                forbidden
            );
        }
    }

    #[test]
    fn window_snapshot_serde_roundtrip() {
        let snap = WindowSnapshot {
            id: "test-id".into(),
            timestamp: 1716287400,
            timestamp_ms: 1716287400123,
            trigger_reason: TriggerReason::WindowChange,
            window_title: "Chrome".into(),
            process_name: "chrome.exe".into(),
            pid: 12345,
            cwd: Some("/home/user".into()),
            screen_rect: ScreenRect {
                x: 0,
                y: 0,
                width: 1920,
                height: 1080,
            },
            visual_ref: Some(VisualRef::Png {
                path: "test.png".into(),
            }),
        };
        let json = serde_json::to_string(&snap).unwrap();
        let back: WindowSnapshot = serde_json::from_str(&json).unwrap();
        assert_eq!(snap.id, back.id);
        assert_eq!(snap.timestamp, back.timestamp);
        assert_eq!(snap.trigger_reason, back.trigger_reason);
        assert_eq!(snap.window_title, back.window_title);
        assert_eq!(snap.visual_ref, back.visual_ref);
    }
}
