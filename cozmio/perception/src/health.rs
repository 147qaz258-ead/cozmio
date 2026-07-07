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

/// Productive OCR heartbeat written to `screen_memory/ocr_health.json`.
///
/// Contains only mechanical counters — no OCR text payload.
#[derive(Debug, Clone, Serialize)]
pub struct OcrHealthReport {
    /// When this report was written (RFC 3339).
    pub written_at: String,
    /// Selected OCR backend id (e.g. "paddleocr_cpu_safe").
    pub selected_backend: String,
    /// Selected device (e.g. "cpu", "gpu:0").
    pub selected_device: String,
    /// Current queue length.
    pub queue_len: usize,
    /// Total frames enqueued since startup.
    pub frames_enqueued: u64,
    /// Total frames completed successfully.
    pub frames_done: u64,
    /// Total frames that failed OCR.
    pub frames_failed: u64,
    /// Frames deferred because the backing media file was not readable yet.
    pub frames_media_pending_deferred: u64,
    /// Frames dropped due to queue full.
    pub frames_dropped_queue_full: u64,
    /// Frames dropped as stale pending jobs before OCR could run.
    pub frames_dropped_stale: u64,
    /// RP-9: Frames marked skipped_queue_full (queue pressure, not OCR engine failure).
    pub frames_skipped_queue_full: u64,
    /// Frames skipped because no OCR engine is available (neither en-US nor
    /// zh-Hans-CN language pack installed).
    pub frames_skipped_no_engine: u64,
    /// Frames skipped because their mechanical image hash matched the last
    /// successfully OCR'd frame.
    pub frames_skipped_duplicate: u64,
    /// Total OCR hit rows written to DB.
    pub ocr_hits_written: u64,
    /// Frame ID of last successful OCR, if any.
    pub last_success_frame_id: Option<String>,
    /// Timestamp of last successful OCR (Unix ms).
    pub last_success_at: Option<i64>,
    /// Last error stage, if any.
    pub last_error_stage: Option<String>,
    /// Recent prediction latencies in ms.
    pub recent_predict_ms: Vec<f64>,
    /// Whether the worker thread is running.
    pub worker_running: bool,
}

impl Default for OcrHealthReport {
    fn default() -> Self {
        Self {
            written_at: String::new(),
            selected_backend: String::new(),
            selected_device: String::new(),
            queue_len: 0,
            frames_enqueued: 0,
            frames_done: 0,
            frames_failed: 0,
            frames_media_pending_deferred: 0,
            frames_dropped_queue_full: 0,
            frames_dropped_stale: 0,
            frames_skipped_queue_full: 0,
            frames_skipped_no_engine: 0,
            frames_skipped_duplicate: 0,
            ocr_hits_written: 0,
            last_success_frame_id: None,
            last_success_at: None,
            last_error_stage: None,
            recent_predict_ms: Vec::new(),
            worker_running: false,
        }
    }
}

/// Write the OCR health report to disk atomically.
pub fn write_ocr_health(
    health_path: &std::path::Path,
    report: &OcrHealthReport,
) -> Result<(), String> {
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| format!("serialize ocr_health failed: {e}"))?;
    let tmp_path = health_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write ocr_health tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, health_path)
        .map_err(|e| format!("rename ocr_health failed: {e}"))?;
    Ok(())
}

/// RP-1: OCR runtime dependency matrix probe result for one candidate.
#[derive(Debug, Clone, Serialize)]
pub struct OcrDependencyCandidate {
    pub candidate_id: String,
    pub python_path: String,
    pub python_version: String,
    pub paddleocr_version: String,
    pub paddle_import_ok: bool,
    pub daemon_script_path: String,
    pub daemon_probe_ok: bool,
    pub device: String,
    pub mkldnn_requested: bool,
    pub mkldnn_effective: bool,
    pub failed_stage: Option<String>,
    pub error_excerpt: Option<String>,
    pub elapsed_ms: u64,
    /// Detection side length limit passed to the daemon.
    pub det_limit_side_len: u32,
}

/// RP-1: Full dependency matrix report.
#[derive(Debug, Clone, Serialize)]
pub struct OcrDependencyReport {
    pub written_at: String,
    pub device_policy: String,
    pub candidates: Vec<OcrDependencyCandidate>,
    pub selected_candidate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_id_before_config: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub backend_id_effective: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub det_limit_side_len_effective: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daemon_args_effective: Option<Vec<String>>,
    pub overall_status: String, // "usable" | "unavailable"
    /// Config-sourced OCR values, if the app config has an `ocr` section.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_backend_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_device: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub config_det_limit_side_len: Option<u32>,
}

/// Write the OCR dependency report to disk atomically.
pub fn write_ocr_dependency_report(
    report_path: &std::path::Path,
    report: &OcrDependencyReport,
) -> Result<(), String> {
    let json = serde_json::to_string_pretty(report)
        .map_err(|e| format!("serialize dependency report failed: {e}"))?;
    let tmp_path = report_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json)
        .map_err(|e| format!("write dependency report tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, report_path)
        .map_err(|e| format!("rename dependency report failed: {e}"))?;
    Ok(())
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
