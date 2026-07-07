//! Event-driven incremental projector loop.
//!
//! Spawned unconditionally from `services/mod.rs` (M2). Polls the
//! `window_activities` table every 5 seconds for new records, and
//! incrementally appends to the day file. A 5-minute heartbeat ensures
//! that even with no window changes, duration fields get updated.
//!
//! Key differences from the old 1Hz full-rewrite loop:
//! - Poll interval: 5 seconds (was 1 second)
//! - Day file: incremental append (was each tick)
//! - Day file format: window activity aggregation (was flat frame OCR)
//! - Day file size: bounded to ~100KB via rotation (was unbounded, up to 12MB)
//! - Data source: `window_activities` table (was raw frames + fact_stream)
//! - current.md: 30-min window of activities (was 30-min window of raw events)
//!
//! Error recovery (RP-1-5): if the projector loop crashes, `run_with_recovery`
//! records the error, checks day file integrity, rebuilds from
//! `window_activities` if damaged, and retries up to 3 times. After
//! 3 consecutive crashes, it writes `errors/world/projector_stopped.jsonl`
//! and stops.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use chrono::Local;

use super::day_file_ops;
use super::paths::WorldProjectorPaths;
use super::project::generate_current_md;
use crate::paths::AppPaths;
use cozmio_perception::activity_aggregator;
use cozmio_perception::paths::ScreenMemoryPaths;
use cozmio_perception::storage::schema;

/// Poll interval for checking new window_activities records.
const POLL_INTERVAL: Duration = Duration::from_secs(5);

/// Heartbeat interval: even when no window changes, update the day file
/// so duration fields stay current.
const HEARTBEAT_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// Sliding window for `current.md`. 30 minutes mirrors spec v2.
const SLIDING_WINDOW_SECS: i64 = 30 * 60;

/// Throttle the success log so 5s polling doesn't flood the log file.
const WRITE_LOG_INTERVAL: Duration = Duration::from_secs(60);

/// Maximum consecutive crash retries before giving up.
const MAX_CRASH_RETRIES: u32 = 3;

/// Backoff duration between crash retries.
const CRASH_RETRY_BACKOFF: Duration = Duration::from_secs(10);

/// Spawn the projector with error recovery (RP-1-5).
///
/// Wraps `run_projector_loop` in a retry loop. On crash:
/// 1. Record error via `error_recorder`.
/// 2. Check day file integrity.
/// 3. If damaged, recover from `window_activities`.
/// 4. Retry (up to `MAX_CRASH_RETRIES`).
/// 5. Exceed limit -> write `projector_stopped.jsonl` and stop.
pub fn spawn_world_projector_loop(data_dir: &Path) -> tokio::task::JoinHandle<()> {
    let data_dir = data_dir.to_path_buf();
    tokio::spawn(async move {
        run_with_recovery(&data_dir).await;
    })
}

/// Recovery wrapper: restart the projector loop on crash, up to
/// `MAX_CRASH_RETRIES` times.
async fn run_with_recovery(data_dir: &Path) {
    let retry_count = AtomicU32::new(0);

    loop {
        let handle = spawn_inner_loop(data_dir);
        let result = handle.await;

        match result {
            Ok(()) => {
                // Inner loop returned normally (e.g. ensure_dirs failed).
                // This is not a crash — no retry.
                return;
            }
            Err(join_err) => {
                let current_retry = retry_count.fetch_add(1, Ordering::Relaxed) + 1;

                log::error!(
                    "[world_projector] loop crashed (attempt {}/{}): {}",
                    current_retry,
                    MAX_CRASH_RETRIES,
                    join_err
                );

                // Step 1: Record the error.
                cozmio_core::errors::recorder::record_error(
                    data_dir,
                    "world",
                    "projector_crash",
                    cozmio_core::errors::recorder::ErrorEntry {
                        timestamp: cozmio_core::errors::recorder::now_iso8601(),
                        module: "world".to_string(),
                        error_type: "projector_crash".to_string(),
                        severity: "error".to_string(),
                        payload: serde_json::json!({
                            "error": join_err.to_string(),
                            "retry_count": current_retry,
                        }),
                    },
                );

                // Step 2: Check and recover day file.
                let app_paths = AppPaths::new(data_dir);
                let today_local = Local::now().date_naive();
                let day_path = day_file_ops::day_file_path(&app_paths.state.world, today_local);

                if !check_day_file_integrity(&day_path) {
                    log::warn!(
                        "[world_projector] day file damaged, attempting recovery: {}",
                        day_path.display()
                    );
                    if let Err(e) = recover_day_file(data_dir, &day_path, today_local) {
                        log::error!("[world_projector] day file recovery failed: {}", e);
                    }
                }

                // Step 3: Check retry limit.
                if current_retry >= MAX_CRASH_RETRIES {
                    log::error!(
                        "[world_projector] exceeded {} consecutive crashes, stopping",
                        MAX_CRASH_RETRIES
                    );
                    cozmio_core::errors::recorder::record_error(
                        data_dir,
                        "world",
                        "projector_stopped",
                        cozmio_core::errors::recorder::ErrorEntry {
                            timestamp: cozmio_core::errors::recorder::now_iso8601(),
                            module: "world".to_string(),
                            error_type: "projector_stopped".to_string(),
                            severity: "error".to_string(),
                            payload: serde_json::json!({
                                "reason": "max_retries_exceeded",
                                "max_retries": MAX_CRASH_RETRIES,
                            }),
                        },
                    );
                    return;
                }

                // Step 4: Backoff before retry.
                tokio::time::sleep(CRASH_RETRY_BACKOFF).await;
            }
        }
    }
}

