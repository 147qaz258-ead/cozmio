//! OCR runner: processes pending frames via Windows native text extraction.
//!
//! Uses a two-tier strategy per frame:
//!   1. UI Automation (UIA) — reads structured text from the foreground window's
//!      accessibility tree. Zero recognition errors, line-level output, 200ms timeout.
//!   2. Windows.Media.Ocr (WinOCR) — bitmap OCR fallback for windows where UIA
//!      is unavailable. Also line-level output (OcrLine), no word fragmentation.
//!
//! OCR failure MUST NOT block frame writing — if both engines fail, the frame is
//! marked "failed" and the pipeline continues.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Recover from a poisoned Mutex by logging the panic and taking the
/// guard anyway.  A poisoned mutex means another thread panicked while
/// holding the lock — the data is still readable, just potentially
/// inconsistent.  For OCR queue/status this is safe: worst case we
/// process a stale frame or report a slightly wrong counter, which is
/// far better than propagating the panic and crashing the app.
fn lock_recover<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::warn!(
                "[OcrRunner] Mutex poisoned (another thread panicked), \
                 recovering guard to keep OCR pipeline running"
            );
            poisoned.into_inner()
        }
    }
}

use chrono;

use crate::capture::ocr_error_log;
use crate::capture::uia_text;
use crate::capture::win_ocr;
use crate::storage::reader::ScreenMemoryReader;
use crate::storage::writer::WriteRequest;
use crate::types::{FrameFact, OcrHitFact};
use cozmio_core::{get_all_windows, work_area_for_rect, Rect};

/// Maximum pending OCR jobs held in memory. At 1 fps this gives roughly two
/// minutes of backlog before old jobs are skipped.
const OCR_QUEUE_CAPACITY: usize = 120;

/// When the pending queue exceeds this fraction of OCR_QUEUE_CAPACITY,
/// older pending frames are dropped to make room for the latest frame.
/// This ensures the OCR backlog represents current world state rather
/// than spending minutes processing stale frames. At 120 capacity,
/// threshold = 60 frames.
///
/// RP-4: Changed from "skip new frames" to "drop stale pending, keep latest".
const OCR_SKIP_THRESHOLD_NUM: usize = 1;
const OCR_SKIP_THRESHOLD_DEN: usize = 2; // 50% of capacity

/// When the freshness policy activates (queue >= threshold), drop older
/// pending frames until only this many remain before enqueueing the new
/// frame. This is a mechanical constant representing "keep the most
/// recent N frames" — not a content-based importance filter.
///
/// At 120 capacity: FRESH_WINDOW = 12. RP-4.
const OCR_FRESH_WINDOW_FRACTION_NUM: usize = 1;
const OCR_FRESH_WINDOW_FRACTION_DEN: usize = 10; // 10% of capacity

const OCR_WORKER_POLL_INTERVAL: Duration = Duration::from_millis(100);
const FFMPEG_EXTRACT_TIMEOUT: Duration = Duration::from_secs(10);

/// Startup grace window during which a "MP4 file not found" resolve error is
/// logged at trace level instead of warn.
///
/// Why: when capture starts in mp4 mode, the frame catalog gets populated on
/// every captured frame (~1 fps), but the first mp4 segment isn't finalized
/// until segment rotation rolls it over (~5 min default). During that
/// window, OCR pulling a frame_id whose owning segment is still being
/// recorded sees "MP4 file not found" and would emit one warn per second.
/// That is noise, not a bug — the segment just hasn't been written yet.
///
/// We pick 60 s because the first segment is by far the worst offender (the
/// .tmp fallback in `resolve_image_path` covers most steady-state cases).
/// After 60 s, any "MP4 file not found" again warns normally so a real
/// missing-file regression is still visible.
const OCR_STARTUP_GRACE: Duration = Duration::from_secs(60);

/// Delay before retrying an OCR job whose backing MP4 is not readable yet.
/// This is a media lifecycle retry, not a content filter: the frame remains
/// pending and can still become OCR text once the segment is finalized.
const MP4_MEDIA_PENDING_RETRY_DELAY: Duration = Duration::from_secs(5);

/// Upper bound for MP4 media-pending retries. 120 * 5s = 10 minutes, enough
/// to cover one normal 5-minute segment plus Windows rename/finalize lag.
const MP4_MEDIA_PENDING_MAX_DEFERS: u8 = 120;

/// RP-9: OCR status value for frames dropped because the queue was full or
/// the freshness policy evicted them. Distinct from "failed" (real OCR error)
/// so that consumers can distinguish queue pressure from engine failures.
const OCR_STATUS_SKIPPED_QUEUE_FULL: &str = "skipped_queue_full";

/// OCR status for frames skipped because no OCR engine is available
/// (neither en-US nor zh-Hans-CN language pack installed).
const OCR_STATUS_SKIPPED_NO_ENGINE: &str = "skipped_no_engine";

/// How long to wait before retrying OCR engine creation after a failure.
const ENGINE_CREATE_RETRY_INTERVAL: std::time::Duration = std::time::Duration::from_secs(30);

/// Mind: dHash itself stays — it is a 64-bit perceptual hash, a Bronze §2
/// mechanical derivation of pixel data. What we removed (WIRE-03,
/// mainline-wiring-fixes-design §3.3) is the threshold "≤ 5 bits ≈ same
/// frame" that decided what counts as a duplicate. Strict equality is the
/// only purely mechanical comparison we can apply here; any ε > 0 tolerance
/// is a semantic call and belongs to the model layer.

#[derive(Debug, Clone, Default)]
pub struct OcrFrameTiming {
    pub image_prepare_ms: f64,
    pub predict_ms: f64,
    pub parse_ms: f64,
    pub total_ms: f64,
}

#[derive(Debug, Clone)]
pub struct OcrRunnerStatus {
    pub queue_length: usize,
    pub total_enqueued: u64,
    pub completed: u64,
    pub failed: u64,
    pub media_pending_deferred: u64,
    pub skipped: u64,
    pub dropped_due_queue_full: u64,
    /// RP-9: Frames marked skipped_queue_full (queue drop, not OCR engine failure).
    pub skipped_queue_full: u64,
    /// Frames skipped because no OCR engine is available (neither en-US nor
    /// zh-Hans-CN language pack installed).
    pub skipped_no_engine: u64,
    pub last_success_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub worker_running: bool,
    pub engine: String,
    pub latency_samples: Vec<OcrFrameTiming>,
    /// Total OCR hit rows written to DB (RP-3).
    pub ocr_hits_written: u64,
    /// Frame ID of last successful OCR (RP-3).
    pub last_success_frame_id: Option<String>,
}

impl Default for OcrRunnerStatus {
    fn default() -> Self {
        Self {
            queue_length: 0,
            total_enqueued: 0,
            completed: 0,
            failed: 0,
            media_pending_deferred: 0,
            skipped: 0,
            dropped_due_queue_full: 0,
            skipped_queue_full: 0,
            skipped_no_engine: 0,
            last_success_at_ms: None,
            last_error: None,
            worker_running: false,
            engine: String::new(),
            latency_samples: Vec::new(),
            ocr_hits_written: 0,
            last_success_frame_id: None,
        }
    }
}

impl OcrRunnerStatus {
    fn from_engine(engine: &str) -> Self {
        let mut s = Self::default();
        s.engine = engine.to_string();
        s
    }
}

#[derive(Default)]
struct OcrQueueState {
    pending: VecDeque<OcrJob>,
    shutdown_requested: bool,
    shutdown_deadline: Option<Instant>,
}

#[derive(Default)]
struct OcrQueue {
    state: Mutex<OcrQueueState>,
    wake: Condvar,
}

