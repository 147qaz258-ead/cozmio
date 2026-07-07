//! Video recorder: captures screen at ~1 fps using ffmpeg (mp4) or JPEG fallback.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

/// Windows `CREATE_NO_WINDOW` flag — suppresses the console window that
/// `Command::spawn` otherwise pops for child processes that don't have
/// their own UI. ffmpeg flashes a console for ~100ms on start and on
/// graceful exit, which fires at every 5-minute segment rotation
/// (≈17 segments/day = 34 flashes). Setting this flag silences both
/// without affecting recording behavior.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

use chrono::Local;

use crate::types::FrameFact;

use super::frame_catalog::FrameCatalog;

/// Grace seconds cozmio waits past ffmpeg's `-t` budget before triggering
/// segment rotation. Without this, cozmio's clock-based rotation tick fires
/// at exactly `elapsed == segment_duration` (e.g. 300s) at the same instant
/// ffmpeg's own `-t 300` expires — but ffmpeg still needs 1-3s to flush the
/// moov atom and exit cleanly. The previous tick won the race and force-killed
/// ffmpeg every 5 minutes (logged as `ffmpeg overran its -t budget`).
///
/// 8s gives ffmpeg comfortable headroom to self-terminate; if it's still
/// running past `segment_duration + GRACE`, it's actually wedged and the
/// existing kill path correctly fires as a safety net.
const FFMPEG_GRACE_SECS: u64 = 8;
const MP4_STARTUP_WRITE_GRACE: Duration = Duration::from_secs(15);
const MP4_MIN_USEFUL_BYTES: u64 = 4096;
const MP4_STALLED_WRITE_GRACE: Duration = Duration::from_secs(30);

/// Pure decision: has enough wall time elapsed since segment start that we
/// should trigger rotation? Splits the timing logic out of `tick()` so we can
/// unit-test the off-by-one (we want ffmpeg to self-exit at `segment_duration`
/// before cozmio rotates at `segment_duration + GRACE`).
fn should_rotate_segment(elapsed_secs: u64, segment_duration_secs: u64) -> bool {
    elapsed_secs >= segment_duration_secs.saturating_add(FFMPEG_GRACE_SECS)
}

fn jpeg_sequence_offset_ms(frame_index: u32) -> i64 {
    // frame_index is 1-based; offset for frame 1 = 0ms.
    // Use u32 saturating_sub so frame_index=0 yields 0 (not -1).
    i64::from(frame_index.saturating_sub(1)) * 1000
}

fn mp4_write_unhealthy(
    elapsed: Duration,
    current_size: u64,
    unchanged_for: Duration,
) -> Option<&'static str> {
    if elapsed >= MP4_STARTUP_WRITE_GRACE && current_size <= MP4_MIN_USEFUL_BYTES {
        return Some("mp4_tiny_after_startup_grace");
    }
    if elapsed >= MP4_STARTUP_WRITE_GRACE && unchanged_for >= MP4_STALLED_WRITE_GRACE {
        return Some("mp4_size_stalled");
    }
    None
}

