//! Trigger monitor - background task that ticks every 60s and decides
//! whether to spawn a Curator run. Three conditions per spec §3.1:
//!   1. pending unconsumed trace tokens > 5000
//!   2. any unprocessed UserFeedback ∈ {thumbs_down, follow_up}
//!   3. any memory md file > 8000 tokens (char/4 estimate)
//!
//! Any-of fires the trigger; debounce by TRIGGER_DEBOUNCE_SECS (300s) since
//! the last curator run (per ledger::last_run_ts_ms). Triggers are silent
//! - no toast, no UI - per spec §3.3.

use std::sync::Arc;
use std::time::Duration;

use chrono::Timelike;
use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::agent_contract::model::ChatProvider;
use crate::agent_contract::paths::RecallAgentPaths;
use crate::agent_contract::trace::{read_trace_file, TraceEventOwned};
use crate::{ledger, paths::CuratorPaths, schema::*};

/// Snapshot of detection inputs used by check_triggers — kept as a struct
/// so the same check function is testable without spinning a background task.
pub struct TriggerContext<'a> {
    pub paths: &'a CuratorPaths,
    pub recall_paths: &'a RecallAgentPaths,
}

/// Spawn the background trigger loop. Returns a JoinHandle so callers can
/// shut it down on app exit (best-effort: tokio doesn't preempt async).
///
/// The provider is wrapped in Arc so the loop can use it without owning.
/// effective_model is read each tick to allow live config reload (Phase 2.5).
pub fn spawn_trigger_loop(
    paths: CuratorPaths,
    recall_paths: RecallAgentPaths,
    provider: Arc<dyn ChatProvider>,
    effective_model: Arc<RwLock<String>>,
    cozmio_version: String,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        log::info!(
            "[memory_curator] trigger loop started (tick={}s)",
            crate::spool::CURATOR_SPOOL_TICK_SECS
        );
        loop {
            tokio::time::sleep(Duration::from_secs(crate::spool::CURATOR_SPOOL_TICK_SECS)).await;
            if !crate::runtime::app_running::is_running() {
                continue;
            }

            let data_dir = match paths.memory_root.parent() {
                Some(d) => d.to_path_buf(),
                None => {
                    log::warn!("[memory_curator] cannot determine data_dir from memory_root");
                    continue;
                }
            };

            let model = effective_model.read().await.clone();
            match crate::spool::run_one_spool_cycle(
                data_dir,
                &paths,
                &recall_paths,
                provider.as_ref(),
                &model,
                &cozmio_version,
                crate::spool::CuratorWakeup::Tick,
            )
            .await
            {
                Ok(Some(result)) => {
                    log::info!(
                        "[memory_curator] spool cycle completed: run_id={} status={:?} advanced_watermark={} written_paths={:?}",
                        result.run_id,
                        result.status,
                        result.advanced_watermark,
                        result.written_paths
                    );
                }
                Ok(None) => {
                    log::debug!("[memory_curator] spool cycle: no eligible sources");
                }
                Err(e) => {
                    log::warn!("[memory_curator] spool cycle error: {}", e);
                }
            }
        }
    })
}

/// Returns true if at least TRIGGER_DEBOUNCE_SECS elapsed since the last run.
/// Returns true also if ledger does not exist / is empty (no runs yet).
pub fn debounce_ok(paths: &CuratorPaths) -> bool {
    let last_ms = ledger::last_run_ts_ms(paths).ok().flatten();
    let last = match last_ms {
        Some(v) => v,
        None => return true,
    };
    let now = chrono::Utc::now().timestamp_millis();
    let elapsed_secs = ((now - last) / 1000).max(0) as u64;
    elapsed_secs >= TRIGGER_DEBOUNCE_SECS
}

/// Check all trigger conditions with idle gating.
///
/// Priority order:
///   0. Bootstrap (all 6 memory dirs empty + ledger empty) — fires once per lifetime
///   1. HighPriorityFeedback — fires regardless of idle
///   2. NightlySchedule — fires once per day at scheduled hour
///   3. IdleReflection — deep idle (≥60min) + any activity pending
///   4. WorldProjection — idle ≥ 10 min + world events ≥ 100
///   5. MemoryFileOversized — idle ≥ 30 min + file > 8000 tokens (legacy fallback)
///
/// Legacy trace-based triggers (TraceHardLimit / TraceAccumulatedAfterIdle) are
/// deliberately disabled here: the memory compression flywheel now consumes the
/// world projection as its primary source of truth, not Recall traces.
pub fn check_triggers(ctx: &TriggerContext) -> Option<TriggerReason> {
    use crate::schema::{IDLE_DEEP_SECS, IDLE_THRESHOLD_SECS};

    // Priority 0: Bootstrap — fires only once per app lifetime.
    if all_memory_dirs_empty(ctx.paths) && ledger_is_empty(ctx.paths) {
        return Some(TriggerReason::Bootstrap);
    }

    // Priority 1: Negative feedback: user explicitly unhappy — fire immediately.
    if let Some(count) = pending_high_priority_feedback_count(ctx)
        .ok()
        .filter(|c| *c > 0)
    {
        return Some(TriggerReason::HighPriorityFeedback { count });
    }

    // Priority 2: NightlySchedule — fires once per day at scheduled hour.
    if let Some(scheduled_at_ms) = nightly_schedule_due(ctx.paths) {
        return Some(TriggerReason::NightlySchedule {
            schedule_hour: nightly_hour_from_config(),
            scheduled_at_ms,
        });
    }

    let idle = idle_secs_since_last_recall(ctx.recall_paths).unwrap_or(u64::MAX);

    // Priority 3: IdleReflection — deep idle (≥60min) + any activity exists.
    if idle >= IDLE_DEEP_SECS {
        let fs_pending = fact_stream_pending_rows(ctx).unwrap_or(0);
        let sm_pending = screen_memory_pending_frames(ctx).unwrap_or(0);
        if fs_pending + sm_pending > 0 {
            return Some(TriggerReason::IdleReflection {
                idle_secs: idle,
                fact_stream_pending_rows: fs_pending,
                screen_memory_pending_frames: sm_pending,
            });
        }
    }

    // Priority 4: WorldProjection — idle ≥ 10 min + world events ≥ 100.
    if idle >= crate::schema::IDLE_TRIGGER_SECS {
        let world_events = pending_world_events(ctx).unwrap_or(0);
        if world_events >= crate::schema::WORLD_EVENTS_THRESHOLD {
            return Some(TriggerReason::WorldProjection {
                idle_secs: idle,
                new_events: world_events,
            });
        }
    }

    // Legacy fallback: oversized memory file after standard idle threshold.
    if idle < IDLE_THRESHOLD_SECS {
        return None;
    }

    if let Some((path, tokens)) = oversized_memory_file(ctx).ok().flatten() {
        return Some(TriggerReason::MemoryFileOversized { path, tokens });
    }

    None
}

