//! RP-7-3: Performance budget monitoring.
//!
//! Checks performance-critical metrics and writes warnings to
//! `errors/system/perf_budget_exceeded.jsonl` when budgets are exceeded.
//!
//! Monitoring is "write + alert" mode: it records warnings but does NOT
//! interrupt normal functionality. No data is deleted, no processes are killed.
//!
//! Check points:
//! - world_projector day file size (target: < 100KB)
//! - output/logs/cozmio.jsonl size (target: < 100MB for 7-day rolling)
//! - screen_memory.db size (target: < 500MB for 30-day retention)
//! - memory/memory.db size (target: < 100MB)
//! - fact_stream directory size (target: < 500MB for 7-day retention)

use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::errors::recorder;

/// Interval between perf budget checks (1 hour).
const CHECK_INTERVAL: Duration = Duration::from_secs(3600);

/// Day file size budget: 100 KB.
const DAY_FILE_BUDGET_BYTES: u64 = 100 * 1024;
/// JSONL log file size budget: 100 MB.
const JSONL_LOG_BUDGET_BYTES: u64 = 100 * 1024 * 1024;
/// screen_memory.db size budget: 500 MB.
const SCREEN_DB_BUDGET_BYTES: u64 = 500 * 1024 * 1024;
/// memory.db size budget: 100 MB.
const MEMORY_DB_BUDGET_BYTES: u64 = 100 * 1024 * 1024;
/// fact_stream directory size budget: 500 MB.
const FACT_STREAM_BUDGET_BYTES: u64 = 500 * 1024 * 1024;

/// Spawn the periodic perf budget check loop.
pub fn spawn_perf_monitor_loop(data_dir: std::path::PathBuf) {
    tauri::async_runtime::spawn(async move {
        // Delay first check by 5 minutes to allow system to stabilize.
        tokio::time::sleep(Duration::from_secs(300)).await;
        loop {
            if crate::runtime::app_running::is_running() {
                check_perf_budget(&data_dir);
            }
            tokio::time::sleep(CHECK_INTERVAL).await;
        }
    });
}

/// Check all performance budgets. Writes warnings to
/// `errors/system/perf_budget_exceeded.jsonl` for any exceeded budget.
///
/// Pure mechanical: reads file sizes, compares to thresholds, writes JSONL.
/// Does NOT modify or delete any data. Does NOT interrupt services.
pub fn check_perf_budget(data_dir: &Path) {
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();

    // 1. World projector day file size
    let day_file = data_dir
        .join("state")
        .join("world")
        .join("days")
        .join(format!("{}.md", today));
    if day_file.exists() {
        if let Ok(meta) = fs::metadata(&day_file) {
            let size = meta.len();
            if size > DAY_FILE_BUDGET_BYTES {
                record_perf_exceeded(
                    data_dir,
                    "day_file_size",
                    size,
                    DAY_FILE_BUDGET_BYTES,
                    &day_file.display().to_string(),
                );
            }
        }
    }

    // 2. JSONL log file size
    let jsonl_log = data_dir.join("output").join("logs").join("cozmio.jsonl");
    if jsonl_log.exists() {
        if let Ok(meta) = fs::metadata(&jsonl_log) {
            let size = meta.len();
            if size > JSONL_LOG_BUDGET_BYTES {
                record_perf_exceeded(
                    data_dir,
                    "jsonl_log_size",
                    size,
                    JSONL_LOG_BUDGET_BYTES,
                    &jsonl_log.display().to_string(),
                );
            }
        }
    }

    // 3. screen_memory.db size
    let screen_db = data_dir
        .join("perception")
        .join("screen")
        .join("screen_memory.db");
    if screen_db.exists() {
        if let Ok(meta) = fs::metadata(&screen_db) {
            let size = meta.len();
            if size > SCREEN_DB_BUDGET_BYTES {
                record_perf_exceeded(
                    data_dir,
                    "screen_db_size",
                    size,
                    SCREEN_DB_BUDGET_BYTES,
                    &screen_db.display().to_string(),
                );
            }
        }
    }

    // 4. memory.db size
    let memory_db = data_dir.join("memory").join("memory.db");
    if memory_db.exists() {
        if let Ok(meta) = fs::metadata(&memory_db) {
            let size = meta.len();
            if size > MEMORY_DB_BUDGET_BYTES {
                record_perf_exceeded(
                    data_dir,
                    "memory_db_size",
                    size,
                    MEMORY_DB_BUDGET_BYTES,
                    &memory_db.display().to_string(),
                );
            }
        }
    }

    // 5. fact_stream directory size
    let fact_stream_dir = data_dir
        .join("perception")
        .join("events")
        .join("fact_stream");
    if fact_stream_dir.exists() {
        let size = dir_size(&fact_stream_dir);
        if size > FACT_STREAM_BUDGET_BYTES {
            record_perf_exceeded(
                data_dir,
                "fact_stream_dir_size",
                size,
                FACT_STREAM_BUDGET_BYTES,
                &fact_stream_dir.display().to_string(),
            );
        }
    }
}

