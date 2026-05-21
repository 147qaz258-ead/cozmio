//! Video recorder: captures screen at ~1 fps using ffmpeg (mp4) or JPEG fallback.

use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use chrono::Local;

use crate::screen_memory::types::FrameFact;

use super::frame_catalog::FrameCatalog;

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
    current_mp4_path: Option<PathBuf>,  // the .tmp path during recording
    current_mp4_rel: Option<String>,    // relative path for FrameFact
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
        Command::new("ffmpeg")
            .arg("-version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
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

        // Check segment rotation
        if self.current_segment_start.elapsed().as_secs() >= self.segment_duration_secs {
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

        match Command::new("ffmpeg")
            .args([
                "-y",
                "-f", "gdigrab",
                "-framerate", "1",
                "-i", "desktop",
                "-c:v", "libx264",
                "-preset", "veryfast",
                "-crf", "28",
                "-r", "1",
                "-t", &self.segment_duration_secs.to_string(),
                tmp_path.to_str().unwrap_or(""),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => {
                self.ffmpeg_child = Some(child);
                self.current_mp4_path = Some(tmp_path);
                self.current_mp4_rel = Some(rel_path);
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
                return None; // skip this tick
            }
            Ok(None) => { /* still running */ }
            Err(e) => {
                log::error!("[VideoRecorder] ffmpeg wait error: {e}");
                return None;
            }
        }

        let video_path = self.current_mp4_rel.clone()?;

        Some(self.catalog.record_frame(&video_path, "mp4"))
    }

    fn finalize_mp4(&mut self) {
        if let Some(tmp_path) = self.current_mp4_path.take() {
            // Rename .tmp → final
            let final_path = tmp_path.with_extension("mp4");
            if let Err(e) = fs::rename(&tmp_path, &final_path) {
                log::error!("[VideoRecorder] Failed to rename {tmp_path:?} → {final_path:?}: {e}");
            }
        }
        self.current_mp4_rel = None;
        self.ffmpeg_child = None;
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
            Ok(s) => s,
            Err(e) => {
                log::error!("[VideoRecorder] Screenshot capture failed: {e:?}");
                return None;
            }
        };

        // Decode base64 PNG and save as JPEG
        use base64::Engine;
        let png_bytes = match base64::engine::general_purpose::STANDARD.decode(&captured.image_base64) {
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

        Some(self.catalog.record_frame(&rel_path, "jpeg_sequence"))
    }

    // ── Segment rotation ────────────────────────────────────────────────

    fn rotate_segment(&mut self) {
        match self.mode {
            Some(RecordingMode::Mp4) => {
                // Kill current ffmpeg, finalize, start new segment
                if let Some(ref mut child) = self.ffmpeg_child {
                    let _ = child.kill();
                    let _ = child.wait();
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

    let img = image::load_from_memory(png_bytes)
        .map_err(|e| format!("image decode: {e}"))?;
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
        assert!(dir.starts_with(&videos_dir), "dir should be under videos_dir");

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
}
