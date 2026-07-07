//! RP-9: Per-frame OCR error log.
//!
//! Records genuine OCR engine failures (NOT queue drops) as JSONL entries
//! in `<screen_memory_dir>/ocr_errors.jsonl`. Each line is a self-contained
//! JSON object with timestamp, frame_id, error_stage, and error_message.
//!
//! The file is rotated when it exceeds `MAX_ERROR_LOG_LINES` entries: the
//! oldest entries are discarded, keeping only the most recent ones.
//! Write failures are logged as warnings but are non-fatal.

use std::fs::{File, OpenOptions};
use std::io::{BufRead, Write};
use std::path::Path;

/// Maximum number of lines to keep in the error log. When exceeded,
/// the file is truncated to keep only the most recent entries.
const MAX_ERROR_LOG_LINES: usize = 10000;

/// One OCR error entry, serialized as a single JSONL line.
#[derive(Debug, Clone, serde::Serialize)]
pub struct OcrErrorEntry {
    /// RFC 3339 timestamp when the error was recorded.
    pub timestamp: String,
    /// Frame ID that triggered the error.
    pub frame_id: String,
    /// Pipeline stage where the error occurred (e.g. "image_resolve", "uia_extract", "winocr_extract").
    pub error_stage: String,
    /// Human-readable error message.
    pub error_message: String,
}

/// Append one OCR error entry to `<screen_memory_dir>/ocr_errors.jsonl`.
///
/// If the file does not exist, it is created. If it already has more than
/// `MAX_ERROR_LOG_LINES` lines, it is rotated (truncated to keep only the
/// last `MAX_ERROR_LOG_LINES` lines). Write failures are logged as warnings
/// but do not propagate.
pub fn write_ocr_error(entry: &OcrErrorEntry, screen_memory_dir: &Path) {
    let log_path = screen_memory_dir.join("ocr_errors.jsonl");

    // Serialize and append first.
    let line = match serde_json::to_string(entry) {
        Ok(json) => json,
        Err(e) => {
            log::warn!(
                "[OcrErrorLog] failed to serialize error entry for frame {}: {}",
                entry.frame_id,
                e
            );
            return;
        }
    };

    match OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(mut file) => {
            if let Err(e) = writeln!(file, "{}", line) {
                log::warn!(
                    "[OcrErrorLog] write failed for {}: {}",
                    log_path.display(),
                    e
                );
            }
        }
        Err(e) => {
            log::warn!("[OcrErrorLog] failed to open {}: {}", log_path.display(), e);
        }
    }

    // Rotate after append — if the file exceeded MAX_ERROR_LOG_LINES,
    // rewrite keeping only the last MAX_ERROR_LOG_LINES lines.
    if let Err(e) = rotate_if_needed(&log_path) {
        log::warn!(
            "[OcrErrorLog] rotation check failed for {}: {}",
            log_path.display(),
            e
        );
    }
}

/// If the file has more than MAX_ERROR_LOG_LINES lines, rewrite it keeping
/// only the last MAX_ERROR_LOG_LINES lines.
fn rotate_if_needed(log_path: &Path) -> std::io::Result<()> {
    if !log_path.exists() {
        return Ok(());
    }

    let file = File::open(log_path)?;
    let reader = std::io::BufReader::new(file);
    let lines: Vec<String> = reader.lines().filter_map(|l| l.ok()).collect();

    if lines.len() <= MAX_ERROR_LOG_LINES {
        return Ok(());
    }

    let keep_from = lines.len() - MAX_ERROR_LOG_LINES;
    let kept: &[String] = &lines[keep_from..];

    let tmp_path = log_path.with_extension("jsonl.tmp");
    let mut tmp_file = File::create(&tmp_path)?;
    for line in kept {
        writeln!(tmp_file, "{}", line)?;
    }
    drop(tmp_file);

    std::fs::rename(&tmp_path, log_path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    fn make_entry(frame_id: &str, stage: &str, msg: &str) -> OcrErrorEntry {
        OcrErrorEntry {
            timestamp: "2026-06-21T00:00:00Z".to_string(),
            frame_id: frame_id.to_string(),
            error_stage: stage.to_string(),
            error_message: msg.to_string(),
        }
    }

    #[test]
    fn writes_single_entry() {
        let dir = temp_dir();
        let entry = make_entry("frame001", "uia_extract", "timeout");
        write_ocr_error(&entry, dir.path());

        let content =
            std::fs::read_to_string(dir.path().join("ocr_errors.jsonl")).expect("read file");
        let parsed: serde_json::Value = serde_json::from_str(content.trim()).unwrap();
        assert_eq!(parsed["frame_id"], "frame001");
        assert_eq!(parsed["error_stage"], "uia_extract");
    }

    #[test]
    fn appends_multiple_entries() {
        let dir = temp_dir();
        write_ocr_error(&make_entry("f1", "stage1", "msg1"), dir.path());
        write_ocr_error(&make_entry("f2", "stage2", "msg2"), dir.path());

        let content =
            std::fs::read_to_string(dir.path().join("ocr_errors.jsonl")).expect("read file");
        let lines: Vec<&str> = content.trim().lines().collect();
        assert_eq!(lines.len(), 2);

        let first: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(first["frame_id"], "f1");
        let second: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(second["frame_id"], "f2");
    }

    #[test]
    fn rotates_when_exceeds_limit() {
        let dir = temp_dir();
        // Write more than MAX_ERROR_LOG_LINES entries.
        for i in 0..(MAX_ERROR_LOG_LINES + 100) {
            let entry = make_entry(&format!("frame_{:06}", i), "stage", &format!("error {}", i));
            write_ocr_error(&entry, dir.path());
        }

        let content =
            std::fs::read_to_string(dir.path().join("ocr_errors.jsonl")).expect("read file");
        let line_count = content.lines().count();
        assert_eq!(
            line_count, MAX_ERROR_LOG_LINES,
            "should have been rotated to MAX_ERROR_LOG_LINES"
        );

        // The first entry should be frame_000100 (oldest kept after rotation).
        let first_line = content.lines().next().unwrap();
        let first: serde_json::Value = serde_json::from_str(first_line).unwrap();
        assert_eq!(first["frame_id"], "frame_000100");
    }

    #[test]
    fn creates_file_if_missing() {
        let dir = temp_dir();
        assert!(!dir.path().join("ocr_errors.jsonl").exists());
        write_ocr_error(&make_entry("f1", "s1", "m1"), dir.path());
        assert!(dir.path().join("ocr_errors.jsonl").exists());
    }
}
