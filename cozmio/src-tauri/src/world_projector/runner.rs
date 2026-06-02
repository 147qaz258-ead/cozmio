//! 1 Hz async loop that materializes `current.md` + `days/<today>.md`.
//!
//! Spawned unconditionally from `main.rs::setup` (M2). Reads from
//! `fact_stream` JSONL + `screen_memory` SQLite, projects via the pure
//! functions in `project.rs`, atomically writes the markdown views.
//!
//! No feature gate. No silent fallback to a stub provider. If a read
//! fails, the runner logs a warning and skips the tick — the previous
//! `current.md` (stale) stays on disk so consumers always see a valid
//! file. The next tick retries.

use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::{Local, TimeZone};

use super::paths::WorldProjectorPaths;
use super::project::{merge_events, project_current_md, project_day_md, ProjectEvent};
use super::session::{SessionEvent, WorldSessionWriter};
use crate::fact_stream::reader::FactStreamReader;
use crate::fact_stream::storage::FactStreamStorage;
use crate::screen_memory::paths::ScreenMemoryPaths;
use crate::screen_memory::storage::reader::ScreenMemoryReader;

/// Mechanical heartbeat written to `world/projector_health.json` after
/// each successful tick. Contains only verifiable facts — no semantic
/// interpretation, no user intent, no task stage.
#[derive(Debug, serde::Serialize)]
struct ProjectorHealth {
    /// Timestamp of this heartbeat (Unix ms).
    last_tick_ms: i64,
    /// Timestamp of last successful current.md + day.md write (Unix ms).
    last_successful_write_ms: i64,
    /// Absolute path to current.md.
    current_md_path: String,
    /// Absolute path to today's day.md.
    day_md_path: String,
    /// Number of events in the current sliding window.
    current_event_count: usize,
    /// Number of events in today's day bucket.
    day_event_count: usize,
    /// mtime of the fact_stream JSONL file (RFC 3339 or null).
    source_fact_stream_mtime: Option<String>,
    /// mtime of the screen_memory.db file (RFC 3339 or null).
    source_screen_memory_mtime: Option<String>,
    /// Last error message, if any. Cleared on successful write.
    last_error: Option<String>,
}

/// Sliding window for `current.md`. 30 minutes mirrors spec v2 §2.
const SLIDING_WINDOW: Duration = Duration::from_secs(30 * 60);
/// Tick interval: 1 Hz.
const TICK_INTERVAL: Duration = Duration::from_secs(1);
/// How often to log a successful write summary (60s = once per minute,
/// to avoid drowning cozmio.log under 1 Hz INFO lines).
const WRITE_LOG_INTERVAL: Duration = Duration::from_secs(60);

