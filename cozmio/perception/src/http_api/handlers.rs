//! HTTP handlers for Layer 2 screen memory tools.
//!
//! 4-tool collapse (2026-05-25):
//!   grep_screen  — address-only search across the OCR FTS5 index
//!   read_screen  — full content for a frame (xor) segment, optional image
//!
//! Both handlers open a fresh `ScreenMemoryReader` per request (readonly,
//! no locks). They reuse the existing FTS5 SQL via `Reader::grep_screen`
//! / `Reader::read_frame_full` / `Reader::read_segment_full`. The
//! handlers themselves only translate query strings into reader calls
//! and shape JSON responses.

use axum::{
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::paths::ScreenMemoryPaths;
use crate::storage::reader::{
    FrameFullRow, GrepMatchRow, ScreenCoverage, ScreenMemoryReader, SegmentFullRow,
    SegmentWindowRow,
};

/// Helper to get the default database path.
fn default_db_path() -> std::path::PathBuf {
    ScreenMemoryPaths::default_paths().db_dir
}

/// Helper to create a reader from the default path.
fn make_reader() -> ScreenMemoryReader {
    ScreenMemoryReader::new(&default_db_path())
}

// ============================================================================
// grep_screen
// ============================================================================

#[derive(Deserialize)]
pub struct GrepScreenQuery {
    pub query: String,
    pub from_ts: Option<i64>,
    pub to_ts: Option<i64>,
    pub limit: Option<u32>,
}

#[derive(Serialize)]
pub struct GrepMatch {
    pub segment_id: String,
    pub frame_id: String,
    pub ts_ms: i64,
    pub process: String,
    pub window_title: String,
    pub preview: String,
}

impl From<GrepMatchRow> for GrepMatch {
    fn from(r: GrepMatchRow) -> Self {
        GrepMatch {
            segment_id: r.segment_id,
            frame_id: r.frame_id,
            ts_ms: r.ts_ms,
            process: r.process,
            window_title: r.window_title,
            preview: r.preview,
        }
    }
}

#[derive(Serialize)]
pub struct GrepScreenResponse {
    pub mode: String,
    pub query: String,
    pub from_ts: Option<i64>,
    pub to_ts: Option<i64>,
    pub time_filter_applied: bool,
    pub coverage: ScreenCoverage,
    pub match_count: usize,
    pub matches: Vec<GrepMatch>,
    pub truncated: bool,
}

const MAX_GREP_SCREEN_LIMIT: usize = 100;
const MAX_RECENT_SCREEN_LIMIT: usize = 12;

fn grep_screen_limit(query: &str, requested: Option<u32>) -> usize {
    let max_limit = if query.trim() == "*" {
        MAX_RECENT_SCREEN_LIMIT
    } else {
        MAX_GREP_SCREEN_LIMIT
    };
    let requested = requested.unwrap_or(20) as usize;
    requested.clamp(1, max_limit)
}

/// GET /tools/grep_screen?query=...&from_ts=...&to_ts=...&limit=...
///
/// Returns ADDRESSES, not full OCR. `query=*` returns recent OCR rows.
pub async fn grep_screen_handler(Query(params): Query<GrepScreenQuery>) -> Response {
    let limit_req = grep_screen_limit(&params.query, params.limit);
    let reader = make_reader();
    let coverage = reader.coverage().unwrap_or_default();

    // Fetch one extra row to detect truncation.
    let fetch = limit_req.saturating_add(1);
    let recent_mode = params.query.trim() == "*";
    let rows = if recent_mode {
        reader.recent_screen(params.from_ts, params.to_ts, fetch)
    } else {
        reader.grep_screen(&params.query, params.from_ts, params.to_ts, fetch)
    };
    let rows = match rows {
        Ok(rows) => rows,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e.to_string()})),
            )
                .into_response();
        }
    };

    let truncated = rows.len() > limit_req;
    let matches: Vec<GrepMatch> = rows
        .into_iter()
        .take(limit_req)
        .map(GrepMatch::from)
        .collect();

    (
        StatusCode::OK,
        Json(GrepScreenResponse {
            mode: if recent_mode { "recent" } else { "search" }.to_string(),
            query: params.query,
            from_ts: params.from_ts,
            to_ts: params.to_ts,
            time_filter_applied: params.from_ts.is_some() || params.to_ts.is_some(),
            coverage,
            match_count: matches.len(),
            matches,
            truncated,
        }),
    )
        .into_response()
}

