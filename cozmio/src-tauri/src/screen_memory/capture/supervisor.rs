//! Orchestrates video recording and frame catalog, sending FrameFacts to the writer.

use std::path::PathBuf;
use std::sync::mpsc;

use crate::screen_memory::health::ScreenMemoryHealth;
use crate::screen_memory::storage::writer::WriteRequest;
use crate::screen_memory::types::FrameFact;

use super::video_recorder::{RecordingMode, VideoRecorder};

/// Supervisor that owns the video recorder,
/// ticking every second and forwarding FrameFacts to the writer channel.
pub struct CaptureSupervisor {
    recorder: VideoRecorder,
    writer_tx: mpsc::Sender<WriteRequest>,
    health: ScreenMemoryHealth,
}

impl CaptureSupervisor {
    pub fn new(videos_dir: PathBuf, writer_tx: mpsc::Sender<WriteRequest>) -> Self {
        let recorder = VideoRecorder::new(videos_dir);
        let mut health = ScreenMemoryHealth::default();
        health.capture_mode = if VideoRecorder::check_ffmpeg() {
            "mp4"
        } else {
            "jpeg_sequence"
        }
        .to_string();
        Self {
            recorder,
            writer_tx,
            health,
        }
    }

    /// Start recording. Must be called before `tick`.
    pub fn start(&mut self) {
        let mode = self.recorder.start();
        self.health.video_recorder_status = "up".to_string();
        self.health.capture_mode = match mode {
            RecordingMode::Mp4 => "mp4",
            RecordingMode::JpegSequence => "jpeg_sequence",
        }
        .to_string();
    }

    /// Called every second in the background loop.
    /// Captures a frame and sends it to the writer.
    pub fn tick(&mut self) -> Option<FrameFact> {
        let frame = self.recorder.tick()?;
        let _ = self
            .writer_tx
            .send(WriteRequest::AppendFrames(vec![frame.clone()]));
        Some(frame)
    }

    pub fn health(&self) -> &ScreenMemoryHealth {
        &self.health
    }

    pub fn mode(&self) -> Option<&RecordingMode> {
        self.recorder.mode()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_memory::storage::writer::create_writer_channel;

    #[test]
    fn supervisor_health_reflects_ffmpeg_availability() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = create_writer_channel();
        let supervisor = CaptureSupervisor::new(tmp.path().join("videos"), tx);

        let expected = if VideoRecorder::check_ffmpeg() {
            "mp4"
        } else {
            "jpeg_sequence"
        };
        assert_eq!(supervisor.health().capture_mode, expected);
    }

    #[test]
    fn supervisor_mode_none_before_start() {
        let tmp = tempfile::tempdir().unwrap();
        let (tx, _rx) = create_writer_channel();
        let supervisor = CaptureSupervisor::new(tmp.path().join("videos"), tx);
        assert!(supervisor.mode().is_none());
    }
}