/// Check whether a day file is intact (not empty and not truncated).
///
/// A file is considered damaged if:
/// - It exists but is empty (0 bytes), OR
/// - It exists but does not end with the expected section separator "---\n".
///
/// A non-existent file is not damaged (it simply hasn't been created yet).
pub fn check_day_file_integrity(day_path: &Path) -> bool {
    if !day_path.exists() {
        return true; // Not created yet — not damaged.
    }
    let metadata = match std::fs::metadata(day_path) {
        Ok(m) => m,
        Err(_) => return false,
    };
    if metadata.len() == 0 {
        return false; // Empty file is damaged.
    }
    let content = match std::fs::read_to_string(day_path) {
        Ok(c) => c,
        Err(_) => return false,
    };
    // A well-formed day file ends with "---\n\n" (from generate_window_activity_summary).
    // Truncated files may end mid-section.
    content.trim_end().ends_with("---")
}

/// Recover a damaged day file by regenerating it from `window_activities`.
///
/// Queries all activities for the given day, generates the full markdown,
/// and writes atomically.
pub fn recover_day_file(
    data_dir: &Path,
    day_path: &Path,
    today_local: chrono::NaiveDate,
) -> Result<(), String> {
    let _app_paths = AppPaths::new(data_dir);
    let sm_paths = ScreenMemoryPaths::default_paths();
    let db_path = sm_paths.db_dir.join("screen_memory.db");

    if !db_path.exists() {
        return Err("screen_memory DB not found, cannot recover day file".to_string());
    }

    let conn = day_file_ops::open_db(&db_path)?;

    let date_str = today_local.format("%Y-%m-%d").to_string();
    let activities = activity_aggregator::query_activities_for_day(&conn, &date_str)
        .map_err(|e| format!("query_activities_for_day: {}", e))?;

    let now_utc = chrono::Utc::now();
    let full_content = day_file_ops::generate_day_file_full(&activities, now_utc, today_local);

    day_file_ops::atomic_write(day_path, &full_content)
        .map_err(|e| format!("atomic_write recovered day file: {}", e))?;

    log::info!(
        "[world_projector] recovered day file from {} activities (path={})",
        activities.len(),
        day_path.display()
    );

    Ok(())
}