/// Record a performance budget exceeded event to errors/system/perf_budget_exceeded.jsonl.
fn record_perf_exceeded(
    data_dir: &Path,
    metric: &str,
    actual_bytes: u64,
    budget_bytes: u64,
    target_path: &str,
) {
    log::warn!(
        "[perf_monitor] budget exceeded: metric={} actual={}bytes budget={}bytes path={}",
        metric,
        actual_bytes,
        budget_bytes,
        target_path
    );
    let _ = crate::errors::recorder::record_error(
        data_dir,
        "system",
        "perf_budget_exceeded",
        crate::errors::recorder::ErrorEntry {
            timestamp: crate::errors::recorder::now_iso8601(),
            module: "perf_monitor".to_string(),
            error_type: "perf_budget_exceeded".to_string(),
            severity: "warn".to_string(),
            payload: serde_json::json!({
                "metric": metric,
                "actual_bytes": actual_bytes,
                "budget_bytes": budget_bytes,
                "path": target_path,
            }),
        },
    );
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
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn check_perf_budget_no_panic_on_missing_dirs() {
        let tmp = tempdir().unwrap();
        // Should not panic when directories don't exist
        check_perf_budget(tmp.path());
    }

    #[test]
    fn check_perf_budget_detects_oversized_day_file() {
        let tmp = tempdir().unwrap();
        let days_dir = tmp.path().join("state").join("world").join("days");
        fs::create_dir_all(&days_dir).unwrap();
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let day_file = days_dir.join(format!("{}.md", today));
        // Write > 100KB
        fs::write(&day_file, "x".repeat(DAY_FILE_BUDGET_BYTES as usize + 1)).unwrap();

        check_perf_budget(tmp.path());

        // Verify warning was written to errors/system/perf_budget_exceeded.jsonl
        let error_file = tmp
            .path()
            .join("errors")
            .join("system")
            .join("perf_budget_exceeded.jsonl");
        assert!(
            error_file.exists(),
            "perf budget exceeded should be recorded"
        );
        let content = fs::read_to_string(&error_file).unwrap();
        assert!(content.contains("day_file_size"));
        assert!(content.contains("warn"));
    }

    #[test]
    fn check_perf_budget_no_warning_when_under_budget() {
        let tmp = tempdir().unwrap();
        let days_dir = tmp.path().join("state").join("world").join("days");
        fs::create_dir_all(&days_dir).unwrap();
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let day_file = days_dir.join(format!("{}.md", today));
        // Write small file (under budget)
        fs::write(&day_file, "small content").unwrap();

        check_perf_budget(tmp.path());

        let error_file = tmp
            .path()
            .join("errors")
            .join("system")
            .join("perf_budget_exceeded.jsonl");
        // File may not exist (no errors) or be empty
        if error_file.exists() {
            let content = fs::read_to_string(&error_file).unwrap();
            assert!(
                !content.contains("day_file_size"),
                "should not warn when under budget"
            );
        }
    }

    #[test]
    fn dir_size_calates_correctly() {
        let tmp = tempdir().unwrap();
        fs::write(tmp.path().join("a.txt"), "aaaa").unwrap(); // 4 bytes
        fs::write(tmp.path().join("b.txt"), "bb").unwrap(); // 2 bytes
        let sub = tmp.path().join("sub");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("c.txt"), "c").unwrap(); // 1 byte
        let size = dir_size(tmp.path());
        assert_eq!(size, 7, "total should be 4+2+1=7 bytes, got {}", size);
    }
}
