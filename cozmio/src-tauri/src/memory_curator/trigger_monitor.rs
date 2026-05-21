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

use tokio::sync::RwLock;
use tokio::task::JoinHandle;

use crate::memory_curator::{ledger, paths::CuratorPaths, reactor, schema::*};
use crate::recall_agent::paths::RecallAgentPaths;
use crate::recall_agent::provider::OllamaChatProvider;
use crate::recall_agent::trace::{read_trace_file, TraceEventOwned};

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
    provider: Arc<OllamaChatProvider>,
    effective_model: Arc<RwLock<String>>,
    cozmio_version: String,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        log::info!(
            "[memory_curator] trigger loop started (tick={}s debounce={}s)",
            TRIGGER_TICK_SECS,
            TRIGGER_DEBOUNCE_SECS
        );
        loop {
            tokio::time::sleep(Duration::from_secs(TRIGGER_TICK_SECS)).await;

            // Debounce: skip if the last curator run finished < TRIGGER_DEBOUNCE_SECS ago.
            if !debounce_ok(&paths) {
                log::debug!("[memory_curator] tick skipped (debounce)");
                continue;
            }

            let ctx = TriggerContext {
                paths: &paths,
                recall_paths: &recall_paths,
            };
            let reason = match check_triggers(&ctx) {
                Some(r) => r,
                None => continue,
            };
            log::info!("[memory_curator] trigger fired: {:?}", reason);

            let model = effective_model.read().await.clone();
            let _ = reactor::run_curator_once(
                reason,
                &paths,
                &recall_paths,
                provider.as_ref(),
                &model,
                &cozmio_version,
            )
            .await;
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

/// Check all three trigger conditions. Returns Some(TriggerReason) for the
/// first matching condition (priority order: feedback > trace tokens > md size).
/// Returns None if no condition matches.
pub fn check_triggers(ctx: &TriggerContext) -> Option<TriggerReason> {
    // 1. Negative feedback: scan pending events (after cursor) per session.
    //    Fire on first thumbs_down or follow_up event seen.
    if let Some(count) = pending_high_priority_feedback_count(ctx)
        .ok()
        .filter(|c| *c > 0)
    {
        return Some(TriggerReason::HighPriorityFeedback { count });
    }

    // 2. Pending trace tokens.
    let pending_tokens = pending_trace_tokens(ctx).unwrap_or(0);
    if pending_tokens > TRIGGER_TRACE_TOKEN_THRESHOLD {
        return Some(TriggerReason::TraceAccumulated {
            tokens: pending_tokens,
        });
    }

    // 3. Oversized memory file.
    if let Some((path, tokens)) = oversized_memory_file(ctx).ok().flatten() {
        return Some(TriggerReason::MemoryFileOversized { path, tokens });
    }

    None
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory_curator::schema::{
        ConsumedTrace, ConsumptionLedgerEntry, TokensUsed, TriggerReason,
    };

    fn setup() -> (tempfile::TempDir, CuratorPaths, RecallAgentPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cp = CuratorPaths::from_data_dir(tmp.path());
        cp.ensure_dirs().expect("ensure_dirs cp");
        let rp = RecallAgentPaths::from_data_dir(tmp.path());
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
    fn check_triggers_fires_trace_accumulated() {
        let (_t, cp, rp) = setup();
        // Many small events that together exceed 5000 tokens (~20000 chars).
        // Use 250 lines × ~200 chars each ≈ 50 000 chars → 12 500 tokens.
        write_big_jsonl(
            &rp.traces_dir.join("2026-05-22").join("huge.jsonl"),
            250,
            150,
        );
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::TraceAccumulated { tokens }) => {
                assert!(
                    tokens > TRIGGER_TRACE_TOKEN_THRESHOLD,
                    "tokens={} must exceed threshold {}",
                    tokens,
                    TRIGGER_TRACE_TOKEN_THRESHOLD
                );
            }
            other => panic!("expected TraceAccumulated, got {:?}", other),
        }
    }

    // 7
    #[test]
    fn check_triggers_fires_memory_oversized() {
        let (_t, cp, rp) = setup();
        // 33_000 chars > 8000 * 4 = 32_000.
        let big = "x".repeat(33_000);
        std::fs::write(cp.memory_root.join("decisions").join("big.md"), &big).unwrap();
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match check_triggers(&ctx) {
            Some(TriggerReason::MemoryFileOversized { path, tokens }) => {
                assert!(path.contains("decisions"));
                assert!(path.ends_with("big.md"));
                assert!(tokens > TRIGGER_MEMORY_FILE_TOKEN_THRESHOLD);
            }
            other => panic!("expected MemoryFileOversized, got {:?}", other),
        }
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
        let file_size = std::fs::metadata(
            rp.traces_dir.join("2026-05-22").join("sessX.jsonl"),
        )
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
            recall_paths: &RecallAgentPaths::from_data_dir(std::path::Path::new("/nope")),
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

    // 12
    #[tokio::test]
    async fn spawn_trigger_loop_compiles_and_aborts() {
        let (_t, cp, rp) = setup();
        let provider = Arc::new(OllamaChatProvider::new(
            "http://127.0.0.1:11434",
            "test-model",
            30,
        ));
        let model = Arc::new(RwLock::new("test-model".to_string()));
        let handle = spawn_trigger_loop(cp, rp, provider, model, "0.1.0".to_string());
        // Don't wait for the 60s tick — just verify we can abort the task.
        handle.abort();
        // Awaiting an aborted handle returns Err(JoinError::Cancelled).
        let res = handle.await;
        assert!(res.is_err(), "aborted task should yield JoinError");
    }
}