struct OcrWorkerCore {
    videos_dir: PathBuf,
    db_path: PathBuf,
    /// RP-9: screen_memory directory (parent of videos_dir) for ocr_errors.jsonl.
    screen_memory_dir: PathBuf,
    writer_tx: mpsc::Sender<WriteRequest>,
    /// Perceptual hash of the last frame that was actually OCR'd.
    /// Used for change detection: if the next frame's hash is similar enough,
    /// OCR is skipped and the frame is marked "done" without daemon interaction.
    prev_frame_hash: Option<u64>,
    /// Frame id that produced prev_frame_hash via a successful OCR run.
    prev_ocr_frame_id: Option<String>,
    /// Wall-clock instant when the worker thread started. Used by
    /// `is_mp4_not_found_grace_active` to demote "MP4 file not found"
    /// warnings to traces during the startup grace window — see
    /// `OCR_STARTUP_GRACE`.
    started_at: Instant,
    /// RP-7: Cached dual-engine pair (en-US + zh-Hans-CN) for WinOCR.
    /// Created once at worker start, reused for all frames.
    ocr_engine_pair: Option<win_ocr::OcrEnginePair>,
    /// When engine creation last failed. Avoids retrying every frame:
    /// we wait 30 seconds before retrying.
    engine_create_failed_at: Option<Instant>,
    /// If both en-US and zh-Hans-CN are unavailable, set to true permanently.
    /// Skips all OCR processing and marks frames as skipped_no_engine.
    engine_permanently_unavailable: bool,
}

impl OcrWorkerCore {
    /// Extract text from a frame: try UIA first, fall back to WinOCR.
    fn extract_text(
        &mut self,
        frame: &FrameFact,
        source_region: &OcrSourceRegion,
    ) -> Result<Vec<OcrHitFact>, String> {
        if let Some(ref event_id) = frame.window_event_id {
            if let Some(hwnd) = self.resolve_hwnd_from_window_event(event_id) {
                if let Some(uia_lines) = uia_text::extract_uia_text(hwnd) {
                    log::debug!(
                        "[OcrRunner] UIA text extracted for frame {} ({} lines)",
                        frame.frame_id,
                        uia_lines.len()
                    );
                    let hits = uia_text::uia_lines_to_ocr_hits(&uia_lines, &frame.frame_id);
                    return Ok(offset_hits_to_full_frame(
                        hits,
                        source_region.rect_x,
                        source_region.rect_y,
                    ));
                }
                log::debug!(
                    "[OcrRunner] UIA unavailable for frame {}, fallback WinOCR",
                    frame.frame_id
                );
            }
        }

        match self.run_win_ocr(&source_region.ocr_image_path, &frame.frame_id) {
            Ok(hits) => {
                log::debug!(
                    "[OcrRunner] WinOCR extracted {} hits for frame {}",
                    hits.len(),
                    frame.frame_id
                );
                Ok(offset_hits_to_full_frame(
                    hits,
                    source_region.rect_x,
                    source_region.rect_y,
                ))
            }
            Err(e) => {
                // Problem 6: Frame-level WinOCR failure is DEBUG, not WARN.
                // The engine creation failure already logged WARN once.
                log::debug!(
                    "[OcrRunner] WinOCR failed for frame {}: {e}",
                    frame.frame_id
                );
                Err(e)
            }
        }
    }

    /// Run WinOCR using the cached dual-engine pair.
    ///
    /// Implements backoff and permanent-unavailable logic:
    /// - If `engine_permanently_unavailable` is true, return immediately (no
    ///   engine exists, no point retrying).
    /// - If the engine pair is cached, use it directly.
    /// - If creation failed recently (< 30s ago), skip the retry.
    /// - Otherwise, attempt creation. On success, cache the pair. On failure,
    ///   record the time and set `engine_permanently_unavailable` if both
    ///   language packs are missing.
    ///
    /// No legacy fallback: the old `win_ocr_recognize()` path that re-created
    /// the engine pair on every call has been removed — it caused double
    /// creation attempts, double logging, and double CPU waste per frame.
    fn run_win_ocr(
        &mut self,
        image_path: &Path,
        frame_id: &str,
    ) -> Result<Vec<OcrHitFact>, String> {
        // Problem 3: Both engines permanently unavailable — skip everything.
        if self.engine_permanently_unavailable {
            return Err("OCR engine permanently unavailable (no language pack)".to_string());
        }

        // Use cached engine pair if available.
        if let Some(ref pair) = self.ocr_engine_pair {
            return pair.recognize(image_path, frame_id);
        }

        // Problem 2: Backoff — don't retry engine creation every frame.
        if let Some(failed_at) = self.engine_create_failed_at {
            if failed_at.elapsed() < ENGINE_CREATE_RETRY_INTERVAL {
                return Err(format!(
                    "OCR engine creation on cooldown (retry in {:.0}s)",
                    (ENGINE_CREATE_RETRY_INTERVAL - failed_at.elapsed()).as_secs_f64()
                ));
            }
            // Cooldown expired — allow one retry attempt below.
        }

        // Attempt engine creation.
        match win_ocr::create_engine_pair() {
            Ok(pair) => {
                log::info!("[OcrRunner] WinOCR engine pair created successfully");
                self.ocr_engine_pair = Some(pair);
                self.engine_create_failed_at = None;
                // Use the newly created pair.
                self.ocr_engine_pair
                    .as_ref()
                    .unwrap()
                    .recognize(image_path, frame_id)
            }
            Err(e) => {
                // Problem 3: If the error indicates no language pack at all,
                // mark permanently unavailable so we never retry.
                if e.contains("no OCR language pack available") {
                    log::warn!(
                        "[OcrRunner] WinOCR permanently unavailable: {e} — \
                         all future frames will be marked skipped_no_engine"
                    );
                    self.engine_permanently_unavailable = true;
                } else {
                    // Transient failure — record time for backoff.
                    log::warn!(
                        "[OcrRunner] WinOCR engine pair creation failed: {e} — \
                         retrying in {}s",
                        ENGINE_CREATE_RETRY_INTERVAL.as_secs()
                    );
                    self.engine_create_failed_at = Some(Instant::now());
                }
                Err(e)
            }
        }
    }

    /// Resolve an hwnd from a window event ID by matching process_name + screen_rect
    /// against the currently visible windows.
    fn resolve_hwnd_from_window_event(&self, event_id: &str) -> Option<isize> {
        let reader = ScreenMemoryReader::new(&self.db_path);
        let (rect, process) = match reader.window_event_rect_and_process(event_id) {
            Ok(Some((rect, process))) => (rect, process),
            _ => return None,
        };
        let (ex, ey, ew, eh) = rect;
        let windows = get_all_windows().ok()?;
        windows.iter().find_map(|w| {
            if !w.is_visible {
                return None;
            }
            if let Some(ref pn) = process {
                if !w.process_name.eq_ignore_ascii_case(pn) {
                    return None;
                }
            }
            let dx = (w.rect.x as i64 - ex as i64).unsigned_abs();
            let dy = (w.rect.y as i64 - ey as i64).unsigned_abs();
            let dw = (w.rect.width as i64 - ew as i64).unsigned_abs();
            let dh = (w.rect.height as i64 - eh as i64).unsigned_abs();
            if dx < 20 && dy < 20 && dw < 20 && dh < 20 {
                Some(w.hwnd as isize)
            } else {
                None
            }
        })
    }

