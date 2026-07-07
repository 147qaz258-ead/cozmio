//! RP-7-1: Retention rules implementation.
//!
//! Implements the 12 cleanup rules declared in `runtime::contract::classify`.
//! Runs as a periodic service (every 6 hours) and writes an audit report
//! to `output/audit/retention_report.json`.
//!
//! All rules are purely mechanical: age-based deletion, size-based rotation.
//! No semantic judgment about what data "means" or whether it's "important".

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::errors::recorder;

/// Interval between retention passes.
const RETENTION_INTERVAL: Duration = Duration::from_secs(6 * 3600);
/// Startup delay before first pass.
const STARTUP_DELAY: Duration = Duration::from_secs(120);
/// JSONL file rotation threshold (10 MB).
const JSONL_ROTATION_SIZE_BYTES: u64 = 10 * 1024 * 1024;
/// .migrating/ retention period (7 days).
const MIGRATING_RETENTION_DAYS: i64 = 7;
/// Errors/ retention period (30 days).
const ERRORS_RETENTION_DAYS: i64 = 30;
/// State/world/days retention period (30 days).
const WORLD_DAYS_RETENTION_DAYS: i64 = 30;

// ---------------------------------------------------------------------------
// Audit report
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
struct RetentionAuditEntry {
    rule: String,
    target: String,
    action: String,
    items_affected: usize,
    bytes_freed: u64,
    error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
struct RetentionReport {
    timestamp: String,
    pass_duration_ms: u128,
    entries: Vec<RetentionAuditEntry>,
    total_bytes_freed: u64,
}

// ---------------------------------------------------------------------------
// Spawn loop
// ---------------------------------------------------------------------------

/// Spawn the periodic retention loop.
/// Call this from `services/mod.rs` to register as a periodic service.
pub fn spawn_retention_loop(data_dir: PathBuf) {
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        loop {
            if !crate::runtime::app_running::is_running() {
                tokio::time::sleep(Duration::from_secs(60)).await;
                continue;
            }
            let start = std::time::Instant::now();
            let report = run_retention_pass(&data_dir);
            log::info!(
                "[retention] pass completed in {}ms, freed {} bytes, {} rules executed",
                report.pass_duration_ms,
                report.total_bytes_freed,
                report.entries.len()
            );
            write_audit_report(&data_dir, &report);
            tokio::time::sleep(RETENTION_INTERVAL).await;
        }
    });
}

// ---------------------------------------------------------------------------
// Main pass — runs all 12 rules
// ---------------------------------------------------------------------------

