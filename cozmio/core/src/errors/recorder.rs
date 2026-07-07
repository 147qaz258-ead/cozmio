//! Unified error recording module.
//!
//! All modules write structured error entries to `errors/<module>/<error_type>.jsonl`.
//! JSONL format: one self-contained JSON object per line.
//! Rotation: single file > 10MB → renamed to .jsonl.1, .jsonl.2, etc.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

/// Maximum single file size before rotation (10 MB).
const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;

/// One error entry, serialized as a single JSONL line.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ErrorEntry {
    /// RFC 3339 timestamp when the error was recorded.
    pub timestamp: String,
    /// Module name (e.g. "ocr", "curator", "memory", "capture", "world").
    pub module: String,
    /// Error type (e.g. "engine_failures", "abstains", "write_failures", "aggregation_failure").
    pub error_type: String,
    /// Severity level: "error", "warn", "info".
    pub severity: String,
    /// Additional structured data about the error.
    pub payload: serde_json::Value,
}

/// Summary of errors across all modules.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, Default)]
pub struct ErrorSummary {
    pub total_entries: usize,
    pub by_module: std::collections::HashMap<String, usize>,
    pub by_severity: std::collections::HashMap<String, usize>,
}

/// Record an error to `errors/<module>/<error_type>.jsonl`.
///
/// Creates the directory and file if they don't exist. Rotates the file
/// if it exceeds `MAX_FILE_BYTES`. Write failures are logged as warnings
/// but do not propagate (best-effort).
pub fn record_error(base_dir: &Path, module: &str, error_type: &str, entry: ErrorEntry) {
    let module_dir = base_dir.join("errors").join(module);
    if let Err(e) = fs::create_dir_all(&module_dir) {
        log::warn!(
            "[ErrorRecorder] failed to create dir {}: {}",
            module_dir.display(),
            e
        );
        return;
    }

    let log_path = module_dir.join(format!("{error_type}.jsonl"));

    // Rotate if the file is too large.
    rotate_if_needed(&log_path);

    // Serialize and append.
    let line = match serde_json::to_string(&entry) {
        Ok(json) => json,
        Err(e) => {
            log::warn!(
                "[ErrorRecorder] failed to serialize error entry for {}/{}: {}",
                module,
                error_type,
                e
            );
            return;
        }
    };

    match OpenOptions::new().create(true).append(true).open(&log_path) {
        Ok(mut file) => {
            if let Err(e) = writeln!(file, "{}", line) {
                log::warn!(
                    "[ErrorRecorder] write failed for {}: {}",
                    log_path.display(),
                    e
                );
            }
        }
        Err(e) => {
            log::warn!(
                "[ErrorRecorder] failed to open {}: {}",
                log_path.display(),
                e
            );
        }
    }
}

/// Generate a summary of all errors in the errors/ directory.
///
/// Walks all `.jsonl` files, counts entries by module and severity.
/// Skips lines that cannot be parsed. Writes summary to `errors/summary.json`.
pub fn generate_summary(base_dir: &Path) -> ErrorSummary {
    let errors_dir = base_dir.join("errors");
    if !errors_dir.is_dir() {
        return ErrorSummary::default();
    }

    let mut summary = ErrorSummary::default();

    // Walk all .jsonl files
    if let Ok(entries) = fs::read_dir(&errors_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if let Ok(module_entries) = fs::read_dir(&path) {
                    for file_entry in module_entries.flatten() {
                        let file_path = file_entry.path();
                        if file_path.extension().map(|e| e == "jsonl").unwrap_or(false) {
                            count_entries_in_file(&file_path, &mut summary);
                        }
                    }
                }
            }
        }
    }

    // Write summary.json
    let summary_path = base_dir.join("errors").join("summary.json");
    if let Ok(json) = serde_json::to_string_pretty(&summary) {
        let _ = fs::write(&summary_path, json);
    }

    summary
}

fn count_entries_in_file(file_path: &Path, summary: &mut ErrorSummary) {
    if let Ok(content) = fs::read_to_string(file_path) {
        for line in content.lines() {
            if line.trim().is_empty() {
                continue;
            }
            summary.total_entries += 1;
            if let Ok(entry) = serde_json::from_str::<ErrorEntry>(line) {
                *summary.by_module.entry(entry.module.clone()).or_insert(0) += 1;
                *summary
                    .by_severity
                    .entry(entry.severity.clone())
                    .or_insert(0) += 1;
            }
            // Lines that fail to parse are still counted in total_entries
        }
    }
}