    fn resolve_ocr_source_region(
        &self,
        frame: &FrameFact,
        full_image_path: &Path,
    ) -> OcrSourceRegion {
        let full = image::open(full_image_path);
        let (image_w, image_h) = match full.as_ref() {
            Ok(img) => (img.width() as i32, img.height() as i32),
            Err(_) => (0, 0),
        };

        let fallback = |reason: &str| OcrSourceRegion {
            ocr_image_path: full_image_path.to_path_buf(),
            rect_x: 0,
            rect_y: 0,
            rect_w: image_w,
            rect_h: image_h,
            reason: reason.to_string(),
        };

        let Some(event_id) = frame.window_event_id.as_deref() else {
            return fallback("fullscreen_no_window_link");
        };

        let (rect, frame_process) =
            match ScreenMemoryReader::new(&self.db_path).window_event_rect_and_process(event_id) {
                Ok(Some((rect, process))) => (rect, process),
                Ok(None) => return fallback("fullscreen_no_window_link"),
                Err(e) => {
                    log::warn!(
                        "[OcrRunner] window rect lookup failed for frame {} event {}: {}",
                        frame.frame_id,
                        event_id,
                        e
                    );
                    return fallback("fallback_error");
                }
            };

        let Ok(img) = full else {
            return fallback("fallback_error");
        };
        let (mut x, mut y, mut w, mut h, reason) = normalize_ocr_rect(rect, image_w, image_h);
        x = x.clamp(0, image_w.saturating_sub(1));
        y = y.clamp(0, image_h.saturating_sub(1));
        w = w.min(image_w - x).max(0);
        h = h.min(image_h - y).max(0);
        if w <= 0 || h <= 0 {
            return fallback("fallback_error");
        }
        if rect_too_small_for_ocr((x, y, w, h), image_w, image_h) {
            return fallback("fullscreen_window_rect_too_small");
        }

        let tmp_dir = std::env::temp_dir().join("cozmio_ocr_roi");
        let _ = std::fs::create_dir_all(&tmp_dir);
        let crop_path = tmp_dir.join(format!("{}_active_window.png", frame.frame_id));
        let mut cropped = img
            .crop_imm(x as u32, y as u32, w as u32, h as u32)
            .to_rgb8();
        let self_mask_count =
            mask_self_window_overlays(&mut cropped, x, y, frame_process.as_deref());
        if self_mask_count > 0 {
            log::debug!(
                "[OcrRunner] masked {} self-window overlay(s) for frame {}",
                self_mask_count,
                frame.frame_id
            );
        }
        match cropped.save(&crop_path) {
            Ok(_) => OcrSourceRegion {
                ocr_image_path: crop_path,
                rect_x: x,
                rect_y: y,
                rect_w: w,
                rect_h: h,
                reason: if self_mask_count > 0 {
                    format!("{reason}_self_masked")
                } else {
                    reason
                },
            },
            Err(e) => {
                log::warn!(
                    "[OcrRunner] active-window crop save failed for frame {}: {}",
                    frame.frame_id,
                    e
                );
                fallback("fallback_error")
            }
        }
    }

    fn resolve_image_path(&self, frame: &FrameFact) -> Result<PathBuf, String> {
        match frame.storage_kind.as_str() {
            "jpeg_sequence" => {
                let frame_index = (frame.offset_ms / 1000) as u32 + 1;
                let filename = format!("{:06}.jpg", frame_index);
                let path = self.videos_dir.join(&frame.video_path).join(&filename);
                if path.exists() {
                    Ok(path)
                } else {
                    Err(format!("JPEG frame not found: {}", path.display()))
                }
            }
            "mp4" => {
                let mp4_path = self.videos_dir.join(&frame.video_path);
                let mp4_path = if mp4_path.exists() {
                    mp4_path
                } else {
                    let tmp_path = mp4_path.with_extension("mp4.tmp");
                    if tmp_path.exists() {
                        tmp_path
                    } else {
                        return Err(format!("MP4 file not found: {}", mp4_path.display()));
                    }
                };

                let tmp_dir = std::env::temp_dir().join("cozmio_ocr");
                let _ = std::fs::create_dir_all(&tmp_dir);
                let tmp_path = tmp_dir.join(format!("{}.jpg", frame.frame_id));

                let offset_secs = frame.offset_ms as f64 / 1000.0;
                let mut ffmpeg_cmd = Command::new("ffmpeg");
                ffmpeg_cmd
                    .args([
                        "-y",
                        "-ss",
                        &offset_secs.to_string(),
                        "-i",
                        mp4_path.to_str().unwrap_or(""),
                        "-frames:v",
                        "1",
                        "-q:v",
                        "2",
                        tmp_path.to_str().unwrap_or(""),
                    ])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                #[cfg(windows)]
                ffmpeg_cmd.creation_flags(CREATE_NO_WINDOW);
                let child = ffmpeg_cmd
                    .spawn()
                    .map_err(|e| format!("ffmpeg failed to spawn: {e}"))?;

                let status = wait_with_timeout(child, FFMPEG_EXTRACT_TIMEOUT);
                let Some(status) = status else {
                    log::warn!(
                        "[OcrRunner] ffmpeg frame extraction timed out after {}s for frame {}",
                        FFMPEG_EXTRACT_TIMEOUT.as_secs(),
                        frame.frame_id
                    );
                    return capture_live_screenshot_to_temp(frame);
                };

                if !status.success() || !tmp_path.exists() {
                    return capture_live_screenshot_to_temp(frame);
                }

                Ok(tmp_path)
            }
            other => Err(format!("unknown storage_kind: {other}")),
        }
    }
}

fn wait_with_timeout(mut child: Child, timeout: Duration) -> Option<std::process::ExitStatus> {
    let start = std::time::Instant::now();
    let poll = Duration::from_millis(50);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Ok(None) => {
                if start.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
                std::thread::sleep(poll);
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    }
}

impl Drop for OcrWorkerCore {
    fn drop(&mut self) {}
}

#[derive(Debug, Clone)]
struct OcrJob {
    frame: FrameFact,
    image_path_override: Option<PathBuf>,
    defer_count: u8,
    ready_at: Instant,
}

#[derive(Debug, Clone)]
struct OcrSourceRegion {
    ocr_image_path: PathBuf,
    rect_x: i32,
    rect_y: i32,
    rect_w: i32,
    rect_h: i32,
    reason: String,
}

fn normalize_ocr_rect(
    rect: (i32, i32, i32, i32),
    image_w: i32,
    image_h: i32,
) -> (i32, i32, i32, i32, String) {
    let (x, y, w, h) = rect;
    if rect_extends_beyond_image(rect, image_w, image_h) {
        let window_rect = Rect {
            x,
            y,
            width: w.max(0) as u32,
            height: h.max(0) as u32,
        };
        if let Some(work_area) = work_area_for_rect(&window_rect) {
            let work = (
                work_area.x,
                work_area.y,
                work_area.width.min(i32::MAX as u32) as i32,
                work_area.height.min(i32::MAX as u32) as i32,
            );
            if let Some(clipped) = clip_rect_to_image(work, image_w, image_h) {
                return (
                    clipped.0,
                    clipped.1,
                    clipped.2,
                    clipped.3,
                    "active_window_work_area".to_string(),
                );
            }
        }
    }
    (x, y, w, h, "active_window".to_string())
}

fn rect_extends_beyond_image(rect: (i32, i32, i32, i32), image_w: i32, image_h: i32) -> bool {
    let (x, y, w, h) = rect;
    x < 0 || y < 0 || x.saturating_add(w) > image_w || y.saturating_add(h) > image_h
}

fn rect_too_small_for_ocr(rect: (i32, i32, i32, i32), image_w: i32, image_h: i32) -> bool {
    let (_, _, w, h) = rect;
    if image_w <= 0 || image_h <= 0 || w <= 0 || h <= 0 {
        return true;
    }
    let area = i64::from(w) * i64::from(h);
    let image_area = i64::from(image_w) * i64::from(image_h);
    h < 160 || w < 240 || area * 100 < image_area * 8
}

fn clip_rect_to_image(
    rect: (i32, i32, i32, i32),
    image_w: i32,
    image_h: i32,
) -> Option<(i32, i32, i32, i32)> {
    let (mut x, mut y, mut w, mut h) = rect;
    x = x.clamp(0, image_w);
    y = y.clamp(0, image_h);
    w = w.min(image_w - x).max(0);
    h = h.min(image_h - y).max(0);
    if w > 0 && h > 0 {
        Some((x, y, w, h))
    } else {
        None
    }
}

