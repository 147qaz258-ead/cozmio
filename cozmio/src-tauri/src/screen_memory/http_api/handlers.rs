//! HTTP handlers for Layer 2 screen memory tools.
//!
//! These handlers expose the screen memory tools via the existing agent query API.
//! Each handler opens a fresh ScreenMemoryReader (readonly, no locks) and calls
//! the corresponding tool/reader method.

use axum::{
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{Deserialize, Serialize};

use crate::screen_memory::paths::ScreenMemoryPaths;
use crate::screen_memory::storage::reader::ScreenMemoryReader;
use crate::screen_memory::tools::search_ocr::{self, SearchOcrParams};

/// Helper to get the default database path.
fn default_db_path() -> std::path::PathBuf {
    ScreenMemoryPaths::default_root().db_path
}

/// Helper to create a reader from the default path.
fn make_reader() -> ScreenMemoryReader {
    ScreenMemoryReader::new(&default_db_path())
}

// ============================================================================
// search_ocr
// ============================================================================

#[derive(Deserialize)]
pub struct SearchOcrQuery {
    pub query: String,
    pub from_ts: Option<i64>,
    pub to_ts: Option<i64>,
    pub limit: Option<usize>,
}

/// GET /tools/search_ocr?query=...&from_ts=...&to_ts=...&limit=...
pub async fn search_ocr_handler(Query(params): Query<SearchOcrQuery>) -> Response {
    let reader = make_reader();

    let tool_params = SearchOcrParams {
        query: params.query,
        from_ts: params.from_ts,
        to_ts: params.to_ts,
        limit: params.limit,
    };

    let resp = search_ocr::run(&reader, tool_params);
    (StatusCode::OK, Json(resp)).into_response()
}

// ============================================================================
// list_segments
// ============================================================================

#[derive(Deserialize)]
pub struct ListSegmentsQuery {
    pub from_ts: i64,
    pub to_ts: i64,
    pub limit: Option<usize>,
}

#[derive(Serialize)]
pub struct SegmentInfo {
    pub segment_id: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub duration_ms: i64,
    pub main_process_name: Option<String>,
    pub window_titles: Vec<String>,
    pub frame_count: i32,
    pub thumbnail_frame_id: Option<String>,
}

#[derive(Serialize)]
pub struct ListSegmentsResponse {
    pub segments: Vec<SegmentInfo>,
    pub count: usize,
}

/// GET /tools/list_segments?from_ts=...&to_ts=...&limit=...
pub async fn list_segments_handler(Query(params): Query<ListSegmentsQuery>) -> Response {
    // Validate: to_ts - from_ts <= 7 days
    let seven_days_ms: i64 = 7 * 24 * 60 * 60 * 1000;
    if params.to_ts - params.from_ts > seven_days_ms {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "time range exceeds 7 days"})),
        )
            .into_response();
    }

    let reader = make_reader();
    let limit = params.limit.unwrap_or(100).min(500);

    match reader.list_segments(params.from_ts, params.to_ts, limit) {
        Ok(segments) => {
            let segs: Vec<SegmentInfo> = segments
                .into_iter()
                .map(|s| {
                    let duration = s.ended_at_ms - s.started_at_ms;
                    let titles: Vec<String> =
                        serde_json::from_str(&s.window_titles_json).unwrap_or_default();
                    SegmentInfo {
                        segment_id: s.segment_id,
                        started_at_ms: s.started_at_ms,
                        ended_at_ms: s.ended_at_ms,
                        duration_ms: duration,
                        main_process_name: s.main_process_name,
                        window_titles: titles,
                        frame_count: s.frame_count,
                        thumbnail_frame_id: None,
                    }
                })
                .collect();

            let count = segs.len();
            (
                StatusCode::OK,
                Json(ListSegmentsResponse {
                    segments: segs,
                    count,
                }),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

// ============================================================================
// read_segment
// ============================================================================

#[derive(Deserialize)]
pub struct ReadSegmentQuery {
    pub segment_id: String,
}

#[derive(Serialize)]
pub struct ReadSegmentResponse {
    pub segment_id: String,
    pub started_at_ms: i64,
    pub ended_at_ms: i64,
    pub duration_ms: i64,
    pub main_process_name: Option<String>,
    pub window_titles: Vec<String>,
    pub frame_count: i32,
    pub window_events: Vec<WindowEventInfo>,
    pub url_visits: Vec<UrlVisitInfo>,
    pub ocr_text: String,
    pub key_frame_ids: Vec<String>,
}

#[derive(Serialize)]
pub struct WindowEventInfo {
    pub event_id: String,
    pub timestamp_ms: i64,
    pub trigger_reason: String,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
}

#[derive(Serialize)]
pub struct UrlVisitInfo {
    pub visit_id: String,
    pub timestamp_ms: i64,
    pub url: String,
}

/// GET /tools/read_segment?segment_id=...
pub async fn read_segment_handler(Query(params): Query<ReadSegmentQuery>) -> Response {
    let reader = make_reader();

    match reader.get_segment(&params.segment_id) {
        Ok(Some(seg)) => {
            let duration = seg.ended_at_ms - seg.started_at_ms;
            let titles: Vec<String> =
                serde_json::from_str(&seg.window_titles_json).unwrap_or_default();

            // Get window events
            let window_events = reader
                .window_events_for_segment(&params.segment_id)
                .unwrap_or_default()
                .into_iter()
                .map(|we| WindowEventInfo {
                    event_id: we.event_id,
                    timestamp_ms: we.timestamp_ms,
                    trigger_reason: we.trigger_reason,
                    window_title: we.window_title,
                    process_name: we.process_name,
                })
                .collect();

            // Get OCR text
            let ocr_text = reader
                .ocr_text_for_segment(&params.segment_id)
                .unwrap_or_default();

            // Get key frame IDs
            let key_frame_ids = reader
                .key_frame_ids_for_segment(&params.segment_id)
                .unwrap_or_default();

            // TODO: url_visits query not yet implemented in reader
            let url_visits = Vec::new();

            (
                StatusCode::OK,
                Json(ReadSegmentResponse {
                    segment_id: seg.segment_id,
                    started_at_ms: seg.started_at_ms,
                    ended_at_ms: seg.ended_at_ms,
                    duration_ms: duration,
                    main_process_name: seg.main_process_name,
                    window_titles: titles,
                    frame_count: seg.frame_count,
                    window_events,
                    url_visits,
                    ocr_text,
                    key_frame_ids,
                }),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "segment not found"})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

// ============================================================================
// get_screenshot
// ============================================================================

#[derive(Deserialize)]
pub struct GetScreenshotQuery {
    pub frame_id: String,
}

/// GET /tools/get_screenshot?frame_id=...
///
/// Returns the screenshot image as PNG (Content-Type: image/png).
/// For mp4 storage: extracts frame using ffmpeg.
/// For jpeg_sequence: reads JPEG and converts to PNG.
pub async fn get_screenshot_handler(Query(params): Query<GetScreenshotQuery>) -> Response {
    let reader = make_reader();

    match reader.get_frame(&params.frame_id) {
        Ok(Some(frame)) => {
            let sm_paths = ScreenMemoryPaths::default_root();
            let video_path = sm_paths.videos_dir.join(&frame.video_path);

            if !video_path.exists() {
                return (
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({"error": "video file not found"})),
                )
                    .into_response();
            }

            match frame.storage_kind.as_str() {
                "mp4" => extract_frame_from_mp4(&video_path, frame.offset_ms).await,
                "jpeg_sequence" => read_jpeg_frame(&video_path).await,
                _ => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(serde_json::json!({"error": "unknown storage kind"})),
                )
                    .into_response(),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({"error": "frame not found"})),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": e.to_string()})),
        )
            .into_response(),
    }
}

/// Extract a single frame from an mp4 file using ffmpeg.
async fn extract_frame_from_mp4(video_path: &std::path::Path, offset_ms: i64) -> Response {
    let offset_sec = offset_ms as f64 / 1000.0;

    let output = tokio::process::Command::new("ffmpeg")
        .args([
            "-ss",
            &format!("{:.3}", offset_sec),
            "-i",
            video_path.to_str().unwrap_or(""),
            "-frames:v",
            "1",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "pipe:1",
        ])
        .output()
        .await;

    match output {
        Ok(out) if out.status.success() && !out.stdout.is_empty() => (
            StatusCode::OK,
            [("content-type", "image/png")],
            out.stdout,
        )
            .into_response(),
        Ok(out) => {
            let stderr = String::from_utf8_lossy(&out.stderr);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": format!("ffmpeg failed: {}", stderr)})),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("ffmpeg not available: {}", e)})),
        )
            .into_response(),
    }
}

/// Read a JPEG file and return as-is (Content-Type: image/jpeg).
async fn read_jpeg_frame(jpeg_path: &std::path::Path) -> Response {
    match std::fs::read(jpeg_path) {
        Ok(bytes) => (
            StatusCode::OK,
            [("content-type", "image/jpeg")],
            bytes,
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"error": format!("failed to read JPEG: {}", e)})),
        )
            .into_response(),
    }
}

