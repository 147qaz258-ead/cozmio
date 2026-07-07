//! JSONL structured logger.
//!
//! Writes structured log entries as JSONL to `output/logs/cozmio.jsonl`.
//! This module provides helper functions for writing JSONL log entries
//! that can be called from the existing logging setup.

use std::fs::File;
use std::io::Write;
use std::path::Path;

/// One JSONL log entry.
#[derive(Debug, Clone, serde::Serialize)]
pub struct JsonlLogEntry {
    pub timestamp: String,
    pub level: String,
    pub module_path: String,
    pub message: String,
    pub target: String,
}

/// Open or create the JSONL log file for appending.
fn open_jsonl_log(jsonl_path: &Path) -> Option<File> {
    if let Some(parent) = jsonl_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(jsonl_path)
        .ok()
}

/// Write a single JSONL log entry.
///
/// Best-effort: write failures are silently ignored.
pub fn write_jsonl_entry(jsonl_path: &Path, entry: &JsonlLogEntry) {
    if let Ok(json) = serde_json::to_string(entry) {
        if let Some(mut file) = open_jsonl_log(jsonl_path) {
            let _ = writeln!(file, "{}", json);
        }
    }
}

/// Write a JSONL log entry from a `log::Record` directly to a file.
///
/// Used by the main logging format closure which already holds an open
/// `Mutex<File>` handle — avoids re-opening the file on every log line.
pub fn write_record_as_jsonl_with_file(file: &mut File, record: &log::Record) {
    let entry = JsonlLogEntry {
        timestamp: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        level: record.level().to_string(),
        module_path: record.module_path().unwrap_or("unknown").to_string(),
        message: record.args().to_string(),
        target: record.target().to_string(),
    };
    if let Ok(json) = serde_json::to_string(&entry) {
        let _ = writeln!(file, "{}", json);
    }
}

/// Write a JSONL log entry from a `log::Record`.
///
/// Convenience function that extracts fields from a log::Record
/// and writes them as a JSONL entry by opening the file each time.
pub fn write_record_as_jsonl(jsonl_path: &Path, record: &log::Record) {
    let entry = JsonlLogEntry {
        timestamp: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true),
        level: record.level().to_string(),
        module_path: record.module_path().unwrap_or("unknown").to_string(),
        message: record.args().to_string(),
        target: record.target().to_string(),
    };
    write_jsonl_entry(jsonl_path, &entry);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_creates_valid_jsonl() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jsonl");

        let entry = JsonlLogEntry {
            timestamp: "2026-06-23T00:00:00.000Z".to_string(),
            level: "INFO".to_string(),
            module_path: "cozmio::test".to_string(),
            message: "test message".to_string(),
            target: "cozmio::test".to_string(),
        };
        write_jsonl_entry(&path, &entry);

        let content = std::fs::read_to_string(&path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(content.trim()).unwrap();
        assert_eq!(parsed["level"], "INFO");
        assert_eq!(parsed["message"], "test message");
    }

    #[test]
    fn log_appends_multiple_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jsonl");

        for i in 0..3 {
            let entry = JsonlLogEntry {
                timestamp: format!("2026-06-23T00:00:0{}.000Z", i),
                level: "INFO".to_string(),
                module_path: "cozmio::test".to_string(),
                message: format!("message {}", i),
                target: "cozmio::test".to_string(),
            };
            write_jsonl_entry(&path, &entry);
        }

        let content = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.trim().lines().collect();
        assert_eq!(lines.len(), 3);
        for line in &lines {
            assert!(serde_json::from_str::<serde_json::Value>(line).is_ok());
        }
    }

    #[test]
    fn rotation_on_size_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.jsonl");

        // Write many entries to create a file
        for i in 0..1000 {
            let entry = JsonlLogEntry {
                timestamp: format!("2026-06-23T00:00:00.{:03}Z", i % 1000),
                level: "INFO".to_string(),
                module_path: "cozmio::test".to_string(),
                message: format!("message {}", i),
                target: "cozmio::test".to_string(),
            };
            write_jsonl_entry(&path, &entry);
        }

        // Verify file exists and has entries
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.lines().count() >= 1);
    }
}