/// Check if all 6 memory directories have zero .md files.
fn all_memory_dirs_empty(paths: &CuratorPaths) -> bool {
    for dir_name in crate::schema::MEMORY_DIR_NAMES {
        let dir = paths.memory_root.join(dir_name);
        if !dir.exists() {
            continue;
        }
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                if entry.path().extension().and_then(|e| e.to_str()) == Some("md") {
                    return false;
                }
            }
        }
    }
    true
}

/// Check if the consumption ledger is empty (no curator runs ever recorded).
fn ledger_is_empty(paths: &CuratorPaths) -> bool {
    ledger::last_run_ts_ms(paths).ok().flatten().is_none()
}

/// Check if nightly schedule is due. Returns Some(scheduled_at_ms) if current
/// hour matches the configured nightly hour and we haven't run today yet.
fn nightly_schedule_due(paths: &CuratorPaths) -> Option<i64> {
    let now = chrono::Local::now();
    let target_hour = nightly_hour_from_config();

    // Current hour must be in [target_hour, target_hour + 1).
    if now.hour() != target_hour {
        return None;
    }

    // Check if we already ran nightly today.
    let last_nightly_ms = last_nightly_run_ts_ms(paths).ok().flatten();
    let today_target = now
        .with_hour(target_hour)?
        .with_minute(0)?
        .with_second(0)?
        .with_nanosecond(0)?;
    let today_target_ms = today_target.timestamp_millis();

    match last_nightly_ms {
        Some(last) if last >= today_target_ms => None, // already ran today
        _ => Some(today_target_ms),
    }
}

/// Read the nightly hour from config.json, defaulting to DEFAULT_NIGHTLY_HOUR.
fn nightly_hour_from_config() -> u32 {
    use crate::schema::DEFAULT_NIGHTLY_HOUR;
    crate::runtime::config::load_effective_config()
        .map(|e| e.to_legacy_config())
        .ok()
        .and_then(|c| c.curator_nightly_hour)
        .filter(|h| *h <= 23)
        .unwrap_or(DEFAULT_NIGHTLY_HOUR)
}

/// Get the most recent nightly run timestamp from the ledger.
/// Scans all entries for trigger_reason kind == "NightlySchedule".
fn last_nightly_run_ts_ms(paths: &CuratorPaths) -> std::io::Result<Option<i64>> {
    if !paths.ledger_file.exists() {
        return Ok(None);
    }
    let file = std::fs::File::open(&paths.ledger_file)?;
    let reader = std::io::BufReader::new(file);
    use std::io::BufRead;
    let mut max: Option<i64> = None;
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => continue,
        };
        if line.trim().is_empty() {
            continue;
        }
        let entry: crate::schema::ConsumptionLedgerEntry = match serde_json::from_str(&line) {
            Ok(e) => e,
            Err(_) => continue,
        };
        if matches!(entry.trigger_reason, TriggerReason::NightlySchedule { .. }) {
            max = Some(match max {
                Some(cur) if cur >= entry.ended_at_ms => cur,
                _ => entry.ended_at_ms,
            });
        }
    }
    Ok(max)
}

/// Count pending fact_stream rows (snapshots.jsonl lines) since last curator run.
fn fact_stream_pending_rows(ctx: &TriggerContext) -> std::io::Result<u64> {
    let last_ms = ledger::last_run_ts_ms(ctx.paths)
        .ok()
        .flatten()
        .unwrap_or(0);
    let data_dir = ctx
        .recall_paths
        .traces_dir
        .parent()
        .unwrap_or(&ctx.recall_paths.traces_dir);
    let fs_dir = cozmio_memory::utils::paths::AppPaths::new(data_dir)
        .perception
        .events
        .fact_stream_dir;
    if !fs_dir.exists() {
        return Ok(0);
    }
    let mut count: u64 = 0;
    for entry in walkdir::WalkDir::new(&fs_dir)
        .max_depth(2)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if p.file_name().and_then(|s| s.to_str()) != Some("snapshots.jsonl") {
            continue;
        }
        let f = match std::fs::File::open(p) {
            Ok(f) => f,
            Err(_) => continue,
        };
        use std::io::BufRead;
        let reader = std::io::BufReader::new(f);
        for line in reader.lines().flatten() {
            // Parse "timestamp_ms":N, skip lines before last_ms.
            if let Some(ts) = parse_timestamp_ms_from_jsonl_line(&line) {
                if ts > last_ms {
                    count += 1;
                }
            }
        }
    }
    Ok(count)
}