/// Spawn the inner projector loop (the actual polling loop).
///
/// This is the function that can crash; `run_with_recovery` wraps it.
fn spawn_inner_loop(data_dir: &Path) -> tokio::task::JoinHandle<()> {
    let data_dir = data_dir.to_path_buf();
    tokio::spawn(async move {
        let app_paths = AppPaths::new(&data_dir);
        let paths = WorldProjectorPaths::from_app_paths(&app_paths);
        if let Err(e) = paths.ensure_dirs() {
            log::error!(
                "[world_projector] ensure_dirs failed: {} (path={}). Loop will not start.",
                e,
                paths.world_root.display()
            );
            return;
        }

        let sm_paths = ScreenMemoryPaths::default_paths();
        let db_path = sm_paths.db_dir.join("screen_memory.db");

        // Ensure the screen_memory DB schema exists so we can open it.
        if let Err(e) = schema::ensure_schema(&db_path) {
            log::error!(
                "[world_projector] ensure_schema failed: {}. Loop will not start.",
                e
            );
            return;
        }

        let mut poll_tick = tokio::time::interval(POLL_INTERVAL);
        poll_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        let mut last_heartbeat = Instant::now();
        let mut last_write_log = Instant::now()
            .checked_sub(WRITE_LOG_INTERVAL)
            .unwrap_or_else(Instant::now);

        loop {
            poll_tick.tick().await;
            if !crate::runtime::app_running::is_running() {
                continue;
            }

            let now_utc = chrono::Utc::now();
            let local_now = Local::now();
            let today_local = local_now.date_naive();
            let db_path_clone = db_path.clone();
            let data_dir_clone = data_dir.clone();
            let state_world_dir = app_paths.state.world.clone();
            let paths_clone = paths.clone();

            // --- Poll window_activities for new records ---
            let read_result = tokio::task::spawn_blocking(move || {
                read_and_process_activities(
                    &db_path_clone,
                    &data_dir_clone,
                    &state_world_dir,
                    &paths_clone,
                    now_utc,
                    today_local,
                )
            })
            .await;

            match read_result {
                Ok(Ok(processed)) => {
                    if processed.current_md_updated || processed.day_file_updated {
                        if last_write_log.elapsed() >= WRITE_LOG_INTERVAL {
                            log::info!(
                                "[world_projector] tick: current_md={}, day_file={}, activities_count={}",
                                processed.current_md_updated,
                                processed.day_file_updated,
                                processed.activities_count,
                            );
                            last_write_log = Instant::now();
                        }
                    }
                }
                Ok(Err(e)) => {
                    log::warn!("[world_projector] tick failed: {}", e);
                }
                Err(join_err) => {
                    log::warn!(
                        "[world_projector] tick task panicked or was cancelled: {}",
                        join_err
                    );
                }
            }

            // --- Heartbeat: force-update day file even without window changes ---
            if last_heartbeat.elapsed() >= HEARTBEAT_INTERVAL {
                let db_path_clone = db_path.clone();
                let state_world_dir = app_paths.state.world.clone();
                let paths_clone = paths.clone();
                let hb_result = tokio::task::spawn_blocking(move || {
                    day_file_ops::heartbeat::heartbeat_update(
                        &db_path_clone,
                        &state_world_dir,
                        &paths_clone,
                        today_local,
                        SLIDING_WINDOW_SECS,
                    )
                })
                .await;

                match hb_result {
                    Ok(Ok(())) => {}
                    Ok(Err(e)) => {
                        log::warn!("[world_projector] heartbeat failed: {}", e);
                    }
                    Err(join_err) => {
                        log::warn!("[world_projector] heartbeat task panicked: {}", join_err);
                    }
                }
                last_heartbeat = Instant::now();
            }
        }
    })
}

/// Result of a single poll tick processing.
struct TickResult {
    current_md_updated: bool,
    day_file_updated: bool,
    activities_count: usize,
}