/// Retry `fs::rename` with exponential backoff on Windows
/// `ERROR_SHARING_VIOLATION` (raw_os_error == Some(32)).
///
/// Why this is needed: when ffmpeg self-exits cleanly, `child.try_wait()`
/// returns `Some(status)` as soon as the process token is released — but
/// Windows file handles are released asynchronously. There's a 50–500ms
/// window where the OS still considers the file "in use" by the (now-dead)
/// ffmpeg process. A naive `fs::rename` during that window fails with
/// os error 32 and we lose the segment's final filename (the .mp4.tmp
/// orphan also breaks downstream segments_index ingestion that scans for
/// `.mp4`). cozmio.log shows this fire roughly every 5 minutes, matching
/// the segment rotation cadence.
///
/// On Linux/macOS the first attempt succeeds immediately; on Windows the
/// helper transparently retries up to 4 times (50/100/200/400 ms = 750 ms
/// total) before giving up. Total wall-time bound is 750ms, well below
/// the 1Hz tick budget so the recorder loop is never starved.
///
/// Only `ERROR_SHARING_VIOLATION` (32) and `ERROR_ACCESS_DENIED` (5) trigger
/// retries — both are the canonical Windows handle-release race signatures.
/// All other errors (NOT_FOUND, permission denied on the destination,
/// disk full, …) are real and fail fast on the first attempt to avoid
/// burning 750ms of wall time on a hopeless rename.
///
/// Returns `Ok(())` if the rename succeeded (possibly after retries); on
/// success after retry, logs which attempt succeeded so we can observe the
/// retry hit-rate in production.
fn rename_with_sharing_violation_backoff(
    src: &std::path::Path,
    dst: &std::path::Path,
) -> std::io::Result<()> {
    use std::time::Duration;
    const BACKOFFS_MS: &[u64] = &[50, 100, 200, 400];

    let mut last_err: Option<std::io::Error> = None;
    for (attempt, delay_ms) in std::iter::once(&0u64).chain(BACKOFFS_MS.iter()).enumerate() {
        if *delay_ms > 0 {
            std::thread::sleep(Duration::from_millis(*delay_ms));
        }
        match std::fs::rename(src, dst) {
            Ok(()) => {
                if attempt > 0 {
                    log::info!(
                        "[VideoRecorder] rename succeeded on retry {} after {}ms",
                        attempt,
                        BACKOFFS_MS[..attempt].iter().sum::<u64>()
                    );
                }
                return Ok(());
            }
            Err(e) => {
                // Only retry on Windows ERROR_SHARING_VIOLATION (32) or
                // ERROR_ACCESS_DENIED (5). Other errors (NOT_FOUND,
                // permission, …) are real and should fail fast.
                let raw = e.raw_os_error();
                let is_sharing_violation = matches!(raw, Some(32) | Some(5));
                if !is_sharing_violation {
                    return Err(e);
                }
                last_err = Some(e);
            }
        }
    }
    Err(last_err.expect("loop body always sets last_err on Err path"))
}

/// Recording mode determined by ffmpeg availability.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordingMode {
    Mp4,
    JpegSequence,
}

/// Records the screen at ~1 fps, producing FrameFacts via a FrameCatalog.
///
/// - **MP4 mode**: Uses ffmpeg with gdigrab to record continuous mp4 segments.
///   Each segment is 5 minutes. Files are written with `.tmp` suffix and renamed
///   atomically on finalization.
/// - **JPEG fallback**: Uses `cozmio_core::Screenshot::capture()` to save
///   individual frame files when ffmpeg is unavailable.
pub struct VideoRecorder {
    videos_dir: PathBuf,
    current_segment_start: Instant,
    current_mp4_path: Option<PathBuf>, // the .tmp path during recording
    current_mp4_rel: Option<String>,   // relative path for FrameFact
    current_mp4_started_at: Option<Instant>,
    last_mp4_size: u64,
    last_mp4_size_change_at: Option<Instant>,
    ffmpeg_child: Option<Child>,
    current_jpeg_dir: Option<PathBuf>,
    jpeg_frame_index: u32,
    segment_duration_secs: u64,
    mode: Option<RecordingMode>,
    catalog: FrameCatalog,
}

impl VideoRecorder {
    pub fn new(videos_dir: PathBuf) -> Self {
        Self {
            videos_dir,
            current_segment_start: Instant::now(),
            current_mp4_path: None,
            current_mp4_rel: None,
            current_mp4_started_at: None,
            last_mp4_size: 0,
            last_mp4_size_change_at: None,
            ffmpeg_child: None,
            current_jpeg_dir: None,
            jpeg_frame_index: 0,
            segment_duration_secs: 300, // 5 minutes
            mode: None,
            catalog: FrameCatalog::new(),
        }
    }

    /// Check if ffmpeg is available on the system.
    pub fn check_ffmpeg() -> bool {
        let mut cmd = Command::new("ffmpeg");
        cmd.arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        cmd.status().is_ok()
    }

    /// Start recording. Returns the mode that was selected.
    pub fn start(&mut self) -> RecordingMode {
        if Self::check_ffmpeg() {
            self.mode = Some(RecordingMode::Mp4);
            self.start_mp4_recording();
            RecordingMode::Mp4
        } else {
            self.mode = Some(RecordingMode::JpegSequence);
            self.start_jpeg_fallback();
            RecordingMode::JpegSequence
        }
    }

    /// Called every second from the supervisor loop.
    /// Returns a FrameFact if the frame was captured successfully.
    pub fn tick(&mut self) -> Option<FrameFact> {
        let mode = self.mode.clone()?;

        // Check segment rotation. Wait FFMPEG_GRACE_SECS past the ffmpeg `-t`
        // budget so ffmpeg has time to flush its moov atom and self-exit; the
        // force-kill path in rotate_segment() then only fires if ffmpeg is
        // genuinely stuck.
        if should_rotate_segment(
            self.current_segment_start.elapsed().as_secs(),
            self.segment_duration_secs,
        ) {
            self.rotate_segment();
        }

        match mode {
            RecordingMode::Mp4 => self.tick_mp4(),
            RecordingMode::JpegSequence => self.tick_jpeg(),
        }
    }