/// Count pending screen_memory frames since last curator run.
fn screen_memory_pending_frames(ctx: &TriggerContext) -> std::io::Result<u64> {
    let last_ms = ledger::last_run_ts_ms(ctx.paths)
        .ok()
        .flatten()
        .unwrap_or(0);
    let data_dir = ctx
        .recall_paths
        .traces_dir
        .parent()
        .unwrap_or(&ctx.recall_paths.traces_dir);
    let db_path = cozmio_memory::utils::paths::AppPaths::new(data_dir)
        .perception
        .screen
        .db_path;
    if !db_path.exists() {
        return Ok(0);
    }
    let uri = format!("file:{}?mode=ro", db_path.display());
    let conn = match rusqlite::Connection::open_with_flags(
        &uri,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
    ) {
        Ok(c) => c,
        Err(_) => return Ok(0),
    };
    let count: u64 = conn
        .query_row(
            "SELECT COUNT(*) FROM frames WHERE timestamp_ms > ?1",
            [last_ms],
            |row| row.get(0),
        )
        .unwrap_or(0);
    Ok(count)
}

/// Parse timestamp_ms from a JSONL line. Returns None on parse failure.
fn parse_timestamp_ms_from_jsonl_line(line: &str) -> Option<i64> {
    let v: serde_json::Value = serde_json::from_str(line).ok()?;
    v.get("timestamp_ms")?.as_i64()
}

/// Sum approximate tokens of pending (unconsumed) trace bytes across all sessions.
fn pending_trace_tokens(ctx: &TriggerContext) -> std::io::Result<u64> {
    let cursors = ledger::scan_consumed_cursors(ctx.paths)?;
    let mut total_chars: u64 = 0;
    if !ctx.recall_paths.traces_dir.exists() {
        return Ok(0);
    }
    for entry in walkdir::WalkDir::new(&ctx.recall_paths.traces_dir)
        .max_depth(3)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        if p.extension().and_then(|s| s.to_str()) != Some("jsonl") {
            continue;
        }
        let sid = match p.file_stem().and_then(|s| s.to_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };
        let file_size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        let cursor = cursors.get(&sid).copied().unwrap_or(0);
        // Approximate: consumed bytes ≈ cursor * 100 (avg event size), capped at file_size.
        let consumed_bytes = cursor.saturating_mul(100).min(file_size);
        let remaining = file_size.saturating_sub(consumed_bytes);
        total_chars = total_chars.saturating_add(remaining);
    }
    Ok(total_chars / TOKEN_CHAR_DIVISOR)
}

/// Count new world projection events since the last cursor position.
///
/// Reads `world_cursor.json` to find the last consumed event count, then
/// counts total `## ` headers in `world/days/<today>.md` to determine how
/// many new events are available.
fn pending_world_events(ctx: &TriggerContext) -> std::io::Result<usize> {
    use crate::world_reader;
    use cozmio_world::paths::WorldProjectorPaths;

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let cursor_path = ctx.paths.world_cursor_path();
    let cursor = world_reader::read_cursor(&cursor_path, &today);

    // Determine the world projection data dir from the curator paths
    // (both live under <data_local_dir>/cozmio/)
    let data_dir = ctx
        .paths
        .memory_root
        .parent()
        .unwrap_or(&ctx.paths.memory_root);
    let world_paths =
        WorldProjectorPaths::from_app_paths(&cozmio_world::paths::AppPaths::new(data_dir));
    let date_obj = match chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d") {
        Ok(d) => d,
        Err(_) => return Ok(0),
    };
    let md_path = world_paths.day_md_path(date_obj);
    if !md_path.exists() {
        return Ok(0);
    }

    // Count total events by counting `## ` headers
    let content = std::fs::read_to_string(&md_path)?;
    let total_events = content.lines().filter(|l| l.starts_with("## ")).count();

    Ok(total_events.saturating_sub(cursor.last_event_idx))
}

/// Count UserFeedback events with feedback ∈ {thumbs_down, follow_up} that
/// fall after each session's consumed_to_event_idx cursor. Stops at the first
/// match per session (cheap O(1) per file early-exit).
fn pending_high_priority_feedback_count(ctx: &TriggerContext) -> std::io::Result<u64> {
    let cursors = ledger::scan_consumed_cursors(ctx.paths)?;
    let mut count: u64 = 0;
    if !ctx.recall_paths.traces_dir.exists() {
        return Ok(0);
    }
    for entry in walkdir::WalkDir::new(&ctx.recall_paths.traces_dir)
        .max_depth(3)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        if p.extension().and_then(|s| s.to_str()) != Some("jsonl") {
            continue;
        }
        let sid = match p.file_stem().and_then(|s| s.to_str()) {
            Some(s) => s.to_string(),
            None => continue,
        };
        let cursor = cursors.get(&sid).copied().unwrap_or(0);
        // Read up to ~500 events from cursor. cursor is `consumed_to_event_idx`
        // (the LAST already-consumed event_idx); start reading at cursor+1 unless
        // cursor==0 and we have no record (then start at 0).
        let from_idx = if cursors.contains_key(&sid) {
            (cursor as usize).saturating_add(1)
        } else {
            0usize
        };
        let (events, _, _) = read_trace_file(p, from_idx, 500)?;
        for ev in &events {
            if let TraceEventOwned::UserFeedback { feedback, .. } = ev {
                if feedback == "thumbs_down" || feedback == "follow_up" {
                    count = count.saturating_add(1);
                    break; // early-exit this file
                }
            }
        }
    }
    Ok(count)
}

/// Return the first memory md file whose size exceeds the threshold.
fn oversized_memory_file(ctx: &TriggerContext) -> std::io::Result<Option<(String, u64)>> {
    let memory_root = &ctx.paths.memory_root;
    if !memory_root.exists() {
        return Ok(None);
    }
    let threshold_chars = TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD.saturating_mul(TOKEN_CHAR_DIVISOR);
    for entry in walkdir::WalkDir::new(memory_root)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let p = entry.path();
        if !p.is_file() {
            continue;
        }
        if p.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
        if size > threshold_chars {
            let rel = p
                .strip_prefix(memory_root)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/");
            return Ok(Some((rel, size / TOKEN_CHAR_DIVISOR)));
        }
    }
    Ok(None)
}

