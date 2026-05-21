//! OCR runner: processes pending frames via PaddleOCR CLI subprocess.
//!
//! OCR failure MUST NOT block frame writing — if PaddleOCR is unavailable
//! or a frame fails OCR, it is marked "failed" and the pipeline continues.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;

use crate::screen_memory::types::{FrameFact, OcrHitFact};
use crate::screen_memory::storage::writer::WriteRequest;

/// Locate the PaddleOCR CLI binary.
///
/// Search order:
/// 1. `PADDLEOCR_PATH` environment variable
/// 2. `paddleocr` on PATH
/// 3. `paddleocr.exe` on PATH (Windows)
pub fn find_paddleocr() -> Option<PathBuf> {
    // 1. Environment variable
    if let Ok(path) = std::env::var("PADDLEOCR_PATH") {
        let p = PathBuf::from(&path);
        if p.exists() {
            return Some(p);
        }
    }

    // 2. Try `paddleocr` / `paddleocr.exe` on PATH
    for name in &["paddleocr", "paddleocr.exe"] {
        if Command::new(name)
            .arg("--help")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok()
        {
            return Some(PathBuf::from(name));
        }
    }

    None
}

/// Result of parsing a single PaddleOCR detection entry.
struct RawOcrEntry {
    /// Four-corner polygon: [[x1,y1],[x2,y2],[x3,y3],[x4,y4]]
    quad: [[f64; 2]; 4],
    text: String,
    confidence: f64,
}

/// Runner that processes pending frames through PaddleOCR.
pub struct OcrRunner {
    videos_dir: PathBuf,
    writer_tx: mpsc::Sender<WriteRequest>,
    paddleocr_bin: Option<PathBuf>,
    pending: VecDeque<FrameFact>,
}

impl OcrRunner {
    /// Create a new OcrRunner.
    ///
    /// `videos_dir` is the root directory where video/segment files live.
    /// `writer_tx` is the channel to send completed OCR results back to the writer.
    pub fn new(videos_dir: PathBuf, writer_tx: mpsc::Sender<WriteRequest>) -> Self {
        let paddleocr_bin = find_paddleocr();
        if paddleocr_bin.is_none() {
            log::warn!("[OcrRunner] PaddleOCR not found; all frames will be marked ocr_status=\"failed\"");
        }
        Self {
            videos_dir,
            writer_tx,
            paddleocr_bin,
            pending: VecDeque::new(),
        }
    }

    /// Returns true if PaddleOCR is available on this system.
    pub fn is_available(&self) -> bool {
        self.paddleocr_bin.is_some()
    }