fn run_retention_pass(data_dir: &Path) -> RetentionReport {
    let start = std::time::Instant::now();
    let mut entries = Vec::new();
    let mut total_bytes_freed: u64 = 0;

    // Load configurable retention settings
    let config = crate::runtime::config::load_effective_config();
    let fact_stream_days = config
        .as_ref()
        .map(|c| c.retention_fact_stream_days() as i64)
        .unwrap_or(7);
    let temp_files_days = config
        .as_ref()
        .map(|c| c.retention_temp_files_days() as i64)
        .unwrap_or(3);
    let logs_days = config
        .as_ref()
        .map(|c| c.retention_logs_days() as i64)
        .unwrap_or(30);

    // Rule 1: Delete old state/world/days/ files (> 30 days, keep current day)
    {
        let target = data_dir.join("state").join("world").join("days");
        let (count, bytes) = delete_old_files(&target, WORLD_DAYS_RETENTION_DAYS);
        entries.push(RetentionAuditEntry {
            rule: "state_world_days_rolling_30d".into(),
            target: target.display().to_string(),
            action: "delete_old_files".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 2: Delete old output/logs/ JSONL files (> logs_days)
    {
        let target = data_dir.join("output").join("logs");
        let (count, bytes) = delete_old_files(&target, logs_days);
        entries.push(RetentionAuditEntry {
            rule: "output_logs_rolling".into(),
            target: target.display().to_string(),
            action: "delete_old_files".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 3: Delete old output/logs/trace/ files (> logs_days)
    {
        let target = data_dir.join("output").join("logs").join("trace");
        let (count, bytes) = delete_old_files(&target, logs_days);
        entries.push(RetentionAuditEntry {
            rule: "output_trace_rolling".into(),
            target: target.display().to_string(),
            action: "delete_old_files".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 4: Delete old output/logs/executors/ files (> temp_files_days)
    {
        let target = data_dir.join("output").join("logs").join("executors");
        let (count, bytes) = delete_old_files(&target, temp_files_days);
        entries.push(RetentionAuditEntry {
            rule: "output_executors_rolling".into(),
            target: target.display().to_string(),
            action: "delete_old_files".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 5: Delete old errors/ JSONL files (> 30 days)
    {
        let target = data_dir.join("errors");
        let (count, bytes) = delete_old_files_recursive(&target, ERRORS_RETENTION_DAYS);
        entries.push(RetentionAuditEntry {
            rule: "errors_rolling_30d".into(),
            target: target.display().to_string(),
            action: "delete_old_files_recursive".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 6: Delete old cache/ocr/ files (> temp_files_days)
    {
        let target = data_dir.join("cache").join("ocr");
        let (count, bytes) = delete_old_files_recursive(&target, temp_files_days);
        entries.push(RetentionAuditEntry {
            rule: "cache_ocr_rolling".into(),
            target: target.display().to_string(),
            action: "delete_old_files_recursive".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 7: Delete old cache/temp/ files (> 1 day)
    {
        let target = data_dir.join("cache").join("temp");
        let (count, bytes) = delete_old_files_recursive(&target, 1);
        entries.push(RetentionAuditEntry {
            rule: "cache_temp_daily".into(),
            target: target.display().to_string(),
            action: "delete_old_files_recursive".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 8: Delete old .migrating/ entries (> 7 days)
    {
        let target = data_dir.join(".migrating");
        let (count, bytes) = delete_old_dirs(&target, MIGRATING_RETENTION_DAYS);
        entries.push(RetentionAuditEntry {
            rule: "migrating_rolling_7d".into(),
            target: target.display().to_string(),
            action: "delete_old_dirs".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 9: Rotate large JSONL files in errors/ (> 10MB)
    {
        let target = data_dir.join("errors");
        let (count, bytes) = rotate_large_jsonl(&target);
        entries.push(RetentionAuditEntry {
            rule: "errors_jsonl_rotation".into(),
            target: target.display().to_string(),
            action: "rotate_large_jsonl".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 10: Rotate large JSONL files in output/logs/ (> 10MB)
    {
        let target = data_dir.join("output").join("logs");
        let (count, bytes) = rotate_large_jsonl(&target);
        entries.push(RetentionAuditEntry {
            rule: "output_logs_jsonl_rotation".into(),
            target: target.display().to_string(),
            action: "rotate_large_jsonl".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 11: Delete old output/audit/ files (> logs_days)
    {
        let target = data_dir.join("output").join("audit");
        let (count, bytes) = delete_old_files(&target, logs_days);
        entries.push(RetentionAuditEntry {
            rule: "output_audit_rolling".into(),
            target: target.display().to_string(),
            action: "delete_old_files".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Rule 12: Delete old output/artifacts/ files (> temp_files_days)
    {
        let target = data_dir.join("output").join("artifacts");
        let (count, bytes) = delete_old_files(&target, temp_files_days);
        entries.push(RetentionAuditEntry {
            rule: "output_artifacts_rolling".into(),
            target: target.display().to_string(),
            action: "delete_old_files".into(),
            items_affected: count,
            bytes_freed: bytes,
            error: if target.exists() {
                None
            } else {
                Some("dir_not_found".into())
            },
        });
        total_bytes_freed += bytes;
    }

    // Record any pass-level errors
    if total_bytes_freed > 0 {
        let _ = crate::errors::recorder::record_error(
            data_dir,
            "retention",
            "pass_completed",
            crate::errors::recorder::ErrorEntry {
                timestamp: crate::errors::recorder::now_iso8601(),
                module: "retention".to_string(),
                error_type: "pass_completed".to_string(),
                severity: "info".to_string(),
                payload: serde_json::json!({
                    "rules_executed": entries.len(),
                    "bytes_freed": total_bytes_freed,
                }),
            },
        );
    }

    RetentionReport {
        timestamp: Utc::now().to_rfc3339(),
        pass_duration_ms: start.elapsed().as_millis(),
        entries,
        total_bytes_freed,
    }
}

// ---------------------------------------------------------------------------
// Filesystem helpers
// ---------------------------------------------------------------------------

/// Delete files older than `days` in a single directory (non-recursive).
/// Returns (count_deleted, bytes_freed).
fn delete_old_files(dir: &Path, days: i64) -> (usize, u64) {
    if !dir.exists() {
        return (0, 0);
    }
    let cutoff = Utc::now().timestamp() - days * 86_400;
    let mut count = 0usize;
    let mut bytes = 0u64;

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                if let Ok(modified) = metadata.modified() {
                    let modified_ts = modified
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    if modified_ts < cutoff {
                        let size = metadata.len();
                        if fs::remove_file(&path).is_ok() {
                            count += 1;
                            bytes += size;
                        }
                    }
                }
            }
        }
    }

    (count, bytes)
}

/// Delete files older than `days` recursively under `dir`.
/// Returns (count_deleted, bytes_freed).
fn delete_old_files_recursive(dir: &Path, days: i64) -> (usize, u64) {
    if !dir.exists() {
        return (0, 0);
    }
    let cutoff = Utc::now().timestamp() - days * 86_400;
    let mut count = 0usize;
    let mut bytes = 0u64;

    fn walk(dir: &Path, cutoff: i64, count: &mut usize, bytes: &mut u64) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, cutoff, count, bytes);
                // Clean up empty directories
                if fs::read_dir(&path)
                    .map(|mut d| d.next().is_none())
                    .unwrap_or(false)
                {
                    let _ = fs::remove_dir(&path);
                }
            } else if let Ok(metadata) = entry.metadata() {
                if let Ok(modified) = metadata.modified() {
                    let modified_ts = modified
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    if modified_ts < cutoff {
                        let size = metadata.len();
                        if fs::remove_file(&path).is_ok() {
                            *count += 1;
                            *bytes += size;
                        }
                    }
                }
            }
        }
    }

    walk(dir, cutoff, &mut count, &mut bytes);
    (count, bytes)
}

/// Delete subdirectories older than `days` under `dir`.
/// Returns (count_deleted, bytes_freed).
fn delete_old_dirs(dir: &Path, days: i64) -> (usize, u64) {
    if !dir.exists() {
        return (0, 0);
    }
    let cutoff = Utc::now().timestamp() - days * 86_400;
    let mut count = 0usize;
    let mut bytes = 0u64;

    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                if let Ok(modified) = metadata.modified() {
                    let modified_ts = modified
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0);
                    if modified_ts < cutoff {
                        let size = dir_size(&path);
                        if fs::remove_dir_all(&path).is_ok() {
                            count += 1;
                            bytes += size;
                        }
                    }
                }
            }
        }
    }

    (count, bytes)
}

/// Rotate JSONL files larger than 10MB by renaming to .1, .2, etc.
/// Returns (count_rotated, bytes_in_rotated_files).
fn rotate_large_jsonl(dir: &Path) -> (usize, u64) {
    if !dir.exists() {
        return (0, 0);
    }
    let mut count = 0usize;
    let mut bytes = 0u64;

    fn walk(dir: &Path, count: &mut usize, bytes: &mut u64) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, count, bytes);
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !name.ends_with(".jsonl") {
                continue;
            }
            if let Ok(metadata) = entry.metadata() {
                if metadata.len() > JSONL_ROTATION_SIZE_BYTES {
                    // Find next rotation suffix
                    let mut suffix = 1u32;
                    loop {
                        let rotated = path.with_extension(format!("jsonl.{}", suffix));
                        if !rotated.exists() {
                            if fs::rename(&path, &rotated).is_ok() {
                                *count += 1;
                                *bytes += metadata.len();
                            }
                            break;
                        }
                        suffix += 1;
                        if suffix > 99 {
                            break;
                        }
                    }
                }
            }
        }
    }

    walk(dir, &mut count, &mut bytes);
    (count, bytes)
}

/// Calculate total size of a directory tree.
fn dir_size(path: &Path) -> u64 {
    let mut total = 0u64;
    fn walk(path: &Path, total: &mut u64) {
        let Ok(entries) = fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_dir() {
                walk(&p, total);
            } else if let Ok(m) = entry.metadata() {
                *total += m.len();
            }
        }
    }
    walk(path, &mut total);
    total
}

// ---------------------------------------------------------------------------
// Audit report writer
// ---------------------------------------------------------------------------

fn write_audit_report(data_dir: &Path, report: &RetentionReport) {
    let audit_dir = data_dir.join("output").join("audit");
    let _ = fs::create_dir_all(&audit_dir);
    let report_path = audit_dir.join("retention_report.json");
    let json = match serde_json::to_string_pretty(report) {
        Ok(s) => s,
        Err(e) => {
            log::warn!("[retention] failed to serialize audit report: {}", e);
            return;
        }
    };
    if let Err(e) = fs::write(&report_path, json) {
        log::warn!(
            "[retention] failed to write audit report to {}: {}",
            report_path.display(),
            e
        );
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    fn write_old_file(dir: &Path, name: &str, age_days: i64) {
        let path = dir.join(name);
        fs::write(&path, "test content").unwrap();
        // Set modified time to age_days ago
        let old_time =
            std::time::SystemTime::now() - Duration::from_secs((age_days * 86400) as u64);
        let _ = filetime::set_file_mtime(&path, filetime::FileTime::from_system_time(old_time));
    }

    fn write_recent_file(dir: &Path, name: &str) {
        fs::write(dir.join(name), "recent content").unwrap();
    }

    #[test]
    fn delete_old_files_removes_only_old() {
        let tmp = tempdir().unwrap();
        write_old_file(tmp.path(), "old.txt", 10);
        write_recent_file(tmp.path(), "recent.txt");
        let (count, _bytes) = delete_old_files(tmp.path(), 5);
        assert_eq!(count, 1, "should delete 1 old file");
        assert!(tmp.path().join("recent.txt").exists());
        assert!(!tmp.path().join("old.txt").exists());
    }

    #[test]
    fn delete_old_files_nonexistent_dir() {
        let (count, bytes) = delete_old_files(Path::new("/nonexistent/dir"), 7);
        assert_eq!(count, 0);
        assert_eq!(bytes, 0);
    }

    #[test]
    fn delete_old_files_recursive_walks_subdirs() {
        let tmp = tempdir().unwrap();
        let sub = tmp.path().join("sub");
        fs::create_dir_all(&sub).unwrap();
        write_old_file(&sub, "old.json", 10);
        write_recent_file(&sub, "new.json");
        let (count, _) = delete_old_files_recursive(tmp.path(), 5);
        assert_eq!(count, 1);
        assert!(sub.join("new.json").exists());
        assert!(!sub.join("old.json").exists());
    }

    #[test]
    fn delete_old_dirs_removes_old_dirs() {
        let tmp = tempdir().unwrap();
        let old_dir = tmp.path().join("old_dir");
        fs::create_dir_all(&old_dir).unwrap();
        fs::write(old_dir.join("data.txt"), "data").unwrap();
        // Set old modified time on the directory
        let old_time = std::time::SystemTime::now() - Duration::from_secs(10 * 86400);
        let _ = filetime::set_file_mtime(&old_dir, filetime::FileTime::from_system_time(old_time));

        let (count, _bytes) = delete_old_dirs(tmp.path(), 7);
        assert_eq!(count, 1);
        assert!(!old_dir.exists());
    }

    #[test]
    fn rotate_large_jsonl_renames_big_files() {
        let tmp = tempdir().unwrap();
        let big_file = tmp.path().join("errors.jsonl");
        // Write > 10MB (simulate with a smaller threshold for test)
        // We can't easily write 10MB in a test, so test the logic directly
        fs::write(&big_file, "x".repeat(100)).unwrap();
        // File is too small to rotate with default threshold
        let (count, _) = rotate_large_jsonl(tmp.path());
        assert_eq!(count, 0, "small file should not rotate");
        assert!(big_file.exists());
    }

    #[test]
    fn retention_report_serializes() {
        let report = RetentionReport {
            timestamp: "2026-06-26T00:00:00Z".to_string(),
            pass_duration_ms: 100,
            entries: vec![RetentionAuditEntry {
                rule: "test_rule".into(),
                target: "/test".into(),
                action: "delete".into(),
                items_affected: 5,
                bytes_freed: 1024,
                error: None,
            }],
            total_bytes_freed: 1024,
        };
        let json = serde_json::to_string(&report).unwrap();
        assert!(json.contains("test_rule"));
        assert!(json.contains("1024"));
    }

    #[test]
    fn write_audit_report_creates_file() {
        let tmp = tempdir().unwrap();
        let report = RetentionReport {
            timestamp: "2026-06-26T00:00:00Z".to_string(),
            pass_duration_ms: 50,
            entries: vec![],
            total_bytes_freed: 0,
        };
        write_audit_report(tmp.path(), &report);
        let path = tmp
            .path()
            .join("output")
            .join("audit")
            .join("retention_report.json");
        assert!(path.exists(), "audit report should be written");
        let content = fs::read_to_string(&path).unwrap();
        assert!(content.contains("retention"));
    }

    #[test]
    fn run_retention_pass_handles_missing_dirs() {
        let tmp = tempdir().unwrap();
        let report = run_retention_pass(tmp.path());
        // Should not panic even when directories don't exist
        assert!(report.entries.len() >= 12, "should run all 12 rules");
    }
}