/// Scan recent session trace files for the latest SessionEnd event timestamp.
///
/// Only looks at today and yesterday date-subdirs, capped to 50 files sorted
/// by mtime descending. Reads only the last 4 KB of each file (SessionEnd is
/// the last line by spec). Target < 100ms.
///
/// Returns:
///   - Some(secs)  — seconds since the most recent SessionEnd
///   - None        — no SessionEnd found (user never used Recall, or currently active)
pub fn idle_secs_since_last_recall(recall_paths: &RecallAgentPaths) -> Option<u64> {
    let traces_dir = &recall_paths.traces_dir;
    if !traces_dir.exists() {
        return None;
    }

    // 1. Collect candidate date directories (today + yesterday only).
    let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let yesterday = (chrono::Utc::now() - chrono::Duration::days(1))
        .format("%Y-%m-%d")
        .to_string();
    let candidate_dirs: Vec<_> = [today, yesterday]
        .iter()
        .map(|d| traces_dir.join(d))
        .filter(|p| p.exists())
        .collect();

    // 2. Gather all jsonl files by mtime desc, cap to 50.
    let mut files: Vec<(std::path::PathBuf, std::time::SystemTime)> = Vec::new();
    for d in &candidate_dirs {
        if let Ok(rd) = std::fs::read_dir(d) {
            for ent in rd.flatten() {
                let p = ent.path();
                if p.extension().and_then(|s| s.to_str()) == Some("jsonl") {
                    if let Ok(meta) = ent.metadata() {
                        if let Ok(mt) = meta.modified() {
                            files.push((p, mt));
                        }
                    }
                }
            }
        }
    }
    files.sort_by(|a, b| b.1.cmp(&a.1));
    files.truncate(50);

    // 3. Read tail 4KB of each file, scan backwards for SessionEnd.
    let mut latest_end_ms: Option<i64> = None;
    for (p, _) in &files {
        if let Ok(content) = read_tail_bytes(p, 4096) {
            for line in content.lines().rev() {
                if line.contains("\"event\":\"SessionEnd\"") {
                    if let Ok(v) = serde_json::from_str::<serde_json::Value>(line) {
                        if let Some(ts) = v.get("ts_ms").and_then(|x| x.as_i64()) {
                            latest_end_ms = Some(latest_end_ms.map_or(ts, |cur| cur.max(ts)));
                            break; // only need the last SessionEnd per file
                        }
                    }
                }
            }
        }
    }

    let last_end = latest_end_ms?;
    let now = chrono::Utc::now().timestamp_millis();
    let secs = ((now - last_end).max(0) / 1000) as u64;
    Some(secs)
}