// ============================================================================
// get_neighbors
// ============================================================================

#[derive(Deserialize)]
pub struct GetNeighborsQuery {
    pub frame_id: String,
    pub before: Option<i32>,
    pub after: Option<i32>,
}

#[derive(Serialize)]
pub struct NeighborFrame {
    pub frame_id: String,
    pub timestamp_ms: i64,
    pub offset_from_anchor_ms: i64,
    pub segment_id: String,
    pub ocr_text_excerpt: String,
}

#[derive(Serialize)]
pub struct GetNeighborsResponse {
    pub anchor_frame_id: String,
    pub anchor_timestamp_ms: i64,
    pub before: Vec<NeighborFrame>,
    pub after: Vec<NeighborFrame>,
}

/// GET /tools/get_neighbors?frame_id=...&before=5&after=5
pub async fn get_neighbors_handler(Query(params): Query<GetNeighborsQuery>) -> Response {
    let reader = make_reader();
    let before_count = params.before.unwrap_or(5).min(50);
    let after_count = params.after.unwrap_or(5).min(50);

    // Get anchor frame
    let anchor = match reader.get_frame(&params.frame_id) {
        Ok(Some(f)) => f,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error": "anchor frame not found"})),
            )
                .into_response()
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e.to_string()})),
            )
                .into_response()
        }
    };

    let anchor_ts = anchor.timestamp_ms;
    let anchor_seg = &anchor.segment_id;

    // Get all frames in the same segment
    let all_frames = match reader.frames_in_range(i64::MIN, i64::MAX) {
        Ok(frames) => frames,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e.to_string()})),
            )
                .into_response()
        }
    };

    // Filter to same segment and split into before/after
    let seg_frames: Vec<_> = all_frames
        .into_iter()
        .filter(|f| f.segment_id == *anchor_seg)
        .collect();

    let anchor_idx = seg_frames
        .iter()
        .position(|f| f.frame_id == params.frame_id);

    let (before_frames, after_frames) = match anchor_idx {
        Some(idx) => {
            let start = idx.saturating_sub(before_count as usize);
            let end = (idx + 1 + after_count as usize).min(seg_frames.len());
            (
                seg_frames[start..idx].to_vec(),
                seg_frames[idx + 1..end].to_vec(),
            )
        }
        None => (Vec::new(), Vec::new()),
    };

    let make_neighbor = |f: &crate::screen_memory::types::FrameFact| -> NeighborFrame {
        let ocr_text = reader
            .ocr_hits_for_frame(&f.frame_id)
            .unwrap_or_default()
            .into_iter()
            .map(|h| h.text)
            .collect::<Vec<_>>()
            .join(" ");
        let excerpt = if ocr_text.len() > 200 {
            format!("{}...", &ocr_text[..200])
        } else {
            ocr_text
        };
        NeighborFrame {
            frame_id: f.frame_id.clone(),
            timestamp_ms: f.timestamp_ms,
            offset_from_anchor_ms: f.timestamp_ms - anchor_ts,
            segment_id: f.segment_id.clone(),
            ocr_text_excerpt: excerpt,
        }
    };

    let before: Vec<NeighborFrame> = before_frames.iter().map(make_neighbor).collect();
    let after: Vec<NeighborFrame> = after_frames.iter().map(make_neighbor).collect();

    (
        StatusCode::OK,
        Json(GetNeighborsResponse {
            anchor_frame_id: params.frame_id,
            anchor_timestamp_ms: anchor_ts,
            before,
            after,
        }),
    )
        .into_response()
}