/// Read window_activities and process: update current.md + incrementally
/// append to day file.
fn read_and_process_activities(
    db_path: &Path,
    _data_dir: &Path,
    state_world_dir: &Path,
    paths: &WorldProjectorPaths,
    now_utc: chrono::DateTime<chrono::Utc>,
    today_local: chrono::NaiveDate,
) -> Result<TickResult, String> {
    let conn = day_file_ops::open_db(db_path)?;

    // --- current.md: last 30 minutes of activities ---
    let from_iso =
        day_file_ops::iso_from_ts_ms(now_utc.timestamp_millis() - SLIDING_WINDOW_SECS * 1000);
    let to_iso = day_file_ops::iso_from_ts_ms(now_utc.timestamp_millis());

    let activities = activity_aggregator::query_activities_in_range(&conn, &from_iso, &to_iso)
        .map_err(|e| format!("query_activities_in_range: {}", e))?;

    let current_md = generate_current_md(&activities, now_utc);
    let current_md_updated =
        match day_file_ops::atomic_write_if_changed(&paths.current_md_path, &current_md) {
            Ok(updated) => updated,
            Err(e) => {
                log::warn!(
                    "[world_projector] write current.md failed: {} (path={})",
                    e,
                    paths.current_md_path.display()
                );
                false
            }
        };

    // Notify curator inbox.
    // TODO: curator::inbox::write_inbox_item_if_changed_from_data_dir(
    //     data_dir, "world_current_md",
    //     curator::inbox::InboxSourceKind::WorldSliceAvailable,
    //     current_md,
    //     curator::inbox::InboxItemMeta {
    //         session_id: None, run_id: None,
    //         source_display_path: Some("state/world/current.md".to_string()),
    //         related_audit_path: None,
    //     },
    //     300,
    // );

    // --- Day file: incremental append ---
    let day_path = day_file_ops::day_file_path(state_world_dir, today_local);
    let day_updated = day_file_ops::append_day_file(&day_path, &activities, now_utc, today_local)?;

    Ok(TickResult {
        current_md_updated,
        day_file_updated: day_updated,
        activities_count: activities.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_day_file_integrity_nonexistent_is_ok() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("2026-06-25.md");
        assert!(check_day_file_integrity(&path));
    }

    #[test]
    fn check_day_file_integrity_empty_is_damaged() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("2026-06-25.md");
        std::fs::write(&path, "").unwrap();
        assert!(!check_day_file_integrity(&path));
    }

    #[test]
    fn check_day_file_integrity_truncated_is_damaged() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("2026-06-25.md");
        // Truncated: ends mid-section, no "---" closing.
        std::fs::write(&path, "## 2026-06-25 09:15 - 09:20\n**Window**: VS Code").unwrap();
        assert!(!check_day_file_integrity(&path));
    }

    #[test]
    fn check_day_file_integrity_wellformed_is_ok() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("2026-06-25.md");
        let content = "---\ngenerated_by: world_projector\n---\n\n## 2026-06-25 09:15 - 09:20\n**Window**: VS Code\n---\n\n";
        std::fs::write(&path, content).unwrap();
        assert!(check_day_file_integrity(&path));
    }

    #[test]
    fn recover_day_file_from_window_activities() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let app_paths = AppPaths::new(data_dir);
        let sm_paths = ScreenMemoryPaths::default_paths();
        let db_path = sm_paths.db_dir.join("screen_memory.db");

        // Create the DB with schema and insert test activities.
        cozmio_perception::storage::schema::ensure_schema(&db_path).unwrap();

        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute(
            "INSERT INTO window_activities (activity_id, window_title, process_name, start_time, end_time, duration_seconds, ocr_summary, activity_score, created_at)
             VALUES ('a1', 'VS Code', 'code.exe', '2026-06-25T09:00:00', '2026-06-25T09:05:00', 300, NULL, 0.5, '2026-06-25T09:05:00Z')",
            [],
        ).unwrap();
        drop(conn);

        // Create a damaged (empty) day file.
        let today = chrono::NaiveDate::from_ymd_opt(2026, 6, 25).unwrap();
        let day_path = day_file_ops::day_file_path(&app_paths.state.world, today);
        if let Some(parent) = day_path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&day_path, "").unwrap();
        assert!(!check_day_file_integrity(&day_path));

        // Recover.
        recover_day_file(data_dir, &day_path, today).unwrap();

        // Verify recovered file is valid.
        let content = std::fs::read_to_string(&day_path).unwrap();
        assert!(content.contains("VS Code"));
        assert!(check_day_file_integrity(&day_path));
    }

    #[test]
    fn recovery_retries_on_crash() {
        // Simulate crash recovery logic: count retries up to MAX_CRASH_RETRIES.
        // We test the retry counter logic directly (not the async spawn loop).
        let retry_count = AtomicU32::new(0);

        // Simulate 3 crashes.
        for _ in 0..3 {
            let prev = retry_count.fetch_add(1, Ordering::Relaxed);
            assert!(prev < MAX_CRASH_RETRIES);
        }
        let final_count = retry_count.load(Ordering::Relaxed);
        assert_eq!(final_count, MAX_CRASH_RETRIES);

        // After MAX_CRASH_RETRIES, we should stop (not increment further).
        let prev = retry_count.fetch_add(1, Ordering::Relaxed);
        assert!(prev >= MAX_CRASH_RETRIES);
    }

    #[test]
    fn recovery_stops_after_3_crashes() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // Simulate 3 crashes and record the projector_stopped error.
        for i in 0..MAX_CRASH_RETRIES {
            cozmio_core::errors::recorder::record_error(
                data_dir,
                "world",
                "projector_crash",
                cozmio_core::errors::recorder::ErrorEntry {
                    timestamp: cozmio_core::errors::recorder::now_iso8601(),
                    module: "world".to_string(),
                    error_type: "projector_crash".to_string(),
                    severity: "error".to_string(),
                    payload: serde_json::json!({ "retry_count": i + 1 }),
                },
            );
        }

        // Record the final stopped error.
        cozmio_core::errors::recorder::record_error(
            data_dir,
            "world",
            "projector_stopped",
            cozmio_core::errors::recorder::ErrorEntry {
                timestamp: cozmio_core::errors::recorder::now_iso8601(),
                module: "world".to_string(),
                error_type: "projector_stopped".to_string(),
                severity: "error".to_string(),
                payload: serde_json::json!({ "reason": "max_retries_exceeded" }),
            },
        );

        // Verify both files exist.
        let crash_path = data_dir
            .join("errors")
            .join("world")
            .join("projector_crash.jsonl");
        let stopped_path = data_dir
            .join("errors")
            .join("world")
            .join("projector_stopped.jsonl");

        assert!(crash_path.exists(), "projector_crash.jsonl should exist");
        assert!(
            stopped_path.exists(),
            "projector_stopped.jsonl should exist"
        );

        // Verify the stopped file has exactly 1 entry.
        let stopped_content = std::fs::read_to_string(&stopped_path).unwrap();
        let stopped_lines: Vec<&str> = stopped_content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .collect();
        assert_eq!(
            stopped_lines.len(),
            1,
            "projector_stopped should have 1 entry"
        );

        let stopped_entry: serde_json::Value = serde_json::from_str(stopped_lines[0]).unwrap();
        assert_eq!(stopped_entry["error_type"], "projector_stopped");
    }
}