/// Rotate the file if it exceeds MAX_FILE_BYTES.
///
/// Renames: `.jsonl` → `.jsonl.1`, `.jsonl.1` → `.jsonl.2`, etc.
/// Max 5 rotated files. The oldest (`.jsonl.5`) is deleted.
fn rotate_if_needed(log_path: &Path) {
    let file_size = match fs::metadata(log_path) {
        Ok(meta) => meta.len(),
        Err(_) => return, // File doesn't exist yet, no rotation needed
    };

    if file_size < MAX_FILE_BYTES {
        return;
    }

    // Shift rotated files: .5 → delete, .4 → .5, .3 → .4, .2 → .3, .1 → .2
    for i in (1..=5).rev() {
        let rotated = log_path.with_extension(format!("jsonl.{}", i));
        if rotated.exists() {
            if i == 5 {
                let _ = fs::remove_file(&rotated);
            } else {
                let next = log_path.with_extension(format!("jsonl.{}", i + 1));
                let _ = fs::rename(&rotated, &next);
            }
        }
    }

    // Rename current file to .jsonl.1
    let first_rotated = log_path.with_extension("jsonl.1");
    let _ = fs::rename(log_path, &first_rotated);
}

/// Helper to create a timestamp string in RFC 3339 format.
pub fn now_iso8601() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    fn make_entry(module: &str, error_type: &str, severity: &str) -> ErrorEntry {
        ErrorEntry {
            timestamp: "2026-06-23T00:00:00.000Z".to_string(),
            module: module.to_string(),
            error_type: error_type.to_string(),
            severity: severity.to_string(),
            payload: serde_json::json!({ "message": "test error" }),
        }
    }

    #[test]
    fn record_creates_jsonl_file() {
        let dir = temp_dir();
        let entry = make_entry("ocr", "engine_failures", "error");
        record_error(dir.path(), "ocr", "engine_failures", entry);

        let log_path = dir
            .path()
            .join("errors")
            .join("ocr")
            .join("engine_failures.jsonl");
        assert!(log_path.exists());

        let content = fs::read_to_string(&log_path).unwrap();
        let parsed: serde_json::Value = serde_json::from_str(content.trim()).unwrap();
        assert_eq!(parsed["module"], "ocr");
        assert_eq!(parsed["error_type"], "engine_failures");
        assert_eq!(parsed["severity"], "error");
    }

    #[test]
    fn generate_summary_counts_entries() {
        let dir = temp_dir();

        // Write 3 entries across 2 modules
        for i in 0..3 {
            let entry = ErrorEntry {
                timestamp: format!("2026-06-23T00:00:{:02}.000Z", i),
                module: "ocr".to_string(),
                error_type: "engine_failures".to_string(),
                severity: "error".to_string(),
                payload: serde_json::json!({ "idx": i }),
            };
            record_error(dir.path(), "ocr", "engine_failures", entry);
        }

        let entry2 = make_entry("curator", "abstains", "warn");
        record_error(dir.path(), "curator", "abstains", entry2);

        let summary = generate_summary(dir.path());
        assert_eq!(summary.total_entries, 4);
        assert_eq!(*summary.by_module.get("ocr").unwrap_or(&0), 3);
        assert_eq!(*summary.by_module.get("curator").unwrap_or(&0), 1);
        assert_eq!(*summary.by_severity.get("error").unwrap_or(&0), 3);
        assert_eq!(*summary.by_severity.get("warn").unwrap_or(&0), 1);

        // Verify summary.json was written
        let summary_path = dir.path().join("errors").join("summary.json");
        assert!(summary_path.exists());
    }

    #[test]
    fn rotation_on_large_file() {
        let dir = temp_dir();

        let module_dir = dir.path().join("errors").join("test_mod");
        fs::create_dir_all(&module_dir).unwrap();
        let log_path = module_dir.join("test_type.jsonl");

        // Write a file that exceeds MAX_FILE_BYTES (10 MB)
        {
            let mut file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_path)
                .unwrap();
            // Each line is ~160 bytes; 70_000 lines ≈ 11 MB
            let big_line = format!(
                "{{\"timestamp\":\"2026-06-23T00:00:00Z\",\"module\":\"test_mod\",\"error_type\":\"test_type\",\"severity\":\"error\",\"payload\":{{\"data\":\"{}\"}}}}\n",
                "x".repeat(100)
            );
            for _ in 0..70_000 {
                let _ = write!(file, "{}", big_line);
            }
        }

        // Verify the file is large enough to trigger rotation
        let size_before = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
        assert!(
            size_before >= MAX_FILE_BYTES,
            "pre-condition: file must be >= 10MB, got {} bytes",
            size_before
        );

        // Now record one more entry, which should trigger rotation
        let entry = make_entry("test_mod", "test_type", "error");
        record_error(dir.path(), "test_mod", "test_type", entry);

        // The original file should have been rotated to .jsonl.1
        let rotated_path = log_path.with_extension("jsonl.1");
        assert!(
            rotated_path.exists(),
            "rotated file .jsonl.1 should exist after rotation"
        );

        // The current file should exist and be much smaller (just one entry)
        assert!(
            log_path.exists(),
            "current .jsonl file should exist after rotation"
        );
        let size_after = fs::metadata(&log_path).map(|m| m.len()).unwrap_or(0);
        assert!(
            size_after < MAX_FILE_BYTES,
            "current file should be < 10MB after rotation, got {} bytes",
            size_after
        );
    }
}