    pub fn mode(&self) -> Option<&RecordingMode> {
        self.mode.as_ref()
    }

    // ── MP4 recording ───────────────────────────────────────────────────

    fn start_mp4_recording(&mut self) {
        let (tmp_path, rel_path) = self.next_mp4_path();
        if let Some(parent) = tmp_path.parent() {
            let _ = fs::create_dir_all(parent);
        }

        let mut ffmpeg_cmd = Command::new("ffmpeg");
        ffmpeg_cmd
            .args([
                "-y",
                "-f",
                "gdigrab",
                "-framerate",
                "1",
                "-i",
                "desktop",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "20",
                "-r",
                "1",
                "-t",
                &self.segment_duration_secs.to_string(),
                "-f",
                "mp4",
                // Fragmented MP4: each keyframe writes a self-contained
                // moof+mdat fragment, so even if ffmpeg is killed mid-write
                // the file is still playable up to the last keyframe (vs
                // the default mp4 layout, where a non-graceful exit means
                // moov atom never gets written and ffprobe rejects the
                // whole file with "moov atom not found"). This is required
                // because rotate_segment + process exit can both terminate
                // ffmpeg before the trailer is written.
                "-movflags",
                "frag_keyframe+empty_moov+default_base_moof",
                tmp_path.to_str().unwrap_or(""),
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        ffmpeg_cmd.creation_flags(CREATE_NO_WINDOW);
        match ffmpeg_cmd.spawn() {
            Ok(child) => {
                self.ffmpeg_child = Some(child);
                self.current_mp4_path = Some(tmp_path);
                self.current_mp4_rel = Some(rel_path);
                self.current_mp4_started_at = Some(Instant::now());
                self.last_mp4_size = 0;
                self.last_mp4_size_change_at = Some(Instant::now());
                self.current_segment_start = Instant::now();
            }
            Err(e) => {
                log::error!("[VideoRecorder] Failed to start ffmpeg: {e}, falling back to JPEG");
                self.mode = Some(RecordingMode::JpegSequence);
                self.start_jpeg_fallback();
            }
        }
    }

    fn tick_mp4(&mut self) -> Option<FrameFact> {
        let child = self.ffmpeg_child.as_mut()?;

        // Check if ffmpeg is still running
        match child.try_wait() {
            Ok(Some(status)) => {
                log::warn!("[VideoRecorder] ffmpeg exited with status: {status}");
                self.ffmpeg_child = None;
                // Finalize whatever was recorded
                self.finalize_mp4();
                // Restart
                self.start_mp4_recording();
                self.catalog.rotate_segment();
                return None; // skip this tick
            }
            Ok(None) => { /* still running */ }
            Err(e) => {
                log::error!("[VideoRecorder] ffmpeg wait error: {e}");
                return None;
            }
        }

        if let Some(reason) = self.check_mp4_write_health() {
            log::warn!(
                "[VideoRecorder] MP4 media unhealthy ({reason}); switching to JPEG fallback"
            );
            return self.switch_to_jpeg_fallback(reason);
        }

        let video_path = self.current_mp4_rel.clone()?;

        Some(self.catalog.record_frame(&video_path, "mp4"))
    }

    fn check_mp4_write_health(&mut self) -> Option<&'static str> {
        let path = self.current_mp4_path.as_ref()?;
        let started_at = self.current_mp4_started_at?;
        let now = Instant::now();
        let current_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
        if current_size > self.last_mp4_size {
            self.last_mp4_size = current_size;
            self.last_mp4_size_change_at = Some(now);
        }
        let unchanged_for = self
            .last_mp4_size_change_at
            .map(|t| now.saturating_duration_since(t))
            .unwrap_or_else(|| now.saturating_duration_since(started_at));
        mp4_write_unhealthy(
            now.saturating_duration_since(started_at),
            current_size,
            unchanged_for,
        )
    }

    fn switch_to_jpeg_fallback(&mut self, reason: &str) -> Option<FrameFact> {
        if let Some(ref mut child) = self.ffmpeg_child {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.finalize_mp4();
        self.mode = Some(RecordingMode::JpegSequence);
        self.start_jpeg_fallback();
        self.catalog.rotate_segment();
        log::warn!("[VideoRecorder] JPEG fallback active after {reason}");
        self.tick_jpeg()
    }

    fn finalize_mp4(&mut self) {
        if let Some(tmp_path) = self.current_mp4_path.take() {
            // Strip the trailing ".tmp" extension to get the final ".mp4" path.
            // The temp path is shaped like "<stem>.mp4.tmp"; with_extension("")
            // removes only the last extension (".tmp"), yielding "<stem>.mp4".
            // Using with_extension("mp4") would replace ".tmp" with ".mp4" and
            // produce "<stem>.mp4.mp4" — that's the bug we're fixing.
            let final_path: PathBuf =
                if tmp_path.extension().and_then(|e| e.to_str()) == Some("tmp") {
                    tmp_path.with_extension("")
                } else {
                    tmp_path.clone()
                };
            if let Err(e) = rename_with_sharing_violation_backoff(&tmp_path, &final_path) {
                log::error!(
                    "[VideoRecorder] Failed to rename {tmp_path:?} → {final_path:?} (after retries): {e}"
                );
            }
        }
        self.current_mp4_rel = None;
        self.current_mp4_started_at = None;
        self.last_mp4_size = 0;
        self.last_mp4_size_change_at = None;
        self.ffmpeg_child = None;
    }

    /// Graceful shutdown — send 'q' to ffmpeg's stdin (the universal "stop
    /// recording cleanly" signal in ffmpeg), wait up to 5s for it to flush
    /// the moov atom and exit, then finalize the .mp4.tmp → .mp4 rename.
    /// Falls back to kill if 5s elapses.
    pub fn graceful_shutdown(&mut self) {
        if self.mode != Some(RecordingMode::Mp4) {
            return;
        }
        if let Some(ref mut child) = self.ffmpeg_child {
            if let Some(stdin) = child.stdin.as_mut() {
                use std::io::Write;
                let _ = stdin.write_all(b"q\n");
                let _ = stdin.flush();
            }
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            loop {
                match child.try_wait() {
                    Ok(Some(_)) => break,
                    Ok(None) if std::time::Instant::now() < deadline => {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                    }
                    _ => {
                        log::warn!("[VideoRecorder] graceful_shutdown timeout, force-killing");
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
            }
        }
        self.finalize_mp4();
    }

    fn next_mp4_path(&self) -> (PathBuf, String) {
        let now = Local::now();
        let date_dir = now.format("%Y-%m-%d").to_string();
        let time_name = now.format("%H%M%S").to_string();

        let rel = format!("{date_dir}/{time_name}.mp4");
        let abs = self.videos_dir.join(&rel);
        let tmp = abs.with_extension("mp4.tmp");
        (tmp, rel)
    }

    // ── JPEG fallback ───────────────────────────────────────────────────

    fn start_jpeg_fallback(&mut self) {
        let now = Local::now();
        let date_dir = now.format("%Y-%m-%d").to_string();
        let time_name = now.format("%H%M%S").to_string();

        let dir = self.videos_dir.join(&date_dir).join(&time_name);
        if let Err(e) = fs::create_dir_all(&dir) {
            log::error!("[VideoRecorder] Failed to create JPEG dir {dir:?}: {e}");
        }

        self.current_jpeg_dir = Some(dir);
        self.jpeg_frame_index = 0;
        self.current_segment_start = Instant::now();
    }

    fn tick_jpeg(&mut self) -> Option<FrameFact> {
        let dir = self.current_jpeg_dir.as_ref()?;
        self.jpeg_frame_index += 1;

        let filename = format!("{:06}.jpg", self.jpeg_frame_index);
        let file_path = dir.join(&filename);

        // Capture screenshot via cozmio_core
        let captured = match cozmio_core::Screenshot::capture(0) {
            Ok(Some(s)) => s,
            Ok(None) => {
                log::debug!("[VideoRecorder] Screenshot skipped: identical frame");
                return None;
            }
            Err(e) => {
                log::error!("[VideoRecorder] Screenshot capture failed: {e:?}");
                return None;
            }
        };

        // Decode base64 PNG and save as JPEG
        use base64::Engine;
        let png_bytes =
            match base64::engine::general_purpose::STANDARD.decode(&captured.image_base64) {
                Ok(b) => b,
                Err(e) => {
                    log::error!("[VideoRecorder] base64 decode failed: {e}");
                    return None;
                }
            };

        match save_as_jpeg(&png_bytes, &file_path) {
            Ok(()) => {}
            Err(e) => {
                log::error!("[VideoRecorder] Failed to save JPEG {file_path:?}: {e}");
                return None;
            }
        }

        // Build relative path: "YYYY-MM-DD/HHMMSS/"
        let date_dir = dir.parent()?.file_name()?.to_str()?;
        let time_dir = dir.file_name()?.to_str()?;
        let rel_path = format!("{date_dir}/{time_dir}/");

        let mut frame = self.catalog.record_frame(&rel_path, "jpeg_sequence");
        frame.offset_ms = jpeg_sequence_offset_ms(self.jpeg_frame_index);
        Some(frame)
    }

    // ── Segment rotation ────────────────────────────────────────────────

    fn rotate_segment(&mut self) {
        match self.mode {
            Some(RecordingMode::Mp4) => {
                // Don't kill the running ffmpeg ourselves: the `-t` flag in
                // start_mp4_recording already tells ffmpeg how long to run,
                // and tick_mp4 detects natural exit + finalizes + restarts.
                // The previous implementation called child.kill() which
                // never gave ffmpeg a chance to write the moov atom; even
                // with frag_keyframe (which makes already-flushed fragments
                // playable), letting ffmpeg exit on its own gives a clean
                // trailer and avoids partial last-second loss.
                //
                // If ffmpeg is somehow still running well past its -t budget
                // (clock drift on a heavily loaded box), we fall back to
                // killing it so the loop never deadlocks.
                if let Some(ref mut child) = self.ffmpeg_child {
                    match child.try_wait() {
                        Ok(Some(_)) => { /* already exited; tick_mp4 will finalize */ }
                        _ => {
                            // Still running past its -t window — force-stop
                            // as a safety net. With frag_keyframe enabled
                            // the file is still playable up to the last
                            // flushed fragment.
                            log::warn!(
                                "[VideoRecorder] ffmpeg overran its -t budget; force-killing"
                            );
                            let _ = child.kill();
                            let _ = child.wait();
                        }
                    }
                }
                self.finalize_mp4();
                self.start_mp4_recording();
            }
            Some(RecordingMode::JpegSequence) => {
                self.start_jpeg_fallback();
            }
            None => {}
        }
        self.catalog.rotate_segment();
    }
}

/// Decode a PNG byte slice and save as JPEG to `path`.
fn save_as_jpeg(png_bytes: &[u8], path: &std::path::Path) -> Result<(), String> {
    use image::ImageFormat;

    let img = image::load_from_memory(png_bytes).map_err(|e| format!("image decode: {e}"))?;
    let rgb = img.to_rgb8();

    let mut buf = std::io::BufWriter::new(
        std::fs::File::create(path).map_err(|e| format!("file create: {e}"))?,
    );
    rgb.write_to(&mut buf, ImageFormat::Jpeg)
        .map_err(|e| format!("jpeg encode: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_ffmpeg_returns_bool() {
        // Just verify it doesn't panic; result depends on system
        let _available = VideoRecorder::check_ffmpeg();
    }

    #[test]
    fn jpeg_fallback_creates_expected_dir_structure() {
        let tmp = tempfile::tempdir().unwrap();
        let videos_dir = tmp.path().join("videos");

        let mut recorder = VideoRecorder::new(videos_dir.clone());
        recorder.mode = Some(RecordingMode::JpegSequence);
        recorder.start_jpeg_fallback();

        let dir = recorder.current_jpeg_dir.as_ref().unwrap();
        assert!(dir.exists(), "JPEG segment dir should exist");
        assert!(
            dir.starts_with(&videos_dir),
            "dir should be under videos_dir"
        );

        // Check it has date/time structure: videos/YYYY-MM-DD/HHMMSS/
        let components: Vec<_> = dir.iter().collect();
        assert!(components.len() >= 2, "should have date and time subdirs");
    }

    #[test]
    fn video_recorder_mode_none_before_start() {
        let tmp = tempfile::tempdir().unwrap();
        let recorder = VideoRecorder::new(tmp.path().join("videos"));
        assert!(recorder.mode().is_none());
    }

    #[test]
    fn next_mp4_path_has_tmp_suffix() {
        let tmp = tempfile::tempdir().unwrap();
        let recorder = VideoRecorder::new(tmp.path().join("videos"));
        let (tmp_path, rel) = recorder.next_mp4_path();

        assert!(tmp_path.to_str().unwrap().ends_with(".mp4.tmp"));
        assert!(rel.ends_with(".mp4"));
        assert!(!rel.contains(".tmp"));
        // rel should be "YYYY-MM-DD/HHMMSS.mp4"
        assert!(rel.contains('/'));
    }

    #[test]
    fn graceful_shutdown_when_no_recording_is_noop() {
        let tmp = tempfile::tempdir().unwrap();
        let mut r = VideoRecorder::new(tmp.path().join("videos"));
        r.graceful_shutdown();
    }

    #[test]
    fn stripping_tmp_extension_yields_mp4_path() {
        // Lock-in for the finalize_mp4 bug: with_extension("") must strip
        // exactly the trailing ".tmp" segment, NOT replace ".tmp" with ".mp4"
        // (which would produce ".mp4.mp4").
        use std::path::Path;

        let tmp_path = Path::new("/tmp_root/2026-05-23/013004.mp4.tmp");
        let final_path: PathBuf = if tmp_path.extension().and_then(|e| e.to_str()) == Some("tmp") {
            tmp_path.with_extension("")
        } else {
            tmp_path.to_path_buf()
        };

        assert_eq!(final_path, PathBuf::from("/tmp_root/2026-05-23/013004.mp4"));
    }

    #[test]
    fn rotation_waits_for_ffmpeg_grace() {
        // segment_duration=300, FFMPEG_GRACE_SECS=8 → rotation fires at >=308.
        // Below the budget: do not rotate.
        assert!(!should_rotate_segment(0, 300));
        assert!(!should_rotate_segment(299, 300));
        // Right at ffmpeg's -t: ffmpeg is still flushing; we must wait.
        assert!(!should_rotate_segment(300, 300));
        assert!(!should_rotate_segment(305, 300));
        assert!(!should_rotate_segment(307, 300));
        // Grace expired: rotate (and the existing force-kill is the safety net
        // if ffmpeg is genuinely wedged past this point).
        assert!(should_rotate_segment(308, 300));
        assert!(should_rotate_segment(400, 300));
    }

    #[test]
    fn mp4_health_detects_tiny_file_after_startup_grace() {
        assert_eq!(
            mp4_write_unhealthy(Duration::from_secs(15), 28, Duration::from_secs(15)),
            Some("mp4_tiny_after_startup_grace")
        );
        assert_eq!(
            mp4_write_unhealthy(Duration::from_secs(14), 28, Duration::from_secs(14)),
            None
        );
    }

    #[test]
    fn mp4_health_detects_stalled_file_after_growth() {
        assert_eq!(
            mp4_write_unhealthy(
                Duration::from_secs(60),
                MP4_MIN_USEFUL_BYTES + 1,
                Duration::from_secs(30)
            ),
            Some("mp4_size_stalled")
        );
        assert_eq!(
            mp4_write_unhealthy(
                Duration::from_secs(60),
                MP4_MIN_USEFUL_BYTES + 1,
                Duration::from_secs(29)
            ),
            None
        );
    }

    #[test]
    fn jpeg_sequence_offset_matches_one_based_filename_index() {
        assert_eq!(jpeg_sequence_offset_ms(1), 0);
        assert_eq!(jpeg_sequence_offset_ms(19), 18_000);
        assert_eq!(jpeg_sequence_offset_ms(0), 0);
    }

    #[test]
    fn rename_with_backoff_succeeds_on_normal_rename() {
        // Happy path: no sharing violation, rename returns Ok on first try.
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("source.txt");
        let dst = tmp.path().join("dest.txt");
        std::fs::write(&src, "hello").unwrap();

        let r = rename_with_sharing_violation_backoff(&src, &dst);
        assert!(r.is_ok(), "happy path rename must succeed: {:?}", r.err());
        assert!(!src.exists(), "source must be moved");
        assert!(dst.exists(), "dest must exist");
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "hello");
    }

    #[test]
    fn rename_with_backoff_returns_err_on_missing_source() {
        // Real failure (NOT_FOUND, not sharing violation) must NOT be retried;
        // it should return Err on first attempt to avoid 750ms wasted wall time.
        let tmp = tempfile::tempdir().unwrap();
        let nonexistent = tmp.path().join("does_not_exist.txt");
        let dst = tmp.path().join("dest.txt");

        let start = std::time::Instant::now();
        let r = rename_with_sharing_violation_backoff(&nonexistent, &dst);
        let elapsed = start.elapsed();

        assert!(r.is_err(), "missing source must error");
        assert!(
            elapsed < std::time::Duration::from_millis(50),
            "non-sharing-violation errors must fail fast (no retries), took {:?}",
            elapsed
        );
    }
}