// ============================================================================
// read_screen
// ============================================================================

#[derive(Deserialize)]
pub struct ReadScreenQuery {
    pub frame_id: Option<String>,
    pub segment_id: Option<String>,
    pub with_image: Option<bool>,
}

#[derive(Serialize)]
pub struct ReadScreenFrameResponse {
    pub frame_id: String,
    pub ts_ms: i64,
    pub process: String,
    pub window_title: String,
    pub ocr_full_text: String,
    /// Always present in JSON; `null` unless `with_image=true` AND the
    /// underlying video file was decodable.
    pub image_base64: Option<String>,
}

#[derive(Serialize)]
pub struct ReadScreenSegmentWindow {
    pub process: String,
    pub window_title: String,
    pub first_ts_ms: i64,
    pub last_ts_ms: i64,
}

impl From<SegmentWindowRow> for ReadScreenSegmentWindow {
    fn from(r: SegmentWindowRow) -> Self {
        ReadScreenSegmentWindow {
            process: r.process,
            window_title: r.window_title,
            first_ts_ms: r.first_ts_ms,
            last_ts_ms: r.last_ts_ms,
        }
    }
}

#[derive(Serialize)]
pub struct ReadScreenSegmentFrame {
    pub frame_id: String,
    pub ts_ms: i64,
    pub process: String,
    pub window_title: String,
    pub ocr_full_text: String,
}

impl From<FrameFullRow> for ReadScreenSegmentFrame {
    fn from(r: FrameFullRow) -> Self {
        ReadScreenSegmentFrame {
            frame_id: r.frame_id,
            ts_ms: r.ts_ms,
            process: r.process,
            window_title: r.window_title,
            ocr_full_text: r.ocr_full_text,
        }
    }
}

#[derive(Serialize)]
pub struct ReadScreenSegmentResponse {
    pub segment_id: String,
    pub from_ts_ms: i64,
    pub to_ts_ms: i64,
    pub frame_count: usize,
    pub windows: Vec<ReadScreenSegmentWindow>,
    pub frames: Vec<ReadScreenSegmentFrame>,
}

/// GET /tools/read_screen?frame_id=... | ?segment_id=... [&with_image=true]
///
/// Exactly one of `frame_id` / `segment_id` must be supplied.
pub async fn read_screen_handler(Query(params): Query<ReadScreenQuery>) -> Response {
    match (params.frame_id, params.segment_id) {
        (Some(fid), None) => read_one_frame(&fid, params.with_image.unwrap_or(false)).await,
        (None, Some(sid)) => read_one_segment(&sid).await,
        (Some(_), Some(_)) | (None, None) => (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "exactly_one_required",
                "detail": "exactly one of frame_id or segment_id is required",
            })),
        )
            .into_response(),
    }
}

async fn read_one_frame(frame_id: &str, with_image: bool) -> Response {
    let reader = make_reader();
    let frame_full = match reader.read_frame_full(frame_id) {
        Ok(Some(f)) => f,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error": "frame not found"})),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e.to_string()})),
            )
                .into_response();
        }
    };

    let image_base64 = if with_image {
        match reader.get_frame(frame_id) {
            Ok(Some(frame)) => extract_frame_image_base64(&frame).await,
            _ => None,
        }
    } else {
        None
    };

    (
        StatusCode::OK,
        Json(ReadScreenFrameResponse {
            frame_id: frame_full.frame_id,
            ts_ms: frame_full.ts_ms,
            process: frame_full.process,
            window_title: frame_full.window_title,
            ocr_full_text: frame_full.ocr_full_text,
            image_base64,
        }),
    )
        .into_response()
}

async fn read_one_segment(segment_id: &str) -> Response {
    let reader = make_reader();
    let seg = match reader.read_segment_full(segment_id) {
        Ok(Some(s)) => s,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error": "segment not found"})),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error": e.to_string()})),
            )
                .into_response();
        }
    };

    let SegmentFullRow {
        segment_id,
        from_ts_ms,
        to_ts_ms,
        frame_count,
        windows,
        frames,
    } = seg;

    let resp = ReadScreenSegmentResponse {
        segment_id,
        from_ts_ms,
        to_ts_ms,
        frame_count,
        windows: windows
            .into_iter()
            .map(ReadScreenSegmentWindow::from)
            .collect(),
        frames: frames
            .into_iter()
            .map(ReadScreenSegmentFrame::from)
            .collect(),
    };

    (StatusCode::OK, Json(resp)).into_response()
}