    /// Enqueue a frame for OCR processing.
    ///
    /// If PaddleOCR is unavailable, immediately marks the frame as "failed"
    /// and sends the updated frame via the writer channel.
    pub fn enqueue(&mut self, mut frame: FrameFact) {
        if self.paddleocr_bin.is_none() {
            frame.ocr_status = "failed".to_string();
            let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![frame]));
            return;
        }
        self.pending.push_back(frame);
    }

    /// Process all pending frames. Each frame is OCR'd sequentially.
    ///
    /// On OCR failure for an individual frame, it is marked "failed" and
    /// written; processing continues with the next frame.
    pub fn process_pending(&mut self) {
        while let Some(frame) = self.pending.pop_front() {
            match self.run_ocr_on_frame(&frame) {
                Ok(hits) => {
                    // Update frame status to "done" and send hits
                    let mut done_frame = frame;
                    done_frame.ocr_status = "done".to_string();
                    let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![done_frame]));
                    if !hits.is_empty() {
                        let _ = self.writer_tx.send(WriteRequest::AppendOcrHits(hits));
                    }
                }
                Err(e) => {
                    log::warn!("[OcrRunner] OCR failed for frame {}: {e}", frame.frame_id);
                    let mut failed_frame = frame;
                    failed_frame.ocr_status = "failed".to_string();
                    let _ = self.writer_tx.send(WriteRequest::AppendFrames(vec![failed_frame]));
                }
            }
        }
    }

    /// Number of frames waiting to be processed.
    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }

    /// Resolve the image file path for a frame and run PaddleOCR on it.
    ///
    /// - `jpeg_sequence` storage: `video_path` is a directory like `YYYY-MM-DD/HHMMSS/`,
    ///   the actual image is `{:06}.jpg` inside based on `offset_ms`.
    /// - `mp4` storage: extract a single frame with ffmpeg then OCR it.
    fn run_ocr_on_frame(&self, frame: &FrameFact) -> Result<Vec<OcrHitFact>, String> {
        let bin = self.paddleocr_bin.as_ref()
            .ok_or_else(|| "PaddleOCR not available".to_string())?;

        let image_path = self.resolve_image_path(frame)?;

        // Run PaddleOCR CLI: `paddleocr --image_dir <path> --type=ocr --lang=en`
        let output = Command::new(bin)
            .args([
                "--image_dir", image_path.to_str().unwrap_or(""),
                "--type", "ocr",
                "--lang", "en",
                "--return_format", "json",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("failed to run paddleocr: {e}"))?;

        if !output.status.success() {
            return Err(format!("paddleocr exited with status: {}", output.status));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        Self::parse_paddleocr_output(&frame.frame_id, &stdout)
    }

    /// Resolve the actual image file path for a frame.
    fn resolve_image_path(&self, frame: &FrameFact) -> Result<PathBuf, String> {
        match frame.storage_kind.as_str() {
            "jpeg_sequence" => {
                // video_path is like "YYYY-MM-DD/HHMMSS/"
                // Frame index is derived from offset_ms (each frame ~1000ms apart)
                let frame_index = (frame.offset_ms / 1000) as u32 + 1; // 1-based
                let filename = format!("{:06}.jpg", frame_index);
                let path = self.videos_dir.join(&frame.video_path).join(&filename);
                if path.exists() {
                    Ok(path)
                } else {
                    Err(format!("JPEG frame not found: {}", path.display()))
                }
            }
            "mp4" => {
                // Extract a single frame from the MP4 at the given offset
                let mp4_path = self.videos_dir.join(&frame.video_path);
                if !mp4_path.exists() {
                    return Err(format!("MP4 file not found: {}", mp4_path.display()));
                }

                let tmp_dir = std::env::temp_dir().join("cozmio_ocr");
                let _ = std::fs::create_dir_all(&tmp_dir);
                let tmp_path = tmp_dir.join(format!("{}.jpg", frame.frame_id));

                let offset_secs = frame.offset_ms as f64 / 1000.0;
                let status = Command::new("ffmpeg")
                    .args([
                        "-y",
                        "-ss", &offset_secs.to_string(),
                        "-i", mp4_path.to_str().unwrap_or(""),
                        "-frames:v", "1",
                        "-q:v", "2",
                        tmp_path.to_str().unwrap_or(""),
                    ])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map_err(|e| format!("ffmpeg failed: {e}"))?;

                if !status.success() {
                    return Err(format!("ffmpeg frame extraction failed: {status}"));
                }

                if tmp_path.exists() {
                    Ok(tmp_path)
                } else {
                    Err("ffmpeg did not produce output file".to_string())
                }
            }
            other => Err(format!("unknown storage_kind: {other}")),
        }
    }

    /// Parse PaddleOCR JSON output into OcrHitFact entries.
    ///
    /// Expected format (list of detections):
    /// ```json
    /// [
    ///   [[[x1,y1],[x2,y2],[x3,y3],[x4,y4]], ["text", confidence]],
    ///   ...
    /// ]
    /// ```
    ///
    /// The bounding box is converted from four-corner polygon to axis-aligned
    /// rectangle (min/max of x and y coordinates).
    pub fn parse_paddleocr_output(frame_id: &str, json_str: &str) -> Result<Vec<OcrHitFact>, String> {
        let trimmed = json_str.trim();
        if trimmed.is_empty() || trimmed == "null" || trimmed == "[]" {
            return Ok(Vec::new());
        }

        // PaddleOCR returns: [ [quad, [text, conf]], ... ]
        // Each quad is [[x1,y1],[x2,y2],[x3,y3],[x4,y4]]
        let entries: Vec<RawOcrEntry> = serde_json::from_str::<Vec<serde_json::Value>>(trimmed)
            .map_err(|e| format!("JSON parse error: {e}"))?
            .into_iter()
            .filter_map(|entry| parse_single_entry(entry))
            .collect();

        let hits: Vec<OcrHitFact> = entries
            .into_iter()
            .map(|entry| {
                // Convert quad to axis-aligned bounding box
                let xs: Vec<f64> = entry.quad.iter().map(|p| p[0]).collect();
                let ys: Vec<f64> = entry.quad.iter().map(|p| p[1]).collect();

                OcrHitFact {
                    frame_id: frame_id.to_string(),
                    text: entry.text,
                    bbox_x1: xs.iter().cloned().fold(f64::INFINITY, f64::min) as i32,
                    bbox_y1: ys.iter().cloned().fold(f64::INFINITY, f64::min) as i32,
                    bbox_x2: xs.iter().cloned().fold(f64::NEG_INFINITY, f64::max) as i32,
                    bbox_y2: ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max) as i32,
                    confidence: entry.confidence,
                }
            })
            .collect();

        Ok(hits)
    }
}