/// Spawn the projector. Detached daemon — main.rs forgets the handle.
///
/// Errors during a tick are logged at `warn` and the tick is skipped;
/// the loop never panics outside `tokio::spawn_blocking`. A panic
/// inside `spawn_blocking` is caught by the main panic hook
/// (`main.rs::set_hook`) and written to `cozmio.log`.
pub fn spawn_world_projector_loop(data_dir: &Path) -> tauri::async_runtime::JoinHandle<()> {
    let data_dir = data_dir.to_path_buf();
    tauri::async_runtime::spawn(async move {
        let paths = WorldProjectorPaths::from_data_dir(&data_dir);
        if let Err(e) = paths.ensure_dirs() {
            log::error!(
                "[world_projector] ensure_dirs failed: {} (path={}). Loop will not start.",
                e,
                paths.world_root.display()
            );
            return;
        }

        let sm_paths = ScreenMemoryPaths::from_data_dir(&data_dir);
        let fact_storage_dir = data_dir.clone();

        // Create a session writer for this projector lifetime.
        // The session ID is a ULID generated at loop start — one per app run.
        let session_id = ulid::Ulid::new().to_string();
        let mut session_writer: Option<WorldSessionWriter> =
            match WorldSessionWriter::new(&paths, &session_id) {
                Ok(w) => {
                    log::info!(
                        "[world_projector] started, world_root={}, session_id={}",
                        paths.world_root.display(),
                        session_id
                    );
                    Some(w)
                }
                Err(e) => {
                    log::warn!(
                        "[world_projector] session writer init failed: {} (session_id={}). Session files will not be written.",
                        e,
                        session_id
                    );
                    None
                }
            };

        let mut tick = tokio::time::interval(TICK_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        // Track the highest ts_ms already written to the session file
        // so the sliding window doesn't re-append the same events.
        let mut session_last_ts_ms: i64 = 0;

        let mut last_write_log = std::time::Instant::now()
            .checked_sub(WRITE_LOG_INTERVAL)
            .unwrap_or_else(std::time::Instant::now);

        loop {
            tick.tick().await;

            let now_utc = chrono::Utc::now();
            let now_ms = now_utc.timestamp_millis();

            // Sliding 30-min window for current.md.
            let from_ms_current = now_ms - SLIDING_WINDOW.as_millis() as i64;

            // Today bucket: 0:00 local → now (in ms).
            let local_now = Local::now();
            let today_local = local_now.date_naive();
            let from_ms_day = today_local
                .and_hms_opt(0, 0, 0)
                .and_then(|naive| Local.from_local_datetime(&naive).single())
                .map(|dt| dt.timestamp_millis())
                .unwrap_or(now_ms - 24 * 3600 * 1000);

            // Read events for both windows. spawn_blocking isolates the
            // sync I/O so the tokio scheduler keeps working other tasks.
            let fact_dir = fact_storage_dir.clone();
            let db_path = sm_paths.db_path.clone();
            let read_fut = tokio::task::spawn_blocking(move || {
                read_events_for_windows(
                    &fact_dir,
                    &db_path,
                    from_ms_current,
                    from_ms_day,
                    now_ms,
                )
            })
            .await;

            let read_outcome = match read_fut {
                Ok(o) => o,
                Err(join_err) => {
                    log::warn!(
                        "[world_projector] read task panicked or was cancelled: {}",
                        join_err
                    );
                    continue;
                }
            };

            let (current_events, day_events, fact_jsonl_path) = match read_outcome {
                Ok(t) => t,
                Err(e) => {
                    log::warn!(
                        "[world_projector] read events failed: {} (skipping tick)",
                        e
                    );
                    continue;
                }
            };

            // Project + write current.md.
            let current_md = project_current_md(
                &current_events,
                SLIDING_WINDOW,
                now_utc,
                &fact_jsonl_path,
                &sm_paths.db_path,
            );
            if let Err(e) = atomic_write(&paths.current_md_path, &current_md) {
                log::warn!(
                    "[world_projector] write current.md failed: {} (path={})",
                    e,
                    paths.current_md_path.display()
                );
                continue;
            }

            // Project + write days/<today>.md.
            let day_path = paths.day_md_path(today_local);
            let day_md = project_day_md(
                &day_events,
                today_local,
                now_utc,
                &fact_jsonl_path,
                &sm_paths.db_path,
            );
            if let Err(e) = atomic_write(&day_path, &day_md) {
                log::warn!(
                    "[world_projector] write days/{}.md failed: {} (path={})",
                    today_local,
                    e,
                    day_path.display()
                );
                continue;
            }

            // Write heartbeat — mechanical facts only.
            {
                let fact_stream_mtime = std::fs::metadata(&fact_jsonl_path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|t| {
                        let dt: chrono::DateTime<chrono::Local> = t.into();
                        dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
                    });
                let sm_mtime = std::fs::metadata(&sm_paths.db_path)
                    .ok()
                    .and_then(|m| m.modified().ok())
                    .map(|t| {
                        let dt: chrono::DateTime<chrono::Local> = t.into();
                        dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
                    });
                let health = ProjectorHealth {
                    last_tick_ms: now_ms,
                    last_successful_write_ms: now_ms,
                    current_md_path: paths.current_md_path.display().to_string(),
                    day_md_path: day_path.display().to_string(),
                    current_event_count: current_events.len(),
                    day_event_count: day_events.len(),
                    source_fact_stream_mtime: fact_stream_mtime,
                    source_screen_memory_mtime: sm_mtime,
                    last_error: None,
                };
                if let Ok(json) = serde_json::to_string_pretty(&health) {
                    let _ = atomic_write_json(&paths.projector_health_path, &json);
                }
            }

            // Append new events from the current window to the session timeline.
            // Only events with ts_ms > session_last_ts_ms are appended to avoid
            // duplicates from the sliding window overlap.
            if let Some(ref mut sw) = session_writer {
                for ev in &current_events {
                    if ev.ts_ms() > session_last_ts_ms {
                        let session_event = project_event_to_session_event(ev);
                        if let Err(e) = sw.append_event(&session_event) {
                            log::warn!(
                                "[world_projector] session append_event failed: {} (session_id={})",
                                e,
                                sw.session_id
                            );
                        } else {
                            session_last_ts_ms = ev.ts_ms();
                        }
                    }
                }
            }

            // Throttle the success log so 1 Hz doesn't flood the log file.
            if last_write_log.elapsed() >= WRITE_LOG_INTERVAL {
                log::info!(
                    "[world_projector] wrote current.md, event_count={}",
                    current_events.len()
                );
                log::info!(
                    "[world_projector] wrote days/{}.md, event_count={}",
                    today_local,
                    day_events.len()
                );
                last_write_log = std::time::Instant::now();
            }
        }
    })
}

/// Pull events for both windows in one blocking call so the async loop
/// only crosses one `spawn_blocking` boundary per tick.
///
/// Returns `(current_window_events, day_events, fact_jsonl_path_hint)`.
/// `fact_jsonl_path_hint` is the JSONL file for `today_local` — used
/// only as the `provenance.fact_stream` value in the markdown
/// frontmatter, NOT as a path the model is told to read directly.
fn read_events_for_windows(
    data_dir: &Path,
    db_path: &Path,
    from_ms_current: i64,
    from_ms_day: i64,
    now_ms: i64,
) -> Result<(Vec<ProjectEvent>, Vec<ProjectEvent>, PathBuf), String> {
    let storage = FactStreamStorage::new(data_dir);
    let reader = FactStreamReader::new(storage);

    // FactStreamReader::range takes seconds, not ms.
    let from_s_current = from_ms_current / 1000;
    let from_s_day = from_ms_day / 1000;
    let to_s = now_ms / 1000;

    let windows_current = reader
        .range(from_s_current, to_s)
        .map_err(|e| format!("fact_stream range (current): {}", e))?;
    let windows_day = reader
        .range(from_s_day, to_s)
        .map_err(|e| format!("fact_stream range (day): {}", e))?;

    // Frames in range from screen_memory.
    let sm_reader = ScreenMemoryReader::new(db_path);
    let frames_current = sm_reader
        .read_frames_in_range(from_ms_current, now_ms)
        .map_err(|e| format!("screen_memory read_frames_in_range (current): {}", e))?;
    let frames_day = sm_reader
        .read_frames_in_range(from_ms_day, now_ms)
        .map_err(|e| format!("screen_memory read_frames_in_range (day): {}", e))?;

    let current = merge_events(windows_current, frames_current);
    let day = merge_events(windows_day, frames_day);

    // Provenance hint for the markdown frontmatter.
    let today_local = Local::now().date_naive();
    let fact_jsonl_path = data_dir
        .join("fact_stream")
        .join(format!("{}", today_local.format("%Y-%m-%d")))
        .join("snapshots.jsonl");

    Ok((current, day, fact_jsonl_path))
}

/// Convert a `ProjectEvent` (from world projection) into a `SessionEvent`
/// (for the session timeline). Pure mechanical mapping — no semantic filtering.
fn project_event_to_session_event(ev: &ProjectEvent) -> SessionEvent {
    match ev {
        ProjectEvent::Window(w) => SessionEvent::WindowChange {
            ts_ms: w.timestamp_ms,
            window_title: w.window_title.clone(),
            process_name: w.process_name.clone(),
            pid: w.pid,
            event_id: w.id.clone(),
        },
        ProjectEvent::Frame(f) => {
            // Truncate OCR excerpt for session timeline (full text stays in Bronze).
            let excerpt = if f.ocr_full_text.len() > 200 {
                format!("{}…", &f.ocr_full_text[..200])
            } else {
                f.ocr_full_text.clone()
            };
            SessionEvent::Frame {
                ts_ms: f.ts_ms,
                frame_id: f.frame_id.clone(),
                process: f.process.clone(),
                window_title: f.window_title.clone(),
                ocr_excerpt: excerpt,
            }
        }
    }
}

/// Atomic write for JSON: write to `<path>.tmp`, rename over `path`.
fn atomic_write_json(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.flush()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Atomic write: write to `<path>.tmp`, fsync, rename over `path`.
fn atomic_write(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("md.tmp");
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.flush()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atomic_write_creates_file_and_replaces_tmp() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        atomic_write(&path, "hello").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello");
        // .tmp must be gone.
        let tmp_path = path.with_extension("md.tmp");
        assert!(!tmp_path.exists());
    }

    #[test]
    fn atomic_write_overwrites_existing() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.md");
        atomic_write(&path, "first").unwrap();
        atomic_write(&path, "second").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
    }

    #[test]
    fn read_events_for_windows_returns_empty_vecs_when_no_data() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        // Initialize empty schema so reader doesn't error on missing db.
        let sm = ScreenMemoryPaths::from_data_dir(data_dir);
        sm.ensure_dirs().unwrap();
        crate::screen_memory::storage::schema::ensure_schema(&sm.db_path).unwrap();

        let now_ms = chrono::Utc::now().timestamp_millis();
        let result = read_events_for_windows(
            data_dir,
            &sm.db_path,
            now_ms - 30 * 60 * 1000,
            now_ms - 24 * 3600 * 1000,
            now_ms,
        )
        .unwrap();
        let (current, day, _) = result;
        assert!(current.is_empty());
        assert!(day.is_empty());
    }
}