// ============================================================================
// Health extension for screen memory
// ============================================================================

#[derive(Serialize)]
pub struct ScreenMemoryHealthExt {
    pub video_recorder_status: String,
    pub ocr_runner_status: String,
    pub disk_full: bool,
    pub db_recovery_required: bool,
    pub capture_mode: String,
    pub frames_total: i64,
    pub oldest_day: Option<String>,
    pub disk_used_mb: u64,
}

/// Get screen memory health stats for the /health endpoint.
pub fn screen_memory_health_stats() -> ScreenMemoryHealthExt {
    let sm_paths = ScreenMemoryPaths::default_root();
    let db_path = &sm_paths.db_path;

    let frames_total = crate::screen_memory::storage::stats::frames_total(db_path).unwrap_or(0);
    let oldest_day = crate::screen_memory::storage::stats::oldest_day(db_path).unwrap_or(None);
    let disk_used_mb = crate::screen_memory::storage::stats::disk_used_mb(&sm_paths.root_dir);

    let health = crate::screen_memory::health::ScreenMemoryHealth::default();

    ScreenMemoryHealthExt {
        video_recorder_status: health.video_recorder_status,
        ocr_runner_status: health.ocr_runner_status,
        disk_full: health.disk_full,
        db_recovery_required: health.db_recovery_required,
        capture_mode: health.capture_mode,
        frames_total,
        oldest_day,
        disk_used_mb,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_info_serializes() {
        let info = SegmentInfo {
            segment_id: "seg1".into(),
            started_at_ms: 1000,
            ended_at_ms: 5000,
            duration_ms: 4000,
            main_process_name: Some("code.exe".into()),
            window_titles: vec!["VS Code".into()],
            frame_count: 5,
            thumbnail_frame_id: None,
        };
        let json = serde_json::to_string(&info).unwrap();
        assert!(json.contains("segment_id"));
        assert!(json.contains("duration_ms"));
    }

    #[test]
    fn screen_memory_health_ext_serializes() {
        let ext = ScreenMemoryHealthExt {
            video_recorder_status: "down".into(),
            ocr_runner_status: "down".into(),
            disk_full: false,
            db_recovery_required: false,
            capture_mode: "mp4".into(),
            frames_total: 0,
            oldest_day: None,
            disk_used_mb: 0,
        };
        let json = serde_json::to_string(&ext).unwrap();
        assert!(json.contains("frames_total"));
        assert!(json.contains("oldest_day"));
    }
}