/// Fetch image bytes for a frame and base64 encode. Best-effort: returns
/// None if the file is missing or ffmpeg is unavailable.
async fn extract_frame_image_base64(frame: &crate::types::FrameFact) -> Option<String> {
    let sm_paths = ScreenMemoryPaths::default_paths();
    let video_path = sm_paths.videos_dir.join(&frame.video_path);
    if !video_path.exists() {
        return None;
    }

    match frame.storage_kind.as_str() {
        "mp4" => {
            let bytes = extract_frame_from_mp4(&video_path, frame.offset_ms).await?;
            Some(base64::engine::general_purpose::STANDARD.encode(bytes))
        }
        "jpeg_sequence" => match std::fs::read(&video_path) {
            Ok(bytes) => Some(base64::engine::general_purpose::STANDARD.encode(bytes)),
            Err(_) => None,
        },
        _ => None,
    }
}

/// Extract a single frame from an mp4 file using ffmpeg. Returns PNG bytes.
async fn extract_frame_from_mp4(video_path: &std::path::Path, offset_ms: i64) -> Option<Vec<u8>> {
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
        .await
        .ok()?;

    if output.status.success() && !output.stdout.is_empty() {
        Some(output.stdout)
    } else {
        None
    }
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
    let sm_paths = ScreenMemoryPaths::default_paths();
    let db_path = &sm_paths.db_dir;

    let frames_total = crate::storage::stats::frames_total(db_path).unwrap_or(0);
    let oldest_day = crate::storage::stats::oldest_day(db_path).unwrap_or(None);
    let disk_used_mb = crate::storage::stats::disk_used_mb(&sm_paths.db_dir);

    let health = crate::health::ScreenMemoryHealth::default();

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
    use crate::storage::schema::ensure_schema;
    use crate::storage::writer::{create_writer_channel, ScreenMemoryWriter, WriteRequest};
    use crate::types::{FrameFact, OcrHitFact, SegmentFact, WindowEventFact};
    use std::path::PathBuf;

    fn temp_db_path() -> PathBuf {
        let dir = tempfile::tempdir().unwrap();
        dir.keep().join("test_handlers.db")
    }

    /// Build a FrameFact tied to a known segment + optional window event.
    fn mk_frame(ts: i64, segment_id: &str, window_event_id: Option<String>) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts,
            video_path: "v.mp4".to_string(),
            offset_ms: 0,
            segment_id: segment_id.to_string(),
            window_event_id,
            ocr_status: "done".to_string(),
            storage_kind: "mp4".to_string(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    fn mk_window_event(ts: i64, process: &str, title: &str) -> WindowEventFact {
        WindowEventFact {
            event_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts,
            trigger_reason: "test".to_string(),
            window_title: Some(title.to_string()),
            process_name: Some(process.to_string()),
            pid: None,
            cwd: None,
            nearest_frame_id: None,
            screen_rect_x: None,
            screen_rect_y: None,
            screen_rect_w: None,
            screen_rect_h: None,
        }
    }

    fn mk_ocr(frame_id: &str, text: &str, y: i32, x: i32) -> OcrHitFact {
        OcrHitFact {
            frame_id: frame_id.to_string(),
            text: text.to_string(),
            bbox_x1: x,
            bbox_y1: y,
            bbox_x2: x + 100,
            bbox_y2: y + 20,
            confidence: 0.9,
            source: "paddle".to_string(),
        }
    }

    /// RP-1: grep_screen returns address (segment_id/frame_id/ts/process/
    /// window_title/preview) and DOES NOT include confidence / bbox /
    /// matched_excerpts.
    #[test]
    fn grep_screen_returns_address_not_summary() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        // Seed: 1 window event, 1 segment, 1 frame tied to event, 1 OCR row.
        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let we = mk_window_event(1_000, "code.exe", "reactor.rs - VS Code");
        let we_id = we.event_id.clone();
        tx.send(WriteRequest::AppendWindowEvents(vec![we])).unwrap();

        let seg = SegmentFact {
            segment_id: "seg_grep".to_string(),
            started_at_ms: 1_000,
            ended_at_ms: 2_000,
            main_process_name: Some("code.exe".to_string()),
            window_titles_json: "[\"reactor.rs - VS Code\"]".to_string(),
            frame_count: 1,
        };
        tx.send(WriteRequest::UpsertSegment(seg)).unwrap();

        let f = mk_frame(1_500, "seg_grep", Some(we_id));
        let fid = f.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f])).unwrap();

        tx.send(WriteRequest::AppendOcrHits(vec![mk_ocr(
            &fid,
            "Cleaning CPA Project and Visualizations",
            0,
            0,
        )]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        // Drive the reader directly (handler is just JSON shaping).
        let reader = ScreenMemoryReader::new(&db_path);
        let rows = reader.grep_screen("Cleaning", None, None, 20).unwrap();
        assert_eq!(rows.len(), 1, "must hit the OCR row");

        // Convert to the JSON shape the handler emits and confirm fields.
        let m: GrepMatch = rows[0].clone().into();
        let json = serde_json::to_value(&m).unwrap();
        let obj = json.as_object().expect("object");

        // Required address fields
        for key in [
            "segment_id",
            "frame_id",
            "ts_ms",
            "process",
            "window_title",
            "preview",
        ] {
            assert!(
                obj.contains_key(key),
                "GrepMatch must contain field '{}'; json={}",
                key,
                json
            );
        }
        // Forbidden noise fields
        for forbidden in ["confidence", "bbox", "matched_excerpts", "matched_text"] {
            assert!(
                !obj.contains_key(forbidden),
                "GrepMatch must NOT contain field '{}'; json={}",
                forbidden,
                json
            );
        }

        assert_eq!(obj["segment_id"], "seg_grep");
        assert_eq!(obj["frame_id"], fid.as_str());
        assert_eq!(obj["process"], "code.exe");
        assert_eq!(obj["window_title"], "reactor.rs - VS Code");
        assert_eq!(obj["preview"], "Cleaning CPA Project and Visualizations");
    }

    #[test]
    fn grep_screen_recent_wildcard_clamps_large_limit() {
        assert_eq!(grep_screen_limit("*", Some(50)), 12);
        assert_eq!(grep_screen_limit(" * ", Some(100)), 12);
    }

    #[test]
    fn grep_screen_search_keeps_higher_limit() {
        assert_eq!(grep_screen_limit("Rust", Some(50)), 50);
        assert_eq!(grep_screen_limit("Rust", Some(500)), 100);
    }

    #[test]
    fn grep_screen_zero_limit_promotes_to_one() {
        assert_eq!(grep_screen_limit("*", Some(0)), 1);
        assert_eq!(grep_screen_limit("Rust", Some(0)), 1);
    }

    /// RP-1: read_screen with frame_id returns ALL OCR rows for the frame,
    /// joined by `\n` in `(y, x)` order — no filtering, no truncation.
    #[test]
    fn read_screen_frame_returns_full_ocr_joined_by_newline() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let we = mk_window_event(0, "code.exe", "Editor");
        let we_id = we.event_id.clone();
        tx.send(WriteRequest::AppendWindowEvents(vec![we])).unwrap();

        let f = mk_frame(1_111, "seg_one", Some(we_id));
        let fid = f.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f])).unwrap();

        // 5 OCR rows with mixed (y, x) — including a 1-char "fragment"
        // that MUST still appear in the output (no filtering).
        let hits = vec![
            mk_ocr(&fid, "third middle", 200, 50),
            mk_ocr(&fid, "first top", 0, 100),
            mk_ocr(&fid, "second top-left", 0, 0),
            mk_ocr(&fid, "x", 100, 200), // single-character fragment
            mk_ocr(&fid, "fourth bottom", 300, 0),
        ];
        tx.send(WriteRequest::AppendOcrHits(hits)).unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let frame_full = reader.read_frame_full(&fid).unwrap().expect("frame");

        // Order: y ASC then x ASC, all 5 lines, joined with \n.
        let expected = "second top-left\nfirst top\nx\nthird middle\nfourth bottom";
        assert_eq!(frame_full.ocr_full_text, expected);
        assert_eq!(frame_full.process, "code.exe");
        assert_eq!(frame_full.window_title, "Editor");
        assert_eq!(frame_full.ts_ms, 1_111);

        // Single-character row must be present (no confidence filter).
        assert!(
            frame_full.ocr_full_text.split('\n').any(|l| l == "x"),
            "1-char OCR row must NOT be filtered: {}",
            frame_full.ocr_full_text
        );
    }

    /// RP-1: read_screen with segment_id returns every frame in the segment
    /// with full OCR — no frames dropped, no per-frame summaries.
    #[test]
    fn read_screen_segment_returns_all_frames_unfiltered() {
        let db_path = temp_db_path();
        ensure_schema(&db_path).unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();

        let we1 = mk_window_event(1_000, "code.exe", "A.rs");
        let we2 = mk_window_event(2_500, "chrome.exe", "Stack Overflow");
        let we1_id = we1.event_id.clone();
        let we2_id = we2.event_id.clone();
        tx.send(WriteRequest::AppendWindowEvents(vec![we1, we2]))
            .unwrap();

        let seg_id = "seg_three_frames";
        let seg = SegmentFact {
            segment_id: seg_id.to_string(),
            started_at_ms: 1_000,
            ended_at_ms: 3_000,
            main_process_name: Some("code.exe".to_string()),
            window_titles_json: "[\"A.rs\",\"Stack Overflow\"]".to_string(),
            frame_count: 3,
        };
        tx.send(WriteRequest::UpsertSegment(seg)).unwrap();

        let f1 = mk_frame(1_000, seg_id, Some(we1_id.clone()));
        let f2 = mk_frame(2_000, seg_id, Some(we1_id));
        let f3 = mk_frame(3_000, seg_id, Some(we2_id));
        let f1_id = f1.frame_id.clone();
        let f2_id = f2.frame_id.clone();
        let f3_id = f3.frame_id.clone();
        tx.send(WriteRequest::AppendFrames(vec![f1, f2, f3]))
            .unwrap();

        // Per-frame OCR — vary line counts to prove no aggregation/dedup.
        tx.send(WriteRequest::AppendOcrHits(vec![
            mk_ocr(&f1_id, "alpha", 0, 0),
            mk_ocr(&f1_id, "beta", 50, 0),
            mk_ocr(&f2_id, "gamma", 0, 0),
            mk_ocr(&f3_id, "delta", 0, 0),
            mk_ocr(&f3_id, "epsilon", 50, 0),
            mk_ocr(&f3_id, "zeta", 100, 0),
        ]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let reader = ScreenMemoryReader::new(&db_path);
        let seg_full = reader.read_segment_full(seg_id).unwrap().expect("segment");

        assert_eq!(seg_full.segment_id, seg_id);
        assert_eq!(seg_full.frame_count, 3, "all 3 frames present");
        assert_eq!(seg_full.frames.len(), 3);
        assert_eq!(seg_full.from_ts_ms, 1_000);
        assert_eq!(seg_full.to_ts_ms, 3_000);

        // Distinct windows preserved.
        assert!(
            seg_full
                .windows
                .iter()
                .any(|w| w.process == "code.exe" && w.window_title == "A.rs"),
            "code.exe/A.rs window present"
        );
        assert!(
            seg_full
                .windows
                .iter()
                .any(|w| w.process == "chrome.exe" && w.window_title == "Stack Overflow"),
            "chrome.exe/Stack Overflow window present"
        );

        // Frame order preserved by ts ASC; per-frame OCR full text.
        assert_eq!(seg_full.frames[0].frame_id, f1_id);
        assert_eq!(seg_full.frames[0].ocr_full_text, "alpha\nbeta");
        assert_eq!(seg_full.frames[1].frame_id, f2_id);
        assert_eq!(seg_full.frames[1].ocr_full_text, "gamma");
        assert_eq!(seg_full.frames[2].frame_id, f3_id);
        assert_eq!(seg_full.frames[2].ocr_full_text, "delta\nepsilon\nzeta");

        // Window metadata propagates per-frame.
        assert_eq!(seg_full.frames[0].process, "code.exe");
        assert_eq!(seg_full.frames[0].window_title, "A.rs");
        assert_eq!(seg_full.frames[2].process, "chrome.exe");
        assert_eq!(seg_full.frames[2].window_title, "Stack Overflow");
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