fn mask_self_window_overlays(
    image: &mut image::RgbImage,
    crop_x: i32,
    crop_y: i32,
    frame_process: Option<&str>,
) -> usize {
    let own_process = match std::env::current_exe()
        .ok()
        .and_then(|p| p.file_name().map(|s| s.to_string_lossy().to_string()))
    {
        Some(name) if !name.is_empty() => name,
        _ => return 0,
    };

    if frame_process
        .map(|p| p.eq_ignore_ascii_case(&own_process))
        .unwrap_or(false)
    {
        return 0;
    }

    let windows = match get_all_windows() {
        Ok(windows) => windows,
        Err(e) => {
            log::debug!("[OcrRunner] self-window overlay scan failed: {}", e);
            return 0;
        }
    };

    let mut masked = 0;
    let image_w = image.width() as i32;
    let image_h = image.height() as i32;
    for window in windows {
        if !window.is_visible || !window.process_name.eq_ignore_ascii_case(&own_process) {
            continue;
        }
        let wx1 = window.rect.x.saturating_sub(crop_x).saturating_sub(4);
        let wy1 = window.rect.y.saturating_sub(crop_y).saturating_sub(4);
        let wx2 = window
            .rect
            .x
            .saturating_add(window.rect.width.min(i32::MAX as u32) as i32)
            .saturating_sub(crop_x)
            .saturating_add(4);
        let wy2 = window
            .rect
            .y
            .saturating_add(window.rect.height.min(i32::MAX as u32) as i32)
            .saturating_sub(crop_y)
            .saturating_add(4);

        let x1 = wx1.clamp(0, image_w);
        let y1 = wy1.clamp(0, image_h);
        let x2 = wx2.clamp(0, image_w);
        let y2 = wy2.clamp(0, image_h);
        if x2 <= x1 || y2 <= y1 {
            continue;
        }

        for yy in y1..y2 {
            for xx in x1..x2 {
                image.put_pixel(xx as u32, yy as u32, image::Rgb([255, 255, 255]));
            }
        }
        masked += 1;
    }
    masked
}

/// Runner that accepts OCR jobs and delegates slow OCR work to a background
/// worker thread.
pub struct OcrRunner {
    videos_dir: PathBuf,
    db_path: PathBuf,
    writer_tx: mpsc::Sender<WriteRequest>,
    queue: Arc<OcrQueue>,
    status: Arc<Mutex<OcrRunnerStatus>>,
    worker: Option<JoinHandle<()>>,
    worker_done_rx: Option<mpsc::Receiver<()>>,
    available: bool,
}

impl OcrRunner {
    /// Create a new OcrRunner using default env-var-based config.
    pub fn new(videos_dir: PathBuf, writer_tx: mpsc::Sender<WriteRequest>) -> Self {
        Self::new_with_config(videos_dir, writer_tx, None)
    }

    pub fn new_with_config(
        videos_dir: PathBuf,
        writer_tx: mpsc::Sender<WriteRequest>,
        ocr_config: Option<&crate::config::OcrConfig>,
    ) -> Self {
        if let Some(cfg) = ocr_config {
            log::info!(
                "[OcrRunner] created with config: backend_id={}, confidence_floor={}",
                cfg.backend_id,
                cfg.confidence_floor_for_world
            );
        }
        let db_path = videos_dir
            .parent()
            .map(|p| p.join("db").join("screen_memory.db"))
            .unwrap_or_else(|| videos_dir.join("db").join("screen_memory.db"));
        let status = OcrRunnerStatus::from_engine("uia+winocr");
        Self {
            videos_dir,
            db_path,
            writer_tx,
            queue: Arc::new(OcrQueue::default()),
            status: Arc::new(Mutex::new(status)),
            worker: None,
            worker_done_rx: None,
            available: true,
        }
    }

    pub fn is_available(&self) -> bool {
        self.available
    }

    pub fn kill_orphan_daemons(&self) {
        // No-op: daemon infrastructure removed. Kept for API compat.
    }

    pub fn start_worker(&mut self) -> bool {
        if !self.is_available() {
            return false;
        }

        if matches!(self.worker.as_ref(), Some(worker) if !worker.is_finished()) {
            return true;
        }

        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }

        {
            let mut state = lock_recover(&self.queue.state);
            state.shutdown_requested = false;
            state.shutdown_deadline = None;
        }

        {
            let mut status = lock_recover(&self.status);
            status.worker_running = true;
            status.queue_length = self.pending_count();
            status.engine = "uia+winocr".to_string();
        }

