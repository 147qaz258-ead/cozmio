use serde::Serialize;

/// Health status for the screen memory subsystem.
#[derive(Debug, Clone, Serialize)]
pub struct ScreenMemoryHealth {
    pub video_recorder_status: String, // "up"|"down"|"degraded"
    pub ocr_runner_status: String,     // "up"|"down"
    pub disk_full: bool,
    pub db_recovery_required: bool,
    pub capture_mode: String, // "mp4"|"jpeg_sequence"
}

impl Default for ScreenMemoryHealth {
    fn default() -> Self {
        Self {
            video_recorder_status: "down".into(),
            ocr_runner_status: "down".into(),
            disk_full: false,
            db_recovery_required: false,
            capture_mode: "mp4".into(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_health_is_down() {
        let h = ScreenMemoryHealth::default();
        assert_eq!(h.video_recorder_status, "down");
        assert_eq!(h.ocr_runner_status, "down");
        assert!(!h.disk_full);
        assert!(!h.db_recovery_required);
        assert_eq!(h.capture_mode, "mp4");
    }

    #[test]
    fn health_is_serializable() {
        let h = ScreenMemoryHealth::default();
        let json = serde_json::to_string(&h).unwrap();
        assert!(json.contains("video_recorder_status"));
        assert!(json.contains("down"));
    }
}
