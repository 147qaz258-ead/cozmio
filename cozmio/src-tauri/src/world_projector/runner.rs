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
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
    /// Timestamp of last successful projection write on either lane
    /// (Unix ms). Kept as a broad compatibility heartbeat.
    last_successful_write_ms: Option<i64>,
    /// Timestamp of last successful current.md write (Unix ms).
    last_current_write_ms: Option<i64>,
    /// Timestamp of last day.md rebuild start (Unix ms).
    last_day_started_ms: Option<i64>,
    /// Timestamp of last successful day.md write (Unix ms).
    last_day_write_ms: Option<i64>,
    /// Absolute path to current.md.
    current_md_path: String,
    /// Absolute path to today's day.md.
    day_md_path: String,
    /// Number of events in the current sliding window.
    current_event_count: usize,
    /// Number of events in today's day bucket.
    day_event_count: usize,
    /// Whether a background day.md rebuild is still running.
    day_write_in_flight: bool,
    /// Last mechanical phase observed by the projector.
    last_phase: String,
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
/// Rebuild the full-day ledger less frequently than current.md.
///
/// This does not reduce information in day.md; it prevents a growing
/// all-day read/render from blocking the live current.md lane every
/// second.
const DAY_WRITE_INTERVAL: Duration = Duration::from_secs(60);
/// How often to log a successful write summary (60s = once per minute,
/// to avoid drowning cozmio.log under 1 Hz INFO lines).
const WRITE_LOG_INTERVAL: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Default)]
struct DayProjectionState {
    last_started_ms: Option<i64>,
    last_write_ms: Option<i64>,
    event_count: usize,
    in_flight: bool,
    last_error: Option<String>,
}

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

        let day_state = Arc::new(Mutex::new(DayProjectionState::default()));
        let mut tick = tokio::time::interval(TICK_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        // Track the highest ts_ms already written to the session file
        // so the sliding window doesn't re-append the same events.
        let mut session_last_ts_ms: i64 = 0;

        let mut last_current_write_ms: Option<i64> = None;
        let mut last_current_event_count: usize = 0;
        let mut last_successful_write_ms: Option<i64> = None;
        let mut last_error: Option<String> = None;

        let mut last_day_dispatch = Instant::now()
            .checked_sub(DAY_WRITE_INTERVAL)
            .unwrap_or_else(Instant::now);
        let mut last_write_log = Instant::now()
            .checked_sub(WRITE_LOG_INTERVAL)
            .unwrap_or_else(Instant::now);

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

            let day_path = paths.day_md_path(today_local);
            let fact_jsonl_path = fact_jsonl_path_for_today(&fact_storage_dir, today_local);

            let mut last_phase = "current_read_started".to_string();
            write_projector_health(
                &paths,
                &day_path,
                now_ms,
                last_successful_write_ms,
                last_current_write_ms,
                last_current_event_count,
                &day_state,
                &fact_jsonl_path,
                &sm_paths.db_path,
                &last_phase,
                last_error.clone(),
            );

            // Read only the live sliding window on the foreground lane.
            // The full-day ledger is rebuilt on a separate background lane
            // so a large day query cannot starve current.md.
            let fact_dir = fact_storage_dir.clone();
            let db_path = sm_paths.db_path.clone();
            let read_fut = tokio::task::spawn_blocking(move || {
                read_events_for_window(&fact_dir, &db_path, from_ms_current, now_ms)
            })
            .await;

            let read_outcome = match read_fut {
                Ok(o) => o,
                Err(join_err) => {
                    log::warn!(
                        "[world_projector] current read task panicked or was cancelled: {}",
                        join_err
                    );
                    last_error = Some(format!("current read task join error: {}", join_err));
                    continue;
                }
            };

            let (current_events, fact_jsonl_path) = match read_outcome {
                Ok(t) => t,
                Err(e) => {
                    log::warn!(
                        "[world_projector] current read events failed: {} (skipping tick)",
                        e
                    );
                    last_error = Some(e);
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
                last_error = Some(format!("write current.md failed: {}", e));
                continue;
            }
            last_phase = "current_written".to_string();
            last_current_write_ms = Some(now_ms);
            last_current_event_count = current_events.len();
            last_successful_write_ms = Some(now_ms);
            last_error = None;

            write_projector_health(
                &paths,
                &day_path,
                now_ms,
                last_successful_write_ms,
                last_current_write_ms,
                last_current_event_count,
                &day_state,
                &fact_jsonl_path,
                &sm_paths.db_path,
                &last_phase,
                last_error.clone(),
            );

            if last_day_dispatch.elapsed() >= DAY_WRITE_INTERVAL {
                let mut should_spawn_day = false;
                if let Ok(mut state) = day_state.lock() {
                    if !state.in_flight {
                        state.in_flight = true;
                        state.last_started_ms = Some(now_ms);
                        state.last_error = None;
                        should_spawn_day = true;
                    }
                }

                if should_spawn_day {
                    last_day_dispatch = Instant::now();
                    let day_state_task = Arc::clone(&day_state);
                    let data_dir_day = fact_storage_dir.clone();
                    let db_path_day = sm_paths.db_path.clone();
                    let db_path_day_for_read = db_path_day.clone();
                    let day_path_task = day_path.clone();
                    let fact_jsonl_path_task = fact_jsonl_path_for_today(&data_dir_day, today_local);
                    log::info!(
                        "[world_projector] day rebuild started, date={}, path={}",
                        today_local,
                        day_path_task.display()
                    );
                    tauri::async_runtime::spawn(async move {
                        let read_fut = tokio::task::spawn_blocking(move || {
                            read_events_for_window(
                                &data_dir_day,
                                &db_path_day_for_read,
                                from_ms_day,
                                now_ms,
                            )
                        })
                        .await;

                        let result: Result<usize, String> = match read_fut {
                            Ok(Ok((day_events, fact_jsonl_path))) => {
                                let day_md = project_day_md(
                                    &day_events,
                                    today_local,
                                    now_utc,
                                    &fact_jsonl_path,
                                    &db_path_day,
                                );
                                atomic_write(&day_path_task, &day_md)
                                    .map_err(|e| format!("write day.md failed: {}", e))
                                    .map(|_| day_events.len())
                            }
                            Ok(Err(e)) => Err(e),
                            Err(join_err) => {
                                Err(format!("day read task join error: {}", join_err))
                            }
                        };

                        if let Ok(mut state) = day_state_task.lock() {
                            state.in_flight = false;
                            match result {
                                Ok(count) => {
                                    state.last_write_ms =
                                        Some(chrono::Utc::now().timestamp_millis());
                                    state.event_count = count;
                                    state.last_error = None;
                                    log::info!(
                                        "[world_projector] wrote days/{}.md, event_count={}",
                                        today_local,
                                        count
                                    );
                                }
                                Err(e) => {
                                    state.last_error = Some(e.clone());
                                    log::warn!(
                                        "[world_projector] day rebuild failed: {} (date={}, path={}, fact_stream={})",
                                        e,
                                        today_local,
                                        day_path_task.display(),
                                        fact_jsonl_path_task.display()
                                    );
                                }
                            }
                        }
                    });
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
                last_write_log = Instant::now();
            }
        }
    })
}