        let queue = Arc::clone(&self.queue);
        let status = Arc::clone(&self.status);
        let videos_dir = self.videos_dir.clone();
        let db_path = self.db_path.clone();
        let writer_tx = self.writer_tx.clone();
        // RP-9: screen_memory_dir is the parent of videos_dir.
        let screen_memory_dir = videos_dir
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| videos_dir.clone());
        let (done_tx, done_rx) = mpsc::channel();

        self.worker = Some(std::thread::spawn(move || {
            let mut core = OcrWorkerCore {
                videos_dir,
                db_path,
                screen_memory_dir,
                writer_tx,
                prev_frame_hash: None,
                prev_ocr_frame_id: None,
                started_at: Instant::now(),
                ocr_engine_pair: None,
                engine_create_failed_at: None,
                engine_permanently_unavailable: false,
            };
            run_worker_loop(&mut core, queue, Arc::clone(&status));
            if let Ok(mut s) = status.lock() {
                s.worker_running = false;
            }
            let _ = done_tx.send(());
        }));
        self.worker_done_rx = Some(done_rx);
        true
    }

    /// Enqueue a frame for OCR processing.
    ///
    /// If OCR is unavailable, immediately marks the frame as "failed" and
    /// sends the updated frame via the writer channel. Queue-dropped frames
    /// are marked "skipped_queue_full" (RP-9).
    pub fn enqueue(&mut self, mut frame: FrameFact) {
        log::debug!("[OcrRunner] enqueue called for frame {}", frame.frame_id);

        if !self.is_available() {
            log::warn!(
                "[OcrRunner] enqueue rejected for frame {}: OCR backend unavailable",
                frame.frame_id
            );
            frame.ocr_status = "failed".to_string();
            let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
            if let Ok(mut status) = self.status.lock() {
                status.failed += 1;
                status.last_error = Some("ocr backend unavailable at enqueue".to_string());
            }
            return;
        }

        let skip_threshold = OCR_QUEUE_CAPACITY * OCR_SKIP_THRESHOLD_NUM / OCR_SKIP_THRESHOLD_DEN;
        let fresh_window =
            OCR_QUEUE_CAPACITY * OCR_FRESH_WINDOW_FRACTION_NUM / OCR_FRESH_WINDOW_FRACTION_DEN;

        let image_path_override = if frame.storage_kind == "mp4" {
            match capture_live_screenshot_to_temp(&frame) {
                Ok(path) => Some(path),
                Err(e) => {
                    log::warn!(
                        "[OcrRunner] live OCR image capture failed for frame {}; falling back to recorded media: {}",
                        frame.frame_id,
                        e
                    );
                    None
                }
            }
        } else {
            None
        };
        let job = OcrJob {
            frame,
            image_path_override,
            defer_count: 0,
            ready_at: Instant::now(),
        };

        let frame_id_for_log = job.frame.frame_id.clone();
        let mut dropped_frames: Vec<FrameFact> = Vec::new();
        let queue_len = {
            let mut state = lock_recover(&self.queue.state);
            if state.shutdown_requested {
                let mut dropped = job.frame;
                dropped.ocr_status = OCR_STATUS_SKIPPED_QUEUE_FULL.to_string();
                dropped_frames.push(dropped);
                state.pending.len()
            } else if state.pending.len() >= skip_threshold {
                // RP-4: Queue is building up (OCR throughput < capture rate).
                // Drop older pending frames to keep only the most recent
                // `fresh_window` frames, then enqueue the new (latest) frame.
                // This ensures the OCR backlog represents current world state.
                let drop_count = state.pending.len().saturating_sub(fresh_window);
                for _ in 0..drop_count {
                    if let Some(old_job) = state.pending.pop_front() {
                        let mut old_frame = old_job.frame;
                        old_frame.ocr_status = OCR_STATUS_SKIPPED_QUEUE_FULL.to_string();
                        dropped_frames.push(old_frame);
                    }
                }
                state.pending.push_back(job);
                let len = state.pending.len();
                self.queue.wake.notify_one();
                log::info!(
                    "[OcrRunner] freshness policy: dropped {} stale pending, \
                     enqueued frame {}, queue_len={}",
                    drop_count,
                    frame_id_for_log,
                    len
                );
                len
            } else {
                if state.pending.len() >= OCR_QUEUE_CAPACITY {
                    let old = state.pending.pop_front();
                    if let Some(job) = old {
                        let f = job.frame;
                        dropped_frames.push(f);
                    }
                }
                state.pending.push_back(job);
                let len = state.pending.len();
                self.queue.wake.notify_one();
                log::debug!(
                    "[OcrRunner] frame {} enqueued, queue_len={}",
                    frame_id_for_log,
                    len
                );
                len
            }
        };

        let dropped_count = dropped_frames.len() as u64;
        for mut dropped_frame in dropped_frames {
            // RP-9: All queue-dropped frames get skipped_queue_full, not "failed".
            dropped_frame.ocr_status = OCR_STATUS_SKIPPED_QUEUE_FULL.to_string();
            log::warn!(
                "[OcrRunner] dropping pending OCR job for frame {}: {}",
                dropped_frame.frame_id,
                if dropped_count > 1 {
                    "freshness policy drop"
                } else {
                    "queue full or shutting down"
                }
            );
            let _ = self
                .writer_tx
                .send(WriteRequest::AppendFrames(vec![dropped_frame]));
        }
        if dropped_count > 0 {
            if let Ok(mut status) = self.status.lock() {
                // RP-9: Increment skipped_queue_full instead of failed for queue drops.
                status.skipped_queue_full += dropped_count;
                status.dropped_due_queue_full += dropped_count;
                status.queue_length = queue_len;
            }
        }

        if let Ok(mut status) = self.status.lock() {
            status.total_enqueued += 1;
            status.queue_length = queue_len;
        }
    }

    /// Legacy synchronous drain surface. The capture supervisor must not call
    /// this; OCR work is now owned by the background worker.
    pub fn process_pending(&mut self) {
        self.start_worker();
    }

    /// Number of frames waiting to be processed.
    pub fn pending_count(&self) -> usize {
        lock_recover(&self.queue.state).pending.len()
    }

    pub fn status(&self) -> OcrRunnerStatus {
        let queue_length = self.pending_count();
        let mut status = lock_recover(&self.status).clone();
        status.queue_length = queue_length;
        if status.engine.is_empty() {
            status.engine = "uia+winocr".to_string();
        }
        status
    }

    /// Request the worker to drain pending jobs for at most `timeout`.
    /// Returns `true` if the worker exited before the timeout.
    pub fn flush_on_shutdown(&mut self, timeout: Duration) -> bool {
        {
            let mut state = lock_recover(&self.queue.state);
            state.shutdown_requested = true;
            state.shutdown_deadline = Some(Instant::now() + timeout);
            self.queue.wake.notify_all();
        }

        let Some(done_rx) = self.worker_done_rx.as_ref() else {
            return true;
        };

        match done_rx.recv_timeout(timeout) {
            Ok(()) => {
                if let Some(worker) = self.worker.take() {
                    let _ = worker.join();
                }
                self.worker_done_rx = None;
                true
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {
                log::warn!(
                    "[OcrRunner] OCR worker did not stop within {}s; shutdown continues",
                    timeout.as_secs()
                );
                false
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => true,
        }
    }
}

fn run_worker_loop(
    core: &mut OcrWorkerCore,
    queue: Arc<OcrQueue>,
    status: Arc<Mutex<OcrRunnerStatus>>,
) {
    log::info!("[OcrRunner] worker thread started");
    let mut processed_count = 0u64;
    let mut last_heartbeat = Instant::now();

    loop {
        // Heartbeat every 10 seconds so Phase 2 can see if the worker is
        // alive but starved (queue empty) vs. dead (thread exited/panicked).
        if last_heartbeat.elapsed() >= Duration::from_secs(10) {
            let queue_len = lock_recover(&queue.state).pending.len();
            log::info!(
                "[OcrRunner] worker heartbeat: processed={} queue_len={}",
                processed_count,
                queue_len
            );
            last_heartbeat = Instant::now();
        }

        let job = match pop_next_worker_job(&queue, &status, &core.writer_tx) {
            Some(job) => job,
            None => {
                log::info!(
                    "[OcrRunner] worker thread exiting (shutdown requested or queue closed), processed={} frames total",
                    processed_count
                );
                return;
            }
        };

        processed_count += 1;
        let frame = job.frame.clone();

        // ── Problem 3: Skip all processing if engine is permanently unavailable ──
        if core.engine_permanently_unavailable {
            let mut skip_frame = frame;
            skip_frame.ocr_status = OCR_STATUS_SKIPPED_NO_ENGINE.to_string();
            let _ = core
                .writer_tx
                .send(WriteRequest::AppendFrames(vec![skip_frame]));
            if let Ok(mut s) = status.lock() {
                s.skipped += 1;
                s.skipped_no_engine += 1;
            }
            continue;
        }

        // ── Change detection: skip OCR if screen content hasn't changed ──
        let image_path = match job
            .image_path_override
            .clone()
            .map(Ok)
            .unwrap_or_else(|| core.resolve_image_path(&frame))
        {
            Ok(p) => p,
            Err(e) => {
                let runner_age = core.started_at.elapsed();
                if should_defer_mp4_media_pending(&e, &frame, job.defer_count) {
                    let next_defer_count = job.defer_count.saturating_add(1);
                    if let Some(queue_len) =
                        requeue_media_pending_job(&queue, job, MP4_MEDIA_PENDING_RETRY_DELAY)
                    {
                        if should_suppress_resolve_warn(&e, runner_age, OCR_STARTUP_GRACE) {
                            log::trace!(
                                "[OcrRunner] image resolve deferred for {} during startup grace ({:.1}s elapsed, defer_count={}, queue_len={}): {e}",
                                frame.frame_id,
                                runner_age.as_secs_f64(),
                                next_defer_count,
                                queue_len
                            );
                        } else {
                            log::info!(
                                "[OcrRunner] image resolve deferred for {}: media pending (defer_count={}, queue_len={}): {e}",
                                frame.frame_id,
                                next_defer_count,
                                queue_len
                            );
                        }
                        if let Ok(mut s) = status.lock() {
                            s.media_pending_deferred += 1;
                            s.queue_length = queue_len;
                            s.last_error = Some(e);
                        }
                    } else {
                        log::warn!(
                            "[OcrRunner] image resolve failed during shutdown for {}: {e}",
                            frame.frame_id
                        );
                        let fid = frame.frame_id.clone();
                        mark_frame_failed(&core.writer_tx, frame);
                        ocr_error_log::write_ocr_error(
                            &ocr_error_log::OcrErrorEntry {
                                timestamp: now_rfc3339(),
                                frame_id: fid,
                                error_stage: "image_resolve".to_string(),
                                error_message: e.clone(),
                            },
                            &core.screen_memory_dir,
                        );
                        if let Ok(mut s) = status.lock() {
                            s.failed += 1;
                            s.last_error = Some(e);
                        }
                    }
                } else {
                    // Problem 4: "screenshot unchanged" is not an OCR engine error.
                    // It means the screen hasn't changed since the last capture —
                    // mark as skipped_duplicate, not failed, and don't write to
                    // ocr_errors.jsonl.
                    if e.contains("screenshot unchanged") {
                        let mut dup_frame = frame;
                        dup_frame.ocr_status = "skipped_duplicate".to_string();
                        dup_frame.ocr_inherited_from_frame_id = core.prev_ocr_frame_id.clone();
                        let _ = core
                            .writer_tx
                            .send(WriteRequest::AppendFrames(vec![dup_frame]));
                        if let Ok(mut s) = status.lock() {
                            s.skipped += 1;
                        }
                        continue;
                    }
                    log::warn!(
                        "[OcrRunner] image resolve failed for {}: {e}",
                        frame.frame_id
                    );
                    let fid = frame.frame_id.clone();
                    mark_frame_failed(&core.writer_tx, frame);
                    ocr_error_log::write_ocr_error(
                        &ocr_error_log::OcrErrorEntry {
                            timestamp: now_rfc3339(),
                            frame_id: fid,
                            error_stage: "image_resolve".to_string(),
                            error_message: e.clone(),
                        },
                        &core.screen_memory_dir,
                    );
                    if let Ok(mut s) = status.lock() {
                        s.failed += 1;
                        s.last_error = Some(e);
                    }
                }
                continue;
            }
        };

        let source_region = core.resolve_ocr_source_region(&frame, &image_path);
        let current_hash = compute_image_hash(&source_region.ocr_image_path);
        let is_duplicate = match (current_hash, core.prev_frame_hash) {
            (Some(cur), Some(prev)) => cur == prev,
            _ => false,
        };

        if is_duplicate {
            // Screen content unchanged — skip daemon call entirely.
            let mut dup_frame = frame;
            dup_frame.ocr_status = "skipped_duplicate".to_string();
            dup_frame.ocr_inherited_from_frame_id = core.prev_ocr_frame_id.clone();
            dup_frame.ocr_rect_x = Some(source_region.rect_x);
            dup_frame.ocr_rect_y = Some(source_region.rect_y);
            dup_frame.ocr_rect_w = Some(source_region.rect_w);
            dup_frame.ocr_rect_h = Some(source_region.rect_h);
            dup_frame.ocr_rect_reason = Some(source_region.reason);
            let _ = core
                .writer_tx
                .send(WriteRequest::AppendFrames(vec![dup_frame]));
            if let Ok(mut s) = status.lock() {
                s.skipped += 1;
            }
            continue;
        }

        // ── Content changed (or first frame) — extract text ──
        match core.extract_text(&frame, &source_region) {
            Ok(hits) => {
                // Update hash only on successful OCR so a failed frame
                // doesn't poison the "last good" reference.
                core.prev_frame_hash = current_hash;
                let frame_id_for_log = frame.frame_id.clone();
                core.prev_ocr_frame_id = Some(frame_id_for_log.clone());
                let hits_count = hits.len();
                let mut done_frame = frame;
                done_frame.ocr_status = if hits_count == 0 {
                    "done_no_text".to_string()
                } else {
                    "done".to_string()
                };
                done_frame.ocr_rect_x = Some(source_region.rect_x);
                done_frame.ocr_rect_y = Some(source_region.rect_y);
                done_frame.ocr_rect_w = Some(source_region.rect_w);
                done_frame.ocr_rect_h = Some(source_region.rect_h);
                done_frame.ocr_rect_reason = Some(source_region.reason);

                // Use atomic AppendFramesWithOcr so frames + ocr_lines are
                // committed in the same transaction. This eliminates the race
                // where AppendFrames(done) flushes before AppendOcrHits and
                // world_projector reads a done frame with 0 ocr_lines.
                if let Err(e) = core.writer_tx.send(WriteRequest::AppendFramesWithOcr {
                    frames: vec![done_frame],
                    ocr_hits: hits,
                }) {
                    log::warn!(
                        "[OcrRunner] AppendFramesWithOcr send failed for {}: {}",
                        frame_id_for_log,
                        e
                    );
                } else if hits_count == 0 {
                    log::info!(
                        "[OcrRunner] hits empty for frame {} (OCR returned 0 boxes, marked done_no_text)",
                        frame_id_for_log
                    );
                } else {
                    log::debug!(
                        "[OcrRunner] AppendFramesWithOcr sent for frame {} ({} hits)",
                        frame_id_for_log,
                        hits_count
                    );
                }
                if let Ok(mut s) = status.lock() {
                    s.completed += 1;
                    s.last_success_at_ms = Some(now_ms());
                    s.last_success_frame_id = Some(frame_id_for_log.clone());
                    s.ocr_hits_written += hits_count as u64;
                }
            }
            Err(e) => {
                let frame_id = frame.frame_id.clone();

                // Distinguish engine-unavailable (not a real error) from
                // genuine OCR failures. Unavailable frames are skipped, not
                // failed — there's no bug, just no engine.
                if e.contains("permanently unavailable") || e.contains("on cooldown") {
                    log::debug!("[OcrRunner] OCR skipped for frame {frame_id}: {e}");
                    let mut skip_frame = frame;
                    skip_frame.ocr_status = OCR_STATUS_SKIPPED_NO_ENGINE.to_string();
                    let _ = core
                        .writer_tx
                        .send(WriteRequest::AppendFrames(vec![skip_frame]));
                    if let Ok(mut s) = status.lock() {
                        s.skipped += 1;
                        s.skipped_no_engine += 1;
                    }
                } else {
                    log::debug!("[OcrRunner] OCR failed for frame {frame_id}: {e}");
                    mark_frame_failed(&core.writer_tx, frame);
                    ocr_error_log::write_ocr_error(
                        &ocr_error_log::OcrErrorEntry {
                            timestamp: now_rfc3339(),
                            frame_id: frame_id.clone(),
                            error_stage: "ocr_extract".to_string(),
                            error_message: e.clone(),
                        },
                        &core.screen_memory_dir,
                    );
                    if let Ok(mut s) = status.lock() {
                        s.failed += 1;
                        s.last_error = Some(e);
                    }
                }
            }
        }
    }
}

fn pop_next_worker_job(
    queue: &Arc<OcrQueue>,
    status: &Arc<Mutex<OcrRunnerStatus>>,
    writer_tx: &mpsc::Sender<WriteRequest>,
) -> Option<OcrJob> {
    let mut state = lock_recover(&queue.state);
    loop {
        if let Some(deadline) = state.shutdown_deadline {
            if Instant::now() >= deadline {
                let remaining: Vec<_> = state.pending.drain(..).collect();
                let remaining_count = remaining.len() as u64;
                if let Ok(mut s) = status.lock() {
                    s.queue_length = 0;
                    s.failed += remaining_count;
                    s.last_error = Some("ocr worker shutdown drain deadline reached".to_string());
                }
                drop(state);
                for job in remaining {
                    let frame = job.frame;
                    log::warn!(
                        "[OcrRunner] OCR skipped for frame {}: shutdown drain deadline reached",
                        frame.frame_id
                    );
                    mark_frame_failed(writer_tx, frame);
                }
                return None;
            }
        }

        if let Some(job) = state.pending.front() {
            let now = Instant::now();
            if job.ready_at <= now || state.shutdown_requested {
                let job = state.pending.pop_front().expect("front checked above");
                let queue_length = state.pending.len();
                if let Ok(mut s) = status.lock() {
                    s.queue_length = queue_length;
                }
                return Some(job);
            }

            let wait = job
                .ready_at
                .saturating_duration_since(now)
                .min(OCR_WORKER_POLL_INTERVAL);
            state = match queue.wake.wait_timeout(state, wait) {
                Ok(result) => result.0,
                Err(poisoned) => {
                    log::warn!("[OcrRunner] Condvar wait_timeout poisoned, recovering");
                    poisoned.into_inner().0
                }
            };
            continue;
        }

        if state.shutdown_requested {
            return None;
        }

        state = queue
            .wake
            .wait_timeout(state, OCR_WORKER_POLL_INTERVAL)
            .unwrap()
            .0;
    }
}

fn requeue_media_pending_job(
    queue: &Arc<OcrQueue>,
    mut job: OcrJob,
    delay: Duration,
) -> Option<usize> {
    job.image_path_override = None;
    job.defer_count = job.defer_count.saturating_add(1);
    job.ready_at = Instant::now() + delay;

    let mut state = lock_recover(&queue.state);
    if state.shutdown_requested {
        return None;
    }
    state.pending.push_back(job);
    let len = state.pending.len();
    queue.wake.notify_one();
    Some(len)
}

/// Capture the current screen into an OCR-only temporary JPEG. This is used
/// at enqueue time for MP4-backed frames so OCR is not coupled to a segment
/// file that may still be in `.mp4.tmp` form.
fn capture_live_screenshot_to_temp(frame: &FrameFact) -> Result<PathBuf, String> {
    let tmp_dir = std::env::temp_dir().join("cozmio_ocr");
    let _ = std::fs::create_dir_all(&tmp_dir);
    let tmp_path = tmp_dir.join(format!("{}.jpg", frame.frame_id));

    let captured = cozmio_core::Screenshot::capture(0)
        .map_err(|e| format!("screenshot capture failed: {e:?}"))?
        .ok_or_else(|| "screenshot unchanged".to_string())?;

    use base64::Engine;
    let png_bytes = base64::engine::general_purpose::STANDARD
        .decode(&captured.image_base64)
        .map_err(|e| format!("base64 decode failed: {e}"))?;

    let img = image::load_from_memory(&png_bytes).map_err(|e| format!("image decode: {e}"))?;
    let rgb = img.to_rgb8();

    let mut buf = std::io::BufWriter::new(
        std::fs::File::create(&tmp_path).map_err(|e| format!("file create: {e}"))?,
    );
    rgb.write_to(&mut buf, image::ImageFormat::Jpeg)
        .map_err(|e| format!("jpeg encode: {e}"))?;

    Ok(tmp_path)
}

/// Compute a 64-bit average hash of an image file for change detection.
///
/// Algorithm: resize to 8×8 grayscale → compute mean pixel value →
/// each bit = 1 if pixel > mean, 0 otherwise. Fast (~0.5ms for a 1080p JPEG)
/// and robust to JPEG compression noise.
fn compute_image_hash(path: &Path) -> Option<u64> {
    let img = image::open(path).ok()?;
    let gray = img
        .resize_exact(8, 8, image::imageops::FilterType::Nearest)
        .to_luma8();
    let pixels: Vec<u8> = gray.pixels().map(|p| p[0]).collect();
    let mean = pixels.iter().map(|&v| v as u64).sum::<u64>() / 64;
    let mut hash: u64 = 0;
    for (i, &px) in pixels.iter().enumerate() {
        if px as u64 > mean {
            hash |= 1u64 << i;
        }
    }
    Some(hash)
}

/// Pure predicate: is the resolve error a "MP4 file not found" produced by
/// `resolve_image_path` for an mp4-storage frame? Used by the worker loop
/// to decide whether the startup grace window should demote the message
/// to trace.
///
/// The error is constructed in `resolve_image_path` via
/// `format!("MP4 file not found: {}", ...)` so a `starts_with` check is
/// stable and exact.
fn is_mp4_not_found_error(error: &str) -> bool {
    error.starts_with("MP4 file not found")
}

/// Pure predicate: should the resolve-failure warning be demoted to trace?
///
/// Only demotes when both conditions hold:
///   - the runner has been up for less than `grace`
///   - the error is the specific "MP4 file not found" message
///
/// Any other resolve error (JPEG missing, unknown storage_kind, …) still
/// warns immediately because those are not racing the segment rotation.
fn should_suppress_resolve_warn(error: &str, runner_age: Duration, grace: Duration) -> bool {
    runner_age < grace && is_mp4_not_found_error(error)
}

fn should_defer_mp4_media_pending(error: &str, frame: &FrameFact, defer_count: u8) -> bool {
    frame.storage_kind == "mp4"
        && is_mp4_not_found_error(error)
        && defer_count < MP4_MEDIA_PENDING_MAX_DEFERS
}

fn mark_frame_failed(writer_tx: &mpsc::Sender<WriteRequest>, mut frame: FrameFact) {
    frame.ocr_status = "failed".to_string();
    let _ = writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// RP-9: Current time as RFC 3339 string for OCR error log entries.
fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn offset_hits_to_full_frame(
    hits: Vec<OcrHitFact>,
    offset_x: i32,
    offset_y: i32,
) -> Vec<OcrHitFact> {
    if offset_x == 0 && offset_y == 0 {
        return hits;
    }
    hits.into_iter()
        .map(|mut h| {
            h.bbox_x1 += offset_x;
            h.bbox_x2 += offset_x;
            h.bbox_y1 += offset_y;
            h.bbox_y2 += offset_y;
            h
        })
        .collect()
}

/// Convert a 4-corner polygon to its axis-aligned tight bounding box.
///
/// Returns `(left, top, right, bottom)`.
///
/// Operates on the daemon's `[[x,y]*4]` shape. Identical math to the
/// legacy CLI's quad→bbox conversion.
#[allow(dead_code)]
fn polys_to_bbox(poly: &[[i32; 2]; 4]) -> (i32, i32, i32, i32) {
    let mut min_x = i32::MAX;
    let mut min_y = i32::MAX;
    let mut max_x = i32::MIN;
    let mut max_y = i32::MIN;
    for [x, y] in poly {
        if *x < min_x {
            min_x = *x;
        }
        if *y < min_y {
            min_y = *y;
        }
        if *x > max_x {
            max_x = *x;
        }
        if *y > max_y {
            max_y = *y;
        }
    }
    (min_x, min_y, max_x, max_y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::FrameFact;

    fn make_test_frame(storage_kind: &str, video_path: &str, offset_ms: i64) -> FrameFact {
        make_test_frame_with_id("test_frame_001", storage_kind, video_path, offset_ms)
    }

    fn make_test_frame_with_id(
        frame_id: &str,
        storage_kind: &str,
        video_path: &str,
        offset_ms: i64,
    ) -> FrameFact {
        FrameFact {
            frame_id: frame_id.to_string(),
            timestamp_ms: 1000,
            video_path: video_path.to_string(),
            offset_ms,
            segment_id: "seg_000".to_string(),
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

    fn runner_for_test(
        videos_dir: PathBuf,
        writer_tx: mpsc::Sender<WriteRequest>,
        available: bool,
    ) -> OcrRunner {
        let db_path = videos_dir
            .parent()
            .map(|p| p.join("db").join("screen_memory.db"))
            .unwrap_or_else(|| videos_dir.join("db").join("screen_memory.db"));
        OcrRunner {
            videos_dir,
            db_path,
            writer_tx,
            queue: Arc::new(OcrQueue::default()),
            status: Arc::new(Mutex::new(OcrRunnerStatus::from_engine("uia+winocr"))),
            worker: None,
            worker_done_rx: None,
            available,
        }
    }

    #[test]
    fn enqueue_marks_frame_failed_when_ocr_unavailable() {
        let (tx, rx) = crate::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, false);

        let frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 5000);
        runner.enqueue(frame);

        // Should not be in pending
        assert_eq!(runner.pending_count(), 0);

        // Should have sent a "failed" frame via the writer
        drop(runner); // Drop runner to close sender
        let msg = rx.recv().unwrap();
        match msg {
            WriteRequest::AppendFrames(frames) => {
                assert_eq!(frames.len(), 1);
                assert_eq!(frames[0].ocr_status, "failed");
            }
            _ => panic!("expected AppendFrames"),
        }
    }

    #[test]
    fn enqueue_defers_frame_when_ocr_available() {
        let (tx, _rx) = crate::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, true);

        let frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 5000);
        runner.enqueue(frame);

        assert_eq!(runner.pending_count(), 1);
    }

    #[test]
    fn enqueue_drops_oldest_when_queue_is_full() {
        let (tx, rx) = crate::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();
        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, true);

        for i in 0..=OCR_QUEUE_CAPACITY {
            runner.enqueue(make_test_frame_with_id(
                &format!("frame_{i:03}"),
                "jpeg_sequence",
                "2026-05-21/120000/",
                i as i64 * 1000,
            ));
        }

        // Freshness policy kicks in at skip_threshold (60), trimming to fresh_window (12),
        // so the queue never reaches OCR_QUEUE_CAPACITY. Final size depends on the
        // cycle of grow-to-threshold then trim.
        let pending = runner.pending_count();
        assert!(
            pending < OCR_QUEUE_CAPACITY,
            "freshness policy should keep queue below capacity, got {pending}"
        );
        let status = runner.status();
        assert_eq!(status.total_enqueued, (OCR_QUEUE_CAPACITY + 1) as u64);
        assert!(
            status.dropped_due_queue_full > 0,
            "some frames should have been dropped by freshness policy"
        );
        // RP-9: queue-dropped frames increment skipped_queue_full, not failed.
        assert_eq!(status.skipped_queue_full, status.dropped_due_queue_full);
        assert_eq!(status.failed, 0);

        // Dropped frames are sent as individual AppendFrames with skipped_queue_full status.
        let dropped_count = status.dropped_due_queue_full as usize;
        for _ in 0..dropped_count {
            let msg = rx.recv().unwrap();
            match msg {
                WriteRequest::AppendFrames(frames) => {
                    assert_eq!(frames.len(), 1);
                    assert_eq!(frames[0].ocr_status, "skipped_queue_full");
                }
                _ => panic!("expected AppendFrames"),
            }
        }
    }

    #[test]
    fn enqueue_stays_non_blocking_with_full_queue() {
        let (tx, _rx) = crate::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();
        let mut runner = runner_for_test(tmp.path().to_path_buf(), tx, true);

        let start = Instant::now();
        for i in 0..500 {
            runner.enqueue(make_test_frame_with_id(
                &format!("frame_{i:03}"),
                "jpeg_sequence",
                "2026-05-21/120000/",
                i as i64 * 1000,
            ));
        }

        assert!(
            start.elapsed() < Duration::from_millis(100),
            "enqueue should only push/drop queue entries, not run OCR"
        );
        // Freshness policy keeps the queue well below OCR_QUEUE_CAPACITY.
        assert!(
            runner.pending_count() < OCR_QUEUE_CAPACITY,
            "freshness policy should keep queue below capacity, got {}",
            runner.pending_count()
        );
    }

    #[test]
    fn poly_to_bbox_axis_aligned() {
        // Quad with rotation; bbox must be the axis-aligned tight rectangle.
        let poly = [[100, 50], [200, 60], [195, 90], [95, 80]];
        let (l, t, r, b) = polys_to_bbox(&poly);
        assert_eq!(l, 95);
        assert_eq!(t, 50);
        assert_eq!(r, 200);
        assert_eq!(b, 90);
    }

    #[test]
    fn rect_extends_beyond_image_detects_maximized_window_frame() {
        assert!(rect_extends_beyond_image((-9, -9, 1938, 1098), 1920, 1080));
        assert!(!rect_extends_beyond_image((522, 140, 875, 800), 1920, 1080));
    }

    #[test]
    fn clip_rect_to_image_keeps_positive_intersection() {
        assert_eq!(
            clip_rect_to_image((-9, -9, 1938, 1098), 1920, 1080),
            Some((0, 0, 1920, 1080))
        );
        assert_eq!(clip_rect_to_image((2000, 0, 100, 100), 1920, 1080), None);
    }

    #[test]
    fn rect_too_small_for_ocr_rejects_taskbar_band() {
        assert!(rect_too_small_for_ocr((0, 1020, 1920, 60), 1920, 1080));
        assert!(!rect_too_small_for_ocr((100, 80, 1200, 800), 1920, 1080));
    }

    #[cfg(windows)]
    fn spawn_long_running_child() -> Child {
        Command::new("cmd")
            .args(["/C", "ping -n 6 127.0.0.1 >NUL"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[cfg(not(windows))]
    fn spawn_long_running_child() -> Child {
        Command::new("sh")
            .args(["-c", "sleep 5"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    }

    #[test]
    fn wait_with_timeout_kills_long_running_child() {
        let start = Instant::now();
        let status = wait_with_timeout(spawn_long_running_child(), Duration::from_millis(100));

        assert!(status.is_none());
        assert!(
            start.elapsed() < Duration::from_secs(2),
            "wait_with_timeout should kill and wait promptly"
        );
    }

    #[test]
    fn is_mp4_not_found_error_matches_resolve_format() {
        // Must match the exact prefix produced by resolve_image_path so the
        // grace gate doesn't accidentally swallow other errors.
        assert!(is_mp4_not_found_error(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4"
        ));
        assert!(!is_mp4_not_found_error(
            "JPEG frame not found: D:/data/videos/2026-05-21/120000/000005.jpg"
        ));
        assert!(!is_mp4_not_found_error("unknown storage_kind: weird"));
    }

    #[test]
    fn should_suppress_resolve_warn_demotes_mp4_during_grace() {
        // Within the grace window, MP4-not-found is the expected race
        // condition (capture started, first segment still recording).
        assert!(should_suppress_resolve_warn(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            Duration::from_secs(5),
            OCR_STARTUP_GRACE,
        ));
        // Same error after the grace window MUST warn — this is the
        // "real regression" signal we want to keep.
        assert!(!should_suppress_resolve_warn(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            OCR_STARTUP_GRACE + Duration::from_secs(1),
            OCR_STARTUP_GRACE,
        ));
        // Exactly at the boundary the warn fires (closed upper bound).
        assert!(!should_suppress_resolve_warn(
            "MP4 file not found: anywhere",
            OCR_STARTUP_GRACE,
            OCR_STARTUP_GRACE,
        ));
    }

    #[test]
    fn should_suppress_resolve_warn_does_not_swallow_other_errors() {
        // JPEG-not-found and unknown-storage_kind are NOT segment-rotation
        // races. They MUST still warn even during the grace window so a
        // real bug surfaces immediately.
        assert!(!should_suppress_resolve_warn(
            "JPEG frame not found: D:/data/videos/2026-05-21/120000/000005.jpg",
            Duration::from_secs(5),
            OCR_STARTUP_GRACE,
        ));
        assert!(!should_suppress_resolve_warn(
            "unknown storage_kind: weird",
            Duration::from_secs(5),
            OCR_STARTUP_GRACE,
        ));
    }

    #[test]
    fn should_defer_mp4_media_pending_only_for_mp4_not_found_under_limit() {
        let mp4_frame = make_test_frame("mp4", "2026-05-25/013829.mp4", 1000);
        let jpeg_frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 1000);

        assert!(should_defer_mp4_media_pending(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            &mp4_frame,
            MP4_MEDIA_PENDING_MAX_DEFERS - 1,
        ));
        assert!(!should_defer_mp4_media_pending(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            &mp4_frame,
            MP4_MEDIA_PENDING_MAX_DEFERS,
        ));
        assert!(!should_defer_mp4_media_pending(
            "MP4 file not found: D:/data/videos/2026-05-25/013829.mp4",
            &jpeg_frame,
            0,
        ));
        assert!(!should_defer_mp4_media_pending(
            "JPEG frame not found: D:/data/videos/2026-05-21/120000/000005.jpg",
            &mp4_frame,
            0,
        ));
    }

    #[test]
    fn requeue_media_pending_job_keeps_frame_pending_and_sets_delay() {
        let queue = Arc::new(OcrQueue::default());
        let frame = make_test_frame("mp4", "2026-05-25/013829.mp4", 1000);
        let job = OcrJob {
            frame: frame.clone(),
            image_path_override: Some(PathBuf::from("stale-live-capture.jpg")),
            defer_count: 0,
            ready_at: Instant::now(),
        };

        let before = Instant::now();
        let len = requeue_media_pending_job(&queue, job, Duration::from_millis(50));

        assert_eq!(len, Some(1));
        let state = queue.state.lock().unwrap();
        let queued = state.pending.front().unwrap();
        assert_eq!(queued.frame.frame_id, frame.frame_id);
        assert_eq!(queued.frame.ocr_status, "pending");
        assert!(queued.image_path_override.is_none());
        assert_eq!(queued.defer_count, 1);
        assert!(queued.ready_at >= before + Duration::from_millis(50));
    }
}