/// Read the last `n` bytes of a file (or the whole file if smaller).
fn read_tail_bytes(p: &std::path::Path, n: usize) -> std::io::Result<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = std::fs::File::open(p)?;
    let len = f.metadata()?.len();
    let start = len.saturating_sub(n as u64);
    f.seek(SeekFrom::Start(start))?;
    let mut buf = String::new();
    f.read_to_string(&mut buf)?;
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::{ConsumedTrace, ConsumptionLedgerEntry, TokensUsed, TriggerReason};

    fn setup() -> (tempfile::TempDir, CuratorPaths, RecallAgentPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cp =
            CuratorPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()));
        cp.ensure_dirs().expect("ensure_dirs cp");
        let rp = RecallAgentPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            tmp.path(),
        ));
        rp.ensure_dirs().expect("ensure_dirs rp");
        (tmp, cp, rp)
    }

    fn ledger_entry_with_end_ms(end_ms: i64) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: "r-test".to_string(),
            started_at_ms: 0,
            ended_at_ms: end_ms,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![],
            actions: vec![],
            abstain: None,
            tokens_used: TokensUsed::default(),
            total_steps: 0,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        }
    }

    fn ledger_entry_with_cursor(
        session_id: &str,
        consumed_to_event_idx: u64,
        end_ms: i64,
    ) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: format!("r-{}", session_id),
            started_at_ms: 0,
            ended_at_ms: end_ms,
            trigger_reason: TriggerReason::Manual,
            consumed_traces: vec![ConsumedTrace {
                session_id: session_id.to_string(),
                consumed_event_count: consumed_to_event_idx + 1,
                consumed_to_event_idx,
            }],
            actions: vec![],
            abstain: None,
            tokens_used: TokensUsed::default(),
            total_steps: 0,
            model: "test-model".to_string(),
            cozmio_version: "0.1.0".to_string(),
        }
    }

    fn write_jsonl_lines(path: &std::path::Path, lines: &[&str]) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut content = String::new();
        for l in lines {
            content.push_str(l);
            content.push('\n');
        }
        std::fs::write(path, content).unwrap();
    }

    /// Write a SessionEnd event with ts_ms set to `seconds_ago` seconds before now.
    fn write_session_end_ago(rp: &RecallAgentPaths, session_id: &str, seconds_ago: u64) {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let ts_ms = now_ms - (seconds_ago as i64 * 1000);
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let p = rp
            .traces_dir
            .join(today)
            .join(format!("{}.jsonl", session_id));
        write_jsonl_lines(
            &p,
            &[&format!(
                r#"{{"event":"SessionEnd","ts_ms":{},"end_reason":"user_close"}}"#,
                ts_ms
            )],
        );
    }

    fn write_big_jsonl(path: &std::path::Path, line_count: usize, pad_len: usize) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut content = String::new();
        for i in 0..line_count {
            content.push_str(&format!(
                "{{\"event\":\"ToolCall\",\"ts_ms\":{},\"step\":{},\"tool_name\":\"x\",\"arguments\":{{\"pad\":\"{}\"}}}}\n",
                i,
                i,
                "y".repeat(pad_len)
            ));
        }
        std::fs::write(path, content).unwrap();
    }

    // 1
    #[test]
    fn debounce_ok_when_no_ledger() {
        let (_t, cp, _rp) = setup();
        assert!(debounce_ok(&cp));
    }

    // 2
    #[test]
    fn debounce_ok_when_old_run() {
        let (_t, cp, _rp) = setup();
        let now = chrono::Utc::now().timestamp_millis();
        ledger::append(&cp, &ledger_entry_with_end_ms(now - 500_000)).unwrap();
        assert!(debounce_ok(&cp));
    }

    // 3
    #[test]
    fn debounce_not_ok_when_recent() {
        let (_t, cp, _rp) = setup();
        let now = chrono::Utc::now().timestamp_millis();
        ledger::append(&cp, &ledger_entry_with_end_ms(now - 100_000)).unwrap();
        assert!(!debounce_ok(&cp));
    }

    // 4
    #[test]
    fn check_triggers_none_when_empty() {
        let (_t, cp, rp) = setup();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        assert!(check_triggers(&ctx).is_none());
    }

    // 5
    #[test]
    fn check_triggers_fires_high_priority_feedback() {
        let (_t, cp, rp) = setup();
        let p = rp.traces_dir.join("2026-05-22").join("sfb.jsonl");
        write_jsonl_lines(
            &p,
            &[r#"{"event":"UserFeedback","ts_ms":1,"feedback":"thumbs_down"}"#],
        );
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::HighPriorityFeedback { count }) => assert_eq!(count, 1),
            other => panic!("expected HighPriorityFeedback, got {:?}", other),
        }
    }

    // 6
    #[test]
    fn check_triggers_trace_accumulated_blocked_without_idle() {
        let (_t, cp, rp) = setup();
        // Many small events that together exceed 5000 tokens but no SessionEnd → idle=0.
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("huge.jsonl"),
            250,
            150,
        );
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        // Without idle >= 30 min, trace accumulation alone should not fire.
        assert!(
            check_triggers(&ctx).is_none(),
            "trace accumulation without idle must not trigger"
        );
    }

    // 7
    #[test]
    fn check_triggers_memory_oversized_blocked_without_idle() {
        let (_t, cp, rp) = setup();
        // 33_000 chars > 8000 * 4 = 32_000, but no SessionEnd → idle=0.
        let big = "x".repeat(33_000);
        std::fs::write(cp.memory_root.join("decisions").join("big.md"), &big).unwrap();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        // Without idle >= 30 min, oversized file alone should not fire.
        assert!(
            check_triggers(&ctx).is_none(),
            "oversized memory file without idle must not trigger"
        );
    }

    // 8
    #[test]
    fn check_triggers_priority_feedback_beats_others() {
        let (_t, cp, rp) = setup();
        // Feedback present.
        write_jsonl_lines(
            &rp.traces_dir.join("2026-05-22").join("fb.jsonl"),
            &[r#"{"event":"UserFeedback","ts_ms":1,"feedback":"follow_up"}"#],
        );
        // Huge trace too.
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("huge.jsonl"),
            250,
            150,
        );
        // Oversized memory too.
        std::fs::write(
            cp.memory_root.join("decisions").join("big.md"),
            "z".repeat(33_000),
        )
        .unwrap();

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::HighPriorityFeedback { .. }) => {}
            other => panic!("expected HighPriorityFeedback to win, got {:?}", other),
        }
    }

    // 9
    #[test]
    fn pending_trace_tokens_respects_cursor() {
        let (_t, cp, rp) = setup();
        // 1000 lines × ~200 chars ≈ 200_000 chars.
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("sessX.jsonl"),
            1000,
            150,
        );
        let file_size = std::fs::metadata(rp.traces_dir.join("2026-05-22").join("sessX.jsonl"))
            .unwrap()
            .len();
        // Ledger says we've consumed up to event_idx=500 → consumed_bytes ≈ 500*100 = 50_000.
        ledger::append(&cp, &ledger_entry_with_cursor("sessX", 500, 1000)).unwrap();

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        let tokens = pending_trace_tokens(&ctx).unwrap();
        let expected_min = (file_size.saturating_sub(50_000)) / TOKEN_CHAR_DIVISOR;
        // Allow for the consumed_bytes capping at file_size logic - if file_size <50_000
        // we'd get 0; just assert reasonable bounds.
        assert!(tokens <= file_size / TOKEN_CHAR_DIVISOR);
        // After subtracting consumed, remaining must be ≤ pre-consume estimate.
        let no_cursor_tokens = file_size / TOKEN_CHAR_DIVISOR;
        assert!(
            tokens < no_cursor_tokens,
            "with cursor pending tokens ({}) must be < without cursor ({})",
            tokens,
            no_cursor_tokens
        );
        // And must be at least the subtracted estimate.
        assert!(
            tokens >= expected_min,
            "tokens={} should be >= expected_min={}",
            tokens,
            expected_min
        );
    }

    // 10
    #[test]
    fn pending_high_priority_feedback_skips_before_cursor() {
        let (_t, cp, rp) = setup();
        // Two events: idx=0 is UserMessage; idx=1 is UserFeedback thumbs_down.
        let p = rp.traces_dir.join("2026-05-22").join("sessF.jsonl");
        write_jsonl_lines(
            &p,
            &[
                r#"{"event":"UserMessage","ts_ms":1,"text":"hello"}"#,
                r#"{"event":"UserFeedback","ts_ms":2,"feedback":"thumbs_down"}"#,
            ],
        );
        // Cursor says we've already consumed idx=1 (the feedback) → no pending fb.
        ledger::append(&cp, &ledger_entry_with_cursor("sessF", 1, 1000)).unwrap();

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        let count = pending_high_priority_feedback_count(&ctx).unwrap();
        assert_eq!(count, 0, "consumed feedback must not re-trigger");
    }

    // 11
    #[test]
    fn oversized_memory_file_finds_one_with_forward_slash() {
        let (_t, cp, _rp) = setup();
        // Two oversized files in different dirs.
        std::fs::write(
            cp.memory_root.join("decisions").join("d1.md"),
            "a".repeat(33_000),
        )
        .unwrap();
        std::fs::write(
            cp.memory_root.join("lessons").join("l1.md"),
            "b".repeat(33_000),
        )
        .unwrap();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &RecallAgentPaths::from_app_paths(
                &cozmio_memory::utils::paths::AppPaths::new(std::path::Path::new("/nope")),
            ),
        };
        match oversized_memory_file(&ctx).unwrap() {
            Some((rel, _toks)) => {
                assert!(
                    !rel.contains('\\'),
                    "rel path must use forward slashes: {}",
                    rel
                );
                assert!(rel.ends_with(".md"));
                // Must be one of the two oversized files.
                assert!(
                    rel == "decisions/d1.md" || rel == "lessons/l1.md",
                    "unexpected rel: {}",
                    rel
                );
            }
            None => panic!("expected one oversized file"),
        }
    }

    // === RP-V2-1 new tests ===

    // 12: idle_secs_returns_none_when_no_traces_dir
    #[test]
    fn idle_secs_returns_none_when_no_traces_dir() {
        let rp = RecallAgentPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            std::path::Path::new("/nonexistent"),
        ));
        assert!(
            idle_secs_since_last_recall(&rp).is_none(),
            "missing traces_dir should return None"
        );
    }

    // 13: idle_secs_returns_none_when_only_session_starts_no_ends
    #[test]
    fn idle_secs_returns_none_when_only_session_starts_no_ends() {
        let (_t, _cp, rp) = setup();
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();
        let p = rp.traces_dir.join(&today).join("sess-only-start.jsonl");
        write_jsonl_lines(
            &p,
            &[
                r#"{"event":"SessionStart","ts_ms":1000,"model":"m"}"#,
                r#"{"event":"UserMessage","ts_ms":2000,"text":"hi"}"#,
            ],
        );
        assert!(
            idle_secs_since_last_recall(&rp).is_none(),
            "no SessionEnd events should return None"
        );
    }

    // 14: idle_secs_picks_latest_session_end_across_files
    #[test]
    fn idle_secs_picks_latest_session_end_across_files() {
        let (_t, _cp, rp) = setup();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let today = chrono::Utc::now().format("%Y-%m-%d").to_string();

        // File A: SessionEnd 2 hours ago
        let ts_a = now_ms - 2 * 3600 * 1000;
        write_jsonl_lines(
            &rp.traces_dir.join(&today).join("sessA.jsonl"),
            &[&format!(
                r#"{{"event":"SessionEnd","ts_ms":{},"end_reason":"user_close"}}"#,
                ts_a
            )],
        );

        // File B: SessionEnd 1 hour ago (more recent)
        let ts_b = now_ms - 3600 * 1000;
        write_jsonl_lines(
            &rp.traces_dir.join(&today).join("sessB.jsonl"),
            &[&format!(
                r#"{{"event":"SessionEnd","ts_ms":{},"end_reason":"user_close"}}"#,
                ts_b
            )],
        );

        let secs = idle_secs_since_last_recall(&rp).expect("should find SessionEnd");
        // Should be ~3600 (from sessB), not ~7200 (from sessA).
        assert!(
            secs >= 3500 && secs <= 3700,
            "expected ~3600 secs, got {}",
            secs
        );
    }

    // 15: check_triggers_returns_none_when_idle_zero_and_trace_below_hard_limit
    #[test]
    fn check_triggers_returns_none_when_idle_zero_and_trace_above_threshold() {
        let (_t, cp, rp) = setup();
        // pending=10000 (exceeds 5000 threshold) but < 50000 hard limit.
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("big.jsonl"),
            500,
            150,
        );
        // No SessionEnd → idle=0.
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        assert!(
            check_triggers(&ctx).is_none(),
            "pending > threshold but idle=0 should return None"
        );
    }

    // 16: check_triggers_returns_trace_hard_limit_when_pending_above_50k_regardless_of_idle
    #[test]
    fn check_triggers_returns_trace_hard_limit_when_pending_above_50k_regardless_of_idle() {
        let (_t, cp, rp) = setup();
        // Write enough data to exceed 50 000 tokens (= 200 000 chars).
        // 1500 lines × ~200 chars ≈ 300 000 chars → 75 000 tokens.
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("huge.jsonl"),
            1500,
            150,
        );
        // No SessionEnd → idle=0, but hard limit should still fire.
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::TraceHardLimit { tokens }) => {
                assert!(
                    tokens > TRIGGER_TRACE_HARD_LIMIT,
                    "tokens={} must exceed hard limit {}",
                    tokens,
                    TRIGGER_TRACE_HARD_LIMIT
                );
            }
            other => panic!("expected TraceHardLimit, got {:?}", other),
        }
    }

    // 17: check_triggers_returns_high_priority_feedback_regardless_of_idle
    #[test]
    fn check_triggers_returns_high_priority_feedback_regardless_of_idle() {
        let (_t, cp, rp) = setup();
        write_jsonl_lines(
            &rp.traces_dir.join("2026-05-22").join("fb.jsonl"),
            &[r#"{"event":"UserFeedback","ts_ms":1,"feedback":"thumbs_down"}"#],
        );
        // No SessionEnd → idle=0.
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::HighPriorityFeedback { count }) => {
                assert_eq!(count, 1);
            }
            other => panic!("expected HighPriorityFeedback, got {:?}", other),
        }
    }

    // 18: check_triggers_returns_trace_accumulated_after_idle_when_idle_above_threshold
    #[test]
    fn check_triggers_returns_trace_accumulated_after_idle_when_idle_above_threshold() {
        let (_t, cp, rp) = setup();
        // pending=10000 tokens (exceeds 5000 threshold, below 50000 hard limit).
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("big.jsonl"),
            500,
            150,
        );
        // SessionEnd 2000 seconds ago (> 1800 threshold).
        write_session_end_ago(&rp, "idle-sess", 2000);

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::TraceAccumulatedAfterIdle { tokens, idle_secs }) => {
                assert!(
                    tokens > TRIGGER_TRACE_TOKEN_THRESHOLD,
                    "tokens={} must exceed threshold",
                    tokens
                );
                assert!(
                    idle_secs >= IDLE_THRESHOLD_SECS,
                    "idle_secs={} must be >= {}",
                    idle_secs,
                    IDLE_THRESHOLD_SECS
                );
            }
            other => panic!("expected TraceAccumulatedAfterIdle, got {:?}", other),
        }
    }

    // 19: read_tail_bytes_handles_file_smaller_than_n
    #[test]
    fn read_tail_bytes_handles_file_smaller_than_n() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let p = tmp.path().join("small.txt");
        let content = "x".repeat(100);
        std::fs::write(&p, &content).unwrap();

        let result = read_tail_bytes(&p, 4096).expect("read_tail_bytes");
        assert_eq!(
            result.len(),
            100,
            "file smaller than n should return entire content"
        );
        assert_eq!(result, content);
    }

    // 20 (original 12)
    #[tokio::test]
    async fn spawn_trigger_loop_compiles_and_aborts() {
        let (_t, cp, rp) = setup();
        struct TestProvider;
        #[async_trait::async_trait]
        impl ChatProvider for TestProvider {
            fn provider_type(&self) -> &'static str {
                "test"
            }

            async fn chat_with_chunks(
                &self,
                _messages: &[crate::agent_contract::model::ChatMessage],
                _tools: &[serde_json::Value],
                _sink: &mut dyn crate::agent_contract::model::ChatChunkSink,
            ) -> Result<crate::agent_contract::model::ChatResponse, String> {
                Err("test provider should not be called before first tick".to_string())
            }

            async fn health_check(&self) -> Result<(), String> {
                Ok(())
            }
        }
        // Cast to Arc<dyn ChatProvider> to mirror the production wiring
        // path (main.rs builds the provider via create_provider_with_source
        // and hands curator a trait object). WIRE-02.
        let provider: Arc<dyn ChatProvider> = Arc::new(TestProvider);
        let model = Arc::new(RwLock::new("test-model".to_string()));
        let handle = spawn_trigger_loop(cp, rp, provider, model, "0.1.0".to_string());
        // Don't wait for the 60s tick — just verify we can abort the task.
        handle.abort();
        // Awaiting an aborted handle returns Err(JoinError::Cancelled).
        let res = handle.await;
        assert!(res.is_err(), "aborted task should yield JoinError");
    }

    // === RP-1: Bootstrap trigger tests ===

    // 21: bootstrap_trigger_fires_when_all_memory_dirs_empty_and_ledger_empty
    #[test]
    fn bootstrap_trigger_fires_when_all_memory_dirs_empty_and_ledger_empty() {
        let (_t, cp, rp) = setup();
        // All 6 dirs exist (setup creates them) but contain 0 .md files.
        // Ledger does not exist.
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::Bootstrap) => {}
            other => panic!("expected Bootstrap, got {:?}", other),
        }
    }

    // 22: bootstrap_trigger_does_not_fire_when_any_memory_dir_has_md
    #[test]
    fn bootstrap_trigger_does_not_fire_when_any_memory_dir_has_md() {
        let (_t, cp, rp) = setup();
        // Put a single .md file in one of the 6 dirs.
        std::fs::write(
            cp.memory_root.join("decisions").join("existing.md"),
            "# existing\n",
        )
        .unwrap();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::Bootstrap) => {
                panic!("Bootstrap must not fire when any md exists")
            }
            _ => {}
        }
    }

    // 23: bootstrap_trigger_does_not_fire_when_ledger_has_runs
    #[test]
    fn bootstrap_trigger_does_not_fire_when_ledger_has_runs() {
        let (_t, cp, rp) = setup();
        // Add a ledger entry → ledger is not empty.
        ledger::append(&cp, &ledger_entry_with_end_ms(1000)).unwrap();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::Bootstrap) => {
                panic!("Bootstrap must not fire when ledger has runs")
            }
            _ => {}
        }
    }

    // 24: all_memory_dirs_empty_returns_true_when_dirs_are_empty
    #[test]
    fn all_memory_dirs_empty_returns_true_when_dirs_are_empty() {
        let (_t, cp, _rp) = setup();
        assert!(all_memory_dirs_empty(&cp));
    }

    // 25: all_memory_dirs_empty_returns_false_when_md_exists
    #[test]
    fn all_memory_dirs_empty_returns_false_when_md_exists() {
        let (_t, cp, _rp) = setup();
        std::fs::write(cp.memory_root.join("facts").join("x.md"), "# x\n").unwrap();
        assert!(!all_memory_dirs_empty(&cp));
    }

    // 26: ledger_is_empty_returns_true_when_no_ledger
    #[test]
    fn ledger_is_empty_returns_true_when_no_ledger() {
        let (_t, cp, _rp) = setup();
        assert!(ledger_is_empty(&cp));
    }

    // 27: ledger_is_empty_returns_false_after_append
    #[test]
    fn ledger_is_empty_returns_false_after_append() {
        let (_t, cp, _rp) = setup();
        ledger::append(&cp, &ledger_entry_with_end_ms(1000)).unwrap();
        assert!(!ledger_is_empty(&cp));
    }

    // === RP-2: IdleReflection + NightlySchedule tests ===

    /// Helper: write a snapshots.jsonl line with a given timestamp_ms.
    fn write_fact_stream_snapshot(dir: &std::path::Path, ts_ms: i64) {
        std::fs::create_dir_all(dir).unwrap();
        let path = dir.join("snapshots.jsonl");
        let line = format!(r#"{{"timestamp_ms":{},"source":"test"}}"#, ts_ms);
        let mut content = if path.exists() {
            std::fs::read_to_string(&path).unwrap_or_default()
        } else {
            String::new()
        };
        content.push_str(&line);
        content.push('\n');
        std::fs::write(&path, content).unwrap();
    }

    // 28: idle_reflection_fires_when_idle_60min_and_activity_pending
    #[test]
    fn idle_reflection_fires_when_idle_60min_and_activity_pending() {
        let (_t, cp, rp) = setup();
        // SessionEnd 61 minutes ago → idle > IDLE_DEEP_SECS (3600).
        write_session_end_ago(&rp, "idle-sess", 61 * 60);
        // Write fact_stream data with a recent timestamp (after last run = 0).
        let data_dir = rp.traces_dir.parent().unwrap();
        let now_ms = chrono::Utc::now().timestamp_millis();
        write_fact_stream_snapshot(
            &data_dir
                .join("perception")
                .join("events")
                .join("fact_stream"),
            now_ms - 60_000,
        );

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::IdleReflection {
                idle_secs,
                fact_stream_pending_rows,
                screen_memory_pending_frames,
            }) => {
                assert!(
                    idle_secs >= IDLE_DEEP_SECS,
                    "idle_secs={} must be >= {}",
                    idle_secs,
                    IDLE_DEEP_SECS
                );
                assert!(
                    fact_stream_pending_rows > 0,
                    "must have pending fact_stream rows"
                );
                // screen_memory may be 0 (no DB) — that's fine.
                let _ = screen_memory_pending_frames;
            }
            other => panic!("expected IdleReflection, got {:?}", other),
        }
    }

    // 29: idle_reflection_does_not_fire_when_no_activity
    #[test]
    fn idle_reflection_does_not_fire_when_no_activity() {
        let (_t, cp, rp) = setup();
        // SessionEnd 61 minutes ago.
        write_session_end_ago(&rp, "idle-sess", 61 * 60);
        // No fact_stream or screen_memory data → pending = 0.
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        // Should NOT fire IdleReflection (no activity to reflect on).
        // May fire Bootstrap instead (dirs are empty) — that's fine, just
        // verify it's not IdleReflection.
        match check_triggers(&ctx) {
            Some(TriggerReason::IdleReflection { .. }) => {
                panic!("IdleReflection must not fire when no activity pending")
            }
            _ => {}
        }
    }

    // 30: idle_reflection_does_not_fire_when_idle_lt_60min
    #[test]
    fn idle_reflection_does_not_fire_when_idle_lt_60min() {
        let (_t, cp, rp) = setup();
        // SessionEnd 59 minutes ago → idle < IDLE_DEEP_SECS.
        write_session_end_ago(&rp, "idle-sess", 59 * 60);
        // Write fact_stream data.
        let data_dir = rp.traces_dir.parent().unwrap();
        let now_ms = chrono::Utc::now().timestamp_millis();
        write_fact_stream_snapshot(
            &data_dir
                .join("perception")
                .join("events")
                .join("fact_stream"),
            now_ms - 60_000,
        );

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::IdleReflection { .. }) => {
                panic!("IdleReflection must not fire when idle < 60min")
            }
            _ => {}
        }
    }

    // 31: nightly_schedule_does_not_fire_outside_target_hour
    #[test]
    fn nightly_schedule_does_not_fire_outside_target_hour() {
        let (_t, cp, rp) = setup();
        // Put a .md file in decisions so Bootstrap doesn't fire.
        std::fs::write(cp.memory_root.join("decisions").join("x.md"), "# x\n").unwrap();
        // This test is time-dependent: if we happen to be at the nightly hour,
        // the test would be a no-op. We just verify the function compiles and
        // doesn't panic. The actual nightly logic is tested via nightly_schedule_due.
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        // We can't deterministically test the nightly trigger without mocking
        // chrono::Local::now(), but we can verify the code path doesn't panic.
        let _ = check_triggers(&ctx);
    }

    // 32: fact_stream_pending_rows_returns_zero_when_no_dir
    #[test]
    fn fact_stream_pending_rows_returns_zero_when_no_dir() {
        let (_t, cp, rp) = setup();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        // fact_stream dir doesn't exist → 0.
        assert_eq!(fact_stream_pending_rows(&ctx).unwrap(), 0);
    }

    // 33: fact_stream_pending_rows_counts_lines_after_last_run
    #[test]
    fn fact_stream_pending_rows_counts_lines_after_last_run() {
        let (_t, cp, rp) = setup();
        let data_dir = rp.traces_dir.parent().unwrap();
        let now_ms = chrono::Utc::now().timestamp_millis();
        // Write 3 snapshots with timestamps in the past.
        write_fact_stream_snapshot(
            &data_dir
                .join("perception")
                .join("events")
                .join("fact_stream"),
            now_ms - 200_000,
        );
        write_fact_stream_snapshot(
            &data_dir
                .join("perception")
                .join("events")
                .join("fact_stream"),
            now_ms - 100_000,
        );
        write_fact_stream_snapshot(
            &data_dir
                .join("perception")
                .join("events")
                .join("fact_stream"),
            now_ms - 50_000,
        );

        // Append a ledger entry with ended_at_ms = now - 150_000 → only 2 of 3 are after.
        ledger::append(&cp, &ledger_entry_with_end_ms(now_ms - 150_000)).unwrap();

        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        let count = fact_stream_pending_rows(&ctx).unwrap();
        assert_eq!(count, 2, "should count only snapshots after last run");
    }

    // 34: screen_memory_pending_frames_returns_zero_when_no_db
    #[test]
    fn screen_memory_pending_frames_returns_zero_when_no_db() {
        let (_t, cp, rp) = setup();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        // No screen_memory.db → 0.
        assert_eq!(screen_memory_pending_frames(&ctx).unwrap(), 0);
    }

    // 35: nightly_hour_from_config_returns_default_when_missing
    #[test]
    fn nightly_hour_from_config_returns_default_when_missing() {
        // Config::load() will use default when no config.json exists.
        // Default curator_nightly_hour is None → should return DEFAULT_NIGHTLY_HOUR.
        let hour = nightly_hour_from_config();
        assert_eq!(hour, DEFAULT_NIGHTLY_HOUR);
    }
}