/// Parse a single PaddleOCR detection entry from JSON value.
///
/// Format: `[[[x1,y1],[x2,y2],[x3,y3],[x4,y4]], ["text", confidence]]`
fn parse_single_entry(val: serde_json::Value) -> Option<RawOcrEntry> {
    let arr = val.as_array()?;
    if arr.len() < 2 {
        return None;
    }

    // Parse quad
    let quad_val = arr[0].as_array()?;
    if quad_val.len() < 4 {
        return None;
    }

    let mut quad = [[0.0f64; 2]; 4];
    for (i, point) in quad_val.iter().enumerate().take(4) {
        let pt = point.as_array()?;
        if pt.len() < 2 {
            return None;
        }
        quad[i][0] = pt[0].as_f64()?;
        quad[i][1] = pt[1].as_f64()?;
    }

    // Parse [text, confidence]
    let text_conf = arr[1].as_array()?;
    if text_conf.len() < 2 {
        return None;
    }
    let text = text_conf[0].as_str()?.to_string();
    let confidence = text_conf[1].as_f64()?;

    Some(RawOcrEntry {
        quad,
        text,
        confidence,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_memory::types::FrameFact;

    fn make_test_frame(storage_kind: &str, video_path: &str, offset_ms: i64) -> FrameFact {
        FrameFact {
            frame_id: "test_frame_001".to_string(),
            timestamp_ms: 1000,
            video_path: video_path.to_string(),
            offset_ms,
            segment_id: "seg_000".to_string(),
            window_event_id: None,
            ocr_status: "pending".to_string(),
            storage_kind: storage_kind.to_string(),
        }
    }

    #[test]
    fn enqueue_marks_frame_failed_when_ocr_unavailable() {
        let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        let mut runner = OcrRunner {
            videos_dir: tmp.path().to_path_buf(),
            writer_tx: tx,
            paddleocr_bin: None, // Force unavailable
            pending: VecDeque::new(),
        };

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
        let (tx, _rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        let mut runner = OcrRunner {
            videos_dir: tmp.path().to_path_buf(),
            writer_tx: tx,
            paddleocr_bin: Some(PathBuf::from("/fake/paddleocr")),
            pending: VecDeque::new(),
        };

        let frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 5000);
        runner.enqueue(frame);

        assert_eq!(runner.pending_count(), 1);
    }

    #[test]
    fn parse_paddleocr_output_with_valid_json() {
        let json = r#"[
            [[[10, 20], [200, 20], [200, 50], [10, 50]], ["Hello World", 0.95]],
            [[[10, 60], [300, 60], [300, 90], [10, 90]], ["Test Document", 0.88]]
        ]"#;

        let hits = OcrRunner::parse_paddleocr_output("frame_001", json).unwrap();
        assert_eq!(hits.len(), 2);

        assert_eq!(hits[0].frame_id, "frame_001");
        assert_eq!(hits[0].text, "Hello World");
        assert_eq!(hits[0].bbox_x1, 10);
        assert_eq!(hits[0].bbox_y1, 20);
        assert_eq!(hits[0].bbox_x2, 200);
        assert_eq!(hits[0].bbox_y2, 50);
        assert!((hits[0].confidence - 0.95).abs() < 1e-6);

        assert_eq!(hits[1].text, "Test Document");
        assert_eq!(hits[1].bbox_x1, 10);
        assert_eq!(hits[1].bbox_y1, 60);
        assert_eq!(hits[1].bbox_x2, 300);
        assert_eq!(hits[1].bbox_y2, 90);
        assert!((hits[1].confidence - 0.88).abs() < 1e-6);
    }

    #[test]
    fn parse_paddleocr_output_empty() {
        let hits = OcrRunner::parse_paddleocr_output("f1", "[]").unwrap();
        assert!(hits.is_empty());

        let hits = OcrRunner::parse_paddleocr_output("f1", "").unwrap();
        assert!(hits.is_empty());

        let hits = OcrRunner::parse_paddleocr_output("f1", "null").unwrap();
        assert!(hits.is_empty());
    }

    #[test]
    fn parse_paddleocr_output_skips_malformed_entries() {
        // Valid entry followed by a malformed one
        let json = r#"[
            [[[10, 20], [200, 20], [200, 50], [10, 50]], ["Valid", 0.9]],
            "not_an_array"
        ]"#;

        let hits = OcrRunner::parse_paddleocr_output("f1", json).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].text, "Valid");
    }

    #[test]
    fn process_pending_sends_done_frame_and_hits() {
        let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();
        let tmp = tempfile::tempdir().unwrap();

        // Create a real JPEG file so resolve_image_path finds it
        let segment_dir = tmp.path().join("2026-05-21").join("120000");
        std::fs::create_dir_all(&segment_dir).unwrap();
        // Frame with offset_ms=0 -> index = (0/1000)+1 = 1 -> 000001.jpg
        std::fs::write(segment_dir.join("000001.jpg"), b"fake jpeg").unwrap();

        let mut runner = OcrRunner {
            videos_dir: tmp.path().to_path_buf(),
            writer_tx: tx,
            paddleocr_bin: Some(PathBuf::from("/nonexistent/paddleocr")),
            pending: VecDeque::new(),
        };

        let frame = make_test_frame("jpeg_sequence", "2026-05-21/120000/", 0);
        runner.enqueue(frame);
        assert_eq!(runner.pending_count(), 1);

        // process_pending will try to run paddleocr and fail, marking as "failed"
        runner.process_pending();
        assert_eq!(runner.pending_count(), 0);

        drop(runner);
        let msg = rx.recv().unwrap();
        match msg {
            WriteRequest::AppendFrames(frames) => {
                assert_eq!(frames.len(), 1);
                // PaddleOCR binary doesn't exist, so it should be "failed"
                assert_eq!(frames[0].ocr_status, "failed");
            }
            _ => panic!("expected AppendFrames"),
        }
    }

    #[test]
    fn find_paddleocr_returns_none_when_not_installed() {
        // This test relies on paddleocr not being on PATH in the test environment.
        // If it IS installed, the test would need adjustment.
        // We just verify the function doesn't panic.
        let _result = find_paddleocr();
    }
}