/// Pull events for one time window.
///
/// Returns `(window_events, fact_jsonl_path_hint)`.
/// `fact_jsonl_path_hint` is the JSONL file for `today_local` — used
/// only as the `provenance.fact_stream` value in the markdown
/// frontmatter, NOT as a path the model is told to read directly.
fn read_events_for_window(
    data_dir: &Path,
    db_path: &Path,
    from_ms: i64,
    now_ms: i64,
) -> Result<(Vec<ProjectEvent>, PathBuf), String> {
    let storage = FactStreamStorage::new(data_dir);
    let reader = FactStreamReader::new(storage);

    // FactStreamReader::range takes seconds, not ms.
    let from_s = from_ms / 1000;
    let to_s = now_ms / 1000;

    let windows = reader
        .range(from_s, to_s)
        .map_err(|e| format!("fact_stream range: {}", e))?;

    // Frames in range from screen_memory.
    let sm_reader = ScreenMemoryReader::new(db_path);
    let frames = sm_reader
        .read_frames_in_range(from_ms, now_ms)
        .map_err(|e| format!("screen_memory read_frames_in_range: {}", e))?;

    let events = merge_events(windows, frames);

    // Provenance hint for the markdown frontmatter.
    let today_local = Local::now().date_naive();
    let fact_jsonl_path = fact_jsonl_path_for_today(data_dir, today_local);

    Ok((events, fact_jsonl_path))
}

fn fact_jsonl_path_for_today(data_dir: &Path, today_local: chrono::NaiveDate) -> PathBuf {
    data_dir
        .join("fact_stream")
        .join(format!("{}", today_local.format("%Y-%m-%d")))
        .join("snapshots.jsonl")
}

#[allow(clippy::too_many_arguments)]
fn write_projector_health(
    paths: &WorldProjectorPaths,
    day_path: &Path,
    now_ms: i64,
    last_successful_write_ms: Option<i64>,
    last_current_write_ms: Option<i64>,
    current_event_count: usize,
    day_state: &Arc<Mutex<DayProjectionState>>,
    fact_jsonl_path: &Path,
    screen_memory_db_path: &Path,
    last_phase: &str,
    last_error: Option<String>,
) {
    let fact_stream_mtime = std::fs::metadata(fact_jsonl_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
        });
    let sm_mtime = std::fs::metadata(screen_memory_db_path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let dt: chrono::DateTime<chrono::Local> = t.into();
            dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, false)
        });

    let day = day_state.lock().ok().map(|state| state.clone()).unwrap_or_default();
    let health = ProjectorHealth {
        last_tick_ms: now_ms,
        last_successful_write_ms,
        last_current_write_ms,
        last_day_started_ms: day.last_started_ms,
        last_day_write_ms: day.last_write_ms,
        current_md_path: paths.current_md_path.display().to_string(),
        day_md_path: day_path.display().to_string(),
        current_event_count,
        day_event_count: day.event_count,
        day_write_in_flight: day.in_flight,
        last_phase: last_phase.to_string(),
        source_fact_stream_mtime: fact_stream_mtime,
        source_screen_memory_mtime: sm_mtime,
        last_error: last_error.or(day.last_error),
    };
    if let Ok(json) = serde_json::to_string_pretty(&health) {
        let _ = atomic_write_json(&paths.projector_health_path, &json);
    }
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
    fn read_events_for_window_returns_empty_vec_when_no_data() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        // Initialize empty schema so reader doesn't error on missing db.
        let sm = ScreenMemoryPaths::from_data_dir(data_dir);
        sm.ensure_dirs().unwrap();
        crate::screen_memory::storage::schema::ensure_schema(&sm.db_path).unwrap();

        let now_ms = chrono::Utc::now().timestamp_millis();
        let result = read_events_for_window(
            data_dir,
            &sm.db_path,
            now_ms - 30 * 60 * 1000,
            now_ms,
        )
        .unwrap();
        let (events, _) = result;
        assert!(events.is_empty());
    }
}
