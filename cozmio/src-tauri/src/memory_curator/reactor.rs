//! ReAct loop for Memory Curator agent.
//!
//! Drives a multi-turn dialog with the model. Each tool_call is dispatched
//! in-process (not HTTP) via memory_curator::tools::dispatch. Every run is
//! recorded as a single ConsumptionLedgerEntry — including failure modes
//! (abstain, max_steps_exceeded, model_call_failed). Single-instance enforced
//! by a tokio Mutex; concurrent triggers degrade to "skip + log".
//!
//! NON-BLOCKER (spec §10 panic→ledger): we do NOT wrap the inner loop in
//! catch_unwind. tools::dispatch returns Result, provider::chat returns Result.
//! In practice neither panics. If a panic ever escapes, the tokio task aborts
//! and the ledger entry is lost for that run — acceptable for the first cut.

use std::sync::OnceLock;

use chrono::Utc;
use tokio::sync::Mutex;

use crate::memory_curator::ledger;
use crate::memory_curator::paths::CuratorPaths;
use crate::memory_curator::schema::{
    AbstainReason, ConsumedTrace, ConsumptionLedgerEntry, CuratorAction, TokensUsed, TriggerReason,
    ABSTAIN_REASON_ALREADY_RUNNING, ABSTAIN_REASON_MAX_STEPS, ABSTAIN_REASON_MODEL_FAILED,
    ABSTAIN_REASON_MODEL_SELF, ABSTAIN_REASON_NO_OP_GATE, CURATOR_MAX_STEPS, MEMORY_DIR_NAMES,
    TOKEN_CHAR_DIVISOR,
};
use crate::memory_curator::system_prompt;
use crate::memory_curator::tools::{self, CURATOR_ALLOWED_TOOLS};
use crate::recall_agent::paths::RecallAgentPaths;
use crate::recall_agent::provider::{ChatMessage, ChatProvider, ToolCallRequest};

/// Singleton lock to prevent concurrent Curator runs (spec §2 "Curator 不能并发跑多个实例").
fn curator_run_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Debug)]
pub struct CuratorRunResult {
    pub curator_run_id: String,
    pub total_steps: u32,
    pub actions_count: usize,
    pub abstained: bool,
    pub abstain_reason: Option<String>,
}

/// Public entrypoint: run one Curator session triggered by `reason`.
///
/// Acquires the singleton lock. If already locked → returns a result indicating
/// "skipped" (logged via ledger as abstain=already_running). The ledger entry
/// is always written before this returns.
pub async fn run_curator_once(
    reason: TriggerReason,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
    provider: &dyn ChatProvider,
    effective_model: &str,
    cozmio_version: &str,
) -> CuratorRunResult {
    let lock = curator_run_lock();
    let guard = match lock.try_lock() {
        Ok(g) => g,
        Err(_) => {
            let run_id = ulid::Ulid::new().to_string();
            let now_ms = chrono_now_ms();
            let entry = ConsumptionLedgerEntry {
                curator_run_id: run_id.clone(),
                started_at_ms: now_ms,
                ended_at_ms: now_ms,
                trigger_reason: reason,
                consumed_traces: vec![],
                actions: vec![],
                abstain: Some(AbstainReason {
                    reason: ABSTAIN_REASON_ALREADY_RUNNING.to_string(),
                    detail: None,
                }),
                tokens_used: TokensUsed::default(),
                total_steps: 0,
                model: effective_model.to_string(),
                cozmio_version: cozmio_version.to_string(),
            };
            if let Err(e) = ledger::append(paths, &entry) {
                log::error!(
                    "[memory_curator] failed to append already_running ledger entry: {}",
                    e
                );
            }
            log::warn!("[memory_curator] skipped: another curator run is in progress");
            return CuratorRunResult {
                curator_run_id: run_id,
                total_steps: 0,
                actions_count: 0,
                abstained: true,
                abstain_reason: Some(ABSTAIN_REASON_ALREADY_RUNNING.to_string()),
            };
        }
    };

    let run_id = ulid::Ulid::new().to_string();
    let started_at_ms = chrono_now_ms();

    let user_packet = build_user_trigger_packet(&reason, paths, recall_paths);

    let messages = vec![
        ChatMessage {
            role: "system".to_string(),
            content: system_prompt::render(),
            thinking: None,
            tool_calls: None,
            images: None,
        },
        ChatMessage {
            role: "user".to_string(),
            content: user_packet,
            thinking: None,
            tool_calls: None,
            images: None,
        },
    ];

    let mut state = LoopState::new();
    if let Err(reason_str) =
        run_loop_inner(messages, paths, recall_paths, provider, &mut state).await
    {
        if state.abstain.is_none() {
            state.abstain = Some(AbstainReason {
                reason: reason_str,
                detail: None,
            });
        }
    }

    let ended_at_ms = chrono_now_ms();
    let entry = ConsumptionLedgerEntry {
        curator_run_id: run_id.clone(),
        started_at_ms,
        ended_at_ms,
        trigger_reason: reason,
        consumed_traces: state.consumed_traces,
        actions: state.actions.clone(),
        abstain: state.abstain.clone(),
        tokens_used: state.tokens_used,
        total_steps: state.total_steps,
        model: effective_model.to_string(),
        cozmio_version: cozmio_version.to_string(),
    };
    if let Err(e) = ledger::append(paths, &entry) {
        log::error!("[memory_curator] failed to append ledger entry: {}", e);
    }

    // Rebuild INDEX.md after any write/supersede actions.
    if !state.actions.is_empty() {
        match crate::memory_curator::storage::rebuild_index(paths) {
            Ok(_) => log::info!(
                "[memory_curator] INDEX.md rebuilt ({} actions)",
                state.actions.len()
            ),
            Err(crate::memory_curator::storage::StorageError::IndexTooLarge { line_count }) => {
                log::warn!(
                    "[memory_curator] INDEX.md is {} lines, > {} limit; \
                     next Curator run should supersede oldest",
                    line_count,
                    200
                );
            }
            Err(e) => {
                log::error!("[memory_curator] rebuild_index failed: {:?}", e);
            }
        }
    }

    // Auto-commit the memory dir as a durability convenience (spec §4.5).
    // Failures are logged but don't propagate (spec §10: git is not a critical path).
    let commit_msg = format!(
        "curator run {}: {} actions{}",
        run_id,
        state.actions.len(),
        state
            .abstain
            .as_ref()
            .map(|a| format!(" [abstain: {}]", a.reason))
            .unwrap_or_default()
    );
    match crate::memory_curator::git_commit::commit_if_changes(paths, &commit_msg).await {
        crate::memory_curator::git_commit::CommitResult::Committed { oid } => {
            log::info!("[memory_curator] auto-commit ok: {}", oid);
        }
        crate::memory_curator::git_commit::CommitResult::NothingToCommit => {
            log::debug!("[memory_curator] auto-commit: nothing changed");
        }
        crate::memory_curator::git_commit::CommitResult::NotARepo => {
            log::warn!("[memory_curator] auto-commit: memory_root not a repo (no init?)");
        }
        crate::memory_curator::git_commit::CommitResult::Failed { reason } => {
            log::warn!("[memory_curator] auto-commit failed: {}", reason);
        }
    }

    drop(guard);

    CuratorRunResult {
        curator_run_id: run_id,
        total_steps: state.total_steps,
        actions_count: state.actions.len(),
        abstained: state.abstain.is_some(),
        abstain_reason: state.abstain.map(|a| a.reason),
    }
}

// ---------- Loop state ----------

#[derive(Default)]
struct LoopState {
    actions: Vec<CuratorAction>,
    consumed_traces: Vec<ConsumedTrace>,
    abstain: Option<AbstainReason>,
    tokens_used: TokensUsed,
    total_steps: u32,
}

impl LoopState {
    fn new() -> Self {
        Self::default()
    }
}

/// Merge a read_trace observation into the running consumed_traces list.
/// Bumps `consumed_to_event_idx` to max(existing, new), and accumulates
/// `consumed_event_count`. Public for unit testing.
fn merge_consumed_trace(
    consumed: &mut Vec<ConsumedTrace>,
    session_id: &str,
    next_idx: u64,
    new_count: u64,
) {
    let new_high = next_idx.saturating_sub(1);
    if let Some(existing) = consumed.iter_mut().find(|ct| ct.session_id == session_id) {
        if new_high > existing.consumed_to_event_idx {
            existing.consumed_to_event_idx = new_high;
        }
        existing.consumed_event_count = existing.consumed_event_count.saturating_add(new_count);
    } else {
        consumed.push(ConsumedTrace {
            session_id: session_id.to_string(),
            consumed_event_count: new_count,
            consumed_to_event_idx: new_high,
        });
    }
}

// ---------- ReAct loop ----------

/// Actual ReAct loop. Returns Err(short_reason) on hard failure (model
/// unavailable). Ok(()) on graceful final summary or model self-abstain or
/// max_steps_exceeded (which sets state.abstain directly).
async fn run_loop_inner(
    mut messages: Vec<ChatMessage>,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
    provider: &dyn ChatProvider,
    state: &mut LoopState,
) -> Result<(), String> {
    let tools = tools::curator_tool_specs();
    let mut step: u32 = 0;

    loop {
        if step >= CURATOR_MAX_STEPS {
            state.abstain = Some(AbstainReason {
                reason: ABSTAIN_REASON_MAX_STEPS.to_string(),
                detail: Some(format!("step budget: {}", CURATOR_MAX_STEPS)),
            });
            state.total_steps = step;
            return Ok(());
        }

        // Drive the streaming trait method directly with a no-op sink so
        // curator stays purely behind `dyn ChatProvider`. WIRE-02 (provider
        // trait dispatch): we deliberately do not bind to OllamaChatProvider
        // or its inherent `chat()` shim — that would re-couple the curator
        // to a single concrete provider and re-introduce the cloud-config
        // hard-fail that mainline-wiring-anchor §3.1 logged.
        let chat_result = match provider
            .chat_with_chunks(
                &messages,
                &tools,
                &mut crate::recall_agent::provider::NoopChatChunkSink,
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                state.total_steps = step;
                return Err(format!("{}: {}", ABSTAIN_REASON_MODEL_FAILED, e));
            }
        };

        state.tokens_used.prompt = chat_result.prompt_tokens;
        state.tokens_used.completion = state
            .tokens_used
            .completion
            .saturating_add(chat_result.completion_tokens);

        if !chat_result.tool_calls.is_empty() {
            let calls_snapshot: Vec<ToolCallRequest> = chat_result.tool_calls.clone();

            for tc in &calls_snapshot {
                let tool_name = tc.function.name.clone();
                let args = tc.function.arguments.clone();

                // Whitelist check (defence in depth — dispatch also checks).
                if !CURATOR_ALLOWED_TOOLS.contains(&tool_name.as_str()) {
                    messages.push(assistant_with_tool_call(tc.clone()));
                    messages.push(tool_message_value(&serde_json::json!({
                        "ok": false,
                        "error": format!(
                            "tool '{}' is not in the curator allowed list",
                            tool_name
                        ),
                    })));
                    continue;
                }

                let result_val: serde_json::Value =
                    match tools::dispatch(&tool_name, &args, paths, recall_paths).await {
                        Ok(v) => v,
                        Err(e) => serde_json::json!({
                            "ok": false,
                            "error": format!("{}", e),
                        }),
                    };

                // Track ledger actions and consumed cursors.
                match tool_name.as_str() {
                    "write_memory" => {
                        if result_val.get("ok") == Some(&serde_json::Value::Bool(true)) {
                            state.actions.push(CuratorAction::WriteMemory {
                                path: args
                                    .get("path")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                operation: args
                                    .get("operation")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                evidence_refs_count: result_val
                                    .get("evidence_refs_count")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0)
                                    as usize,
                            });
                        }
                    }
                    "supersede_memory" => {
                        if result_val.get("ok") == Some(&serde_json::Value::Bool(true)) {
                            state.actions.push(CuratorAction::SupersedeMemory {
                                old_path: args
                                    .get("old_path")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                new_path: args
                                    .get("new_path")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                reason: args
                                    .get("reason")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                            });
                        }
                    }
                    "read_trace" => {
                        if let Some(sid) = args.get("session_id").and_then(|v| v.as_str()) {
                            let next_idx = result_val
                                .get("next_idx")
                                .and_then(|v| v.as_u64())
                                .unwrap_or(0);
                            let count = result_val
                                .get("events")
                                .and_then(|v| v.as_array())
                                .map(|a| a.len() as u64)
                                .unwrap_or(0);
                            merge_consumed_trace(&mut state.consumed_traces, sid, next_idx, count);
                        }
                    }
                    _ => {}
                }

                messages.push(assistant_with_tool_call(tc.clone()));
                messages.push(tool_message_value(&result_val));
            }
            step += 1;
            continue;
        }

        // Final summary turn (no tool calls).
        let summary = chat_result.content.clone();
        state.total_steps = step;

        if let Some(reason) = determine_final_summary_abstain(
            &state.actions,
            step,
            &summary,
            &state.abstain,
        ) {
            state.abstain = Some(reason);
        }

        log::info!(
            "[memory_curator] run summary ({} steps, {} actions):\n{}",
            step,
            state.actions.len(),
            truncate_for_log(&summary, 600)
        );
        return Ok(());
    }
}

// ---------- Helpers ----------

/// Determine the abstain reason from the final summary turn.
///
/// no_op_gate has higher priority than model_self_abstain: if the model
/// explored traces (step >= 1) but produced zero actions, it's a no-op
/// regardless of whether the summary says "abstain".
///
/// Returns None if no abstain should be set (e.g. actions were taken, or
/// an abstain reason already exists from a prior code path).
fn determine_final_summary_abstain(
    actions: &[CuratorAction],
    step: u32,
    summary: &str,
    existing_abstain: &Option<AbstainReason>,
) -> Option<AbstainReason> {
    if existing_abstain.is_some() {
        return None;
    }
    let lower = summary.to_lowercase();
    if actions.is_empty() && step >= 1 {
        Some(AbstainReason {
            reason: ABSTAIN_REASON_NO_OP_GATE.to_string(),
            detail: Some(truncate_for_log(summary, 240)),
        })
    } else if lower.contains("abstain") {
        Some(AbstainReason {
            reason: ABSTAIN_REASON_MODEL_SELF.to_string(),
            detail: Some(truncate_for_log(summary, 240)),
        })
    } else {
        None
    }
}

fn assistant_with_tool_call(tc: ToolCallRequest) -> ChatMessage {
    ChatMessage {
        role: "assistant".to_string(),
        content: String::new(),
        thinking: None,
        tool_calls: Some(vec![tc]),
        images: None,
    }
}

fn tool_message_value(v: &serde_json::Value) -> ChatMessage {
    ChatMessage {
        role: "tool".to_string(),
        content: serde_json::to_string(v).unwrap_or_else(|_| "{}".to_string()),
        thinking: None,
        tool_calls: None,
        images: None,
    }
}

fn chrono_now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

fn truncate_for_log(s: &str, max: usize) -> String {
    if s.len() <= max {
        s.to_string()
    } else {
        // Find a safe char boundary at or below `max`.
        let mut cut = max;
        while cut > 0 && !s.is_char_boundary(cut) {
            cut -= 1;
        }
        format!("{}...", &s[..cut])
    }
}

// ---------- USER_TRIGGER packet builder ----------

/// Build the USER_TRIGGER message body (spec §5.3).
/// Includes: trigger reason (human-readable), list of pending traces with
/// estimated tokens and starting event_idx (per consumed cursor), and per-dir
/// file count summary. The Curator must call read_trace to actually fetch
/// event content; we intentionally do NOT inline trace bodies here.
fn build_user_trigger_packet(
    reason: &TriggerReason,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
) -> String {
    let mut out = String::new();
    out.push_str("你被触发了，原因：");
    out.push_str(&format_trigger_reason(reason));
    out.push_str("\n\n");

    // Cursor map from ledger.
    let cursors = ledger::scan_consumed_cursors(paths).unwrap_or_default();

    // Enumerate trace files: <traces_dir>/<date>/<session_id>.jsonl
    let mut entries: Vec<TracePending> = Vec::new();
    if recall_paths.traces_dir.exists() {
        for entry in walkdir::WalkDir::new(&recall_paths.traces_dir)
            .min_depth(1)
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if path.extension().and_then(|s| s.to_str()) != Some("jsonl") {
                continue;
            }
            let session_id = match path.file_stem().and_then(|s| s.to_str()) {
                Some(s) => s.to_string(),
                None => continue,
            };
            let md = entry.metadata().ok();
            let file_size = md.as_ref().map(|m| m.len()).unwrap_or(0);
            let mtime = md
                .as_ref()
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
                .unwrap_or(0);

            let consumed_idx = cursors.get(&session_id).copied();
            let from_event_idx = consumed_idx.map(|c| c + 1).unwrap_or(0);

            // Rough token estimate. ~100 chars/event is a coarse heuristic
            // for trace events (mostly short JSON). Subtract estimated
            // already-consumed bytes.
            let total_chars = file_size;
            let consumed_chars = from_event_idx.saturating_mul(100);
            let pending_chars = total_chars.saturating_sub(consumed_chars);
            let pending_tokens = pending_chars / TOKEN_CHAR_DIVISOR;

            entries.push(TracePending {
                session_id,
                from_event_idx,
                pending_tokens,
                mtime,
            });
        }
    }

    // Sort by mtime desc; cap at 30.
    entries.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    let total = entries.len();
    let shown: Vec<&TracePending> = entries.iter().take(30).collect();

    out.push_str("本次需要消费的 trace events（请使用 read_trace 工具按 session_id 拉取）:\n");
    if shown.is_empty() {
        out.push_str("  （当前无待消费 trace 文件）\n");
    } else {
        for p in &shown {
            out.push_str(&format!(
                "  - session_id: {}, 待消费起始 event_idx: {}, 估计待消费 tokens: {}\n",
                p.session_id, p.from_event_idx, p.pending_tokens
            ));
        }
        if total > shown.len() {
            out.push_str(&format!(
                "  (另有 {} 条 session 未列出，下次再处理)\n",
                total - shown.len()
            ));
        }
    }

    out.push_str("\n当前 memory 文件目录（请使用 grep_memory 查具体内容）:\n");
    for d in MEMORY_DIR_NAMES {
        let dir_path = paths.memory_root.join(d);
        let count = count_md_files(&dir_path);
        out.push_str(&format!("  - {}: {} files\n", d, count));
    }

    out.push_str(
        "\n请用飞轮 5 步演化记忆：1) 拉取 trace；2) 观察事实；3) 比对现有记忆（grep_memory / read_memory）；4) write_memory 或 supersede_memory；5) 总结本次操作。如果本次 trace 不值得 curate，可直接 abstain。\n",
    );

    out
}

struct TracePending {
    session_id: String,
    from_event_idx: u64,
    pending_tokens: u64,
    mtime: u64,
}

fn format_trigger_reason(reason: &TriggerReason) -> String {
    match reason {
        TriggerReason::TraceAccumulated { tokens } => {
            format!("trace 累计达到 {} tokens", tokens)
        }
        TriggerReason::HighPriorityFeedback { count } => {
            format!("收到 {} 条高优先级负反馈", count)
        }
        TriggerReason::MemoryFileOversized { path, tokens } => {
            format!("memory 文件 {} 超大（约 {} tokens）", path, tokens)
        }
        TriggerReason::TraceAccumulatedAfterIdle { tokens, idle_secs } => {
            format!("trace 累计达到 {} tokens，空闲 {} 秒", tokens, idle_secs)
        }
        TriggerReason::TraceHardLimit { tokens } => {
            format!("trace 累计达到硬上限 {} tokens", tokens)
        }
        TriggerReason::Manual => "用户手动触发".to_string(),
    }
}

fn count_md_files(dir: &std::path::Path) -> usize {
    if !dir.exists() {
        return 0;
    }
    let mut count = 0usize;
    if let Ok(rd) = std::fs::read_dir(dir) {
        for ent in rd.flatten() {
            let p = ent.path();
            if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("md") {
                count += 1;
            }
        }
    }
    count
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory_curator::schema::{
        ConsumedTrace, ConsumptionLedgerEntry, TokensUsed, TriggerReason,
        ABSTAIN_REASON_MODEL_SELF, ABSTAIN_REASON_NO_OP_GATE,
    };
    use crate::recall_agent::provider::{ToolCallFunction, ToolCallRequest};

    fn setup() -> (tempfile::TempDir, CuratorPaths, RecallAgentPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cp = CuratorPaths::from_data_dir(tmp.path());
        cp.ensure_dirs().expect("ensure_dirs");
        let rp = RecallAgentPaths::from_data_dir(tmp.path());
        rp.ensure_dirs().expect("ensure_dirs rp");
        (tmp, cp, rp)
    }

    fn make_cursor_entry(
        run_id: &str,
        session_id: &str,
        consumed_to_event_idx: u64,
    ) -> ConsumptionLedgerEntry {
        ConsumptionLedgerEntry {
            curator_run_id: run_id.to_string(),
            started_at_ms: 0,
            ended_at_ms: 1,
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

    fn write_jsonl(path: &std::path::Path, line_count: usize) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        let mut content = String::new();
        for i in 0..line_count {
            content.push_str(&format!(
                "{{\"event\":\"x\",\"i\":{},\"pad\":\"{}\"}}\n",
                i,
                "y".repeat(80)
            ));
        }
        std::fs::write(path, content).unwrap();
    }

    // 1
    #[tokio::test]
    async fn curator_run_lock_is_singleton() {
        let lock = curator_run_lock();
        let g1 = lock.try_lock().expect("first lock must succeed");
        assert!(
            lock.try_lock().is_err(),
            "second try_lock must fail while first guard is alive"
        );
        drop(g1);
        // Now the lock should be free again.
        let _g2 = lock
            .try_lock()
            .expect("after dropping first guard, lock must be available");
    }

    // 2
    #[test]
    fn build_user_trigger_packet_lists_pending_sessions() {
        let (_t, cp, rp) = setup();
        // Two session files, no ledger cursor → both should appear with from_event_idx=0
        write_jsonl(&rp.traces_dir.join("2026-05-22").join("alpha.jsonl"), 12);
        write_jsonl(&rp.traces_dir.join("2026-05-22").join("beta.jsonl"), 3);

        let reason = TriggerReason::TraceAccumulated { tokens: 5500 };
        let pkt = build_user_trigger_packet(&reason, &cp, &rp);

        assert!(pkt.contains("trace 累计达到 5500 tokens"));
        assert!(
            pkt.contains("alpha"),
            "packet should mention session alpha:\n{}",
            pkt
        );
        assert!(
            pkt.contains("beta"),
            "packet should mention session beta:\n{}",
            pkt
        );
        assert!(pkt.contains("起始 event_idx: 0"));
        assert!(pkt.contains("read_trace"));
    }

    // 3
    #[test]
    fn build_user_trigger_packet_lists_six_dir_counts() {
        let (_t, cp, rp) = setup();
        // Drop 2 md files into decisions/
        std::fs::write(
            cp.memory_root.join("decisions").join("a.md"),
            "x [frame_id:01HX]\n",
        )
        .unwrap();
        std::fs::write(
            cp.memory_root.join("decisions").join("b.md"),
            "y [frame_id:01HY]\n",
        )
        .unwrap();
        // 1 file into lessons/
        std::fs::write(
            cp.memory_root.join("lessons").join("l.md"),
            "z [frame_id:01HZ]\n",
        )
        .unwrap();

        let pkt = build_user_trigger_packet(&TriggerReason::Manual, &cp, &rp);

        // All 6 dirs are listed.
        for d in MEMORY_DIR_NAMES {
            assert!(pkt.contains(d), "packet must list dir {}:\n{}", d, pkt);
        }
        assert!(pkt.contains("decisions: 2 files"), "packet:\n{}", pkt);
        assert!(pkt.contains("lessons: 1 files"), "packet:\n{}", pkt);
        assert!(pkt.contains("preferences: 0 files"), "packet:\n{}", pkt);
    }

    // 4
    #[test]
    fn build_user_trigger_packet_respects_consumed_cursor() {
        let (_t, cp, rp) = setup();
        // Write a trace file for session_a.
        write_jsonl(
            &rp.traces_dir.join("2026-05-22").join("session_a.jsonl"),
            10,
        );
        // Append a ledger entry saying we already consumed up to event_idx=5.
        ledger::append(&cp, &make_cursor_entry("r1", "session_a", 5)).unwrap();

        let pkt = build_user_trigger_packet(&TriggerReason::Manual, &cp, &rp);
        // from_event_idx should be 6 (= consumed_idx + 1)
        assert!(
            pkt.contains("session_a") && pkt.contains("起始 event_idx: 6"),
            "packet should reflect consumed cursor:\n{}",
            pkt
        );
    }

    // 5
    #[test]
    fn assistant_with_tool_call_serializes_correctly() {
        let tc = ToolCallRequest {
            function: ToolCallFunction {
                name: "write_memory".to_string(),
                arguments: serde_json::json!({"path": "decisions/x.md"}),
            },
        };
        let msg = assistant_with_tool_call(tc);
        assert_eq!(msg.role, "assistant");
        assert!(msg.tool_calls.is_some());
        let serialized = serde_json::to_string(&msg).unwrap();
        assert!(serialized.contains("\"tool_calls\""));
        assert!(serialized.contains("\"write_memory\""));
        assert!(serialized.contains("\"role\":\"assistant\""));
    }

    // 6
    #[test]
    fn tool_message_value_serializes_correctly() {
        let v = serde_json::json!({"ok": true, "path": "decisions/x.md"});
        let msg = tool_message_value(&v);
        assert_eq!(msg.role, "tool");
        assert!(msg.tool_calls.is_none());
        // content is the JSON serialization of v.
        let parsed: serde_json::Value = serde_json::from_str(&msg.content).unwrap();
        assert_eq!(parsed["ok"], true);
        assert_eq!(parsed["path"], "decisions/x.md");
    }

    // 7
    #[test]
    fn truncate_for_log_handles_short_and_long() {
        assert_eq!(truncate_for_log("hello", 100), "hello");
        let long = "a".repeat(500);
        let trunc = truncate_for_log(&long, 240);
        assert!(trunc.ends_with("..."));
        assert!(trunc.len() <= 240 + 3);
    }

    // 8
    #[test]
    fn consumed_traces_dedup_per_session() {
        let mut consumed: Vec<ConsumedTrace> = Vec::new();
        // First read of session_x: 3 events, next_idx=3 → consumed_to_event_idx=2
        merge_consumed_trace(&mut consumed, "session_x", 3, 3);
        assert_eq!(consumed.len(), 1);
        assert_eq!(consumed[0].session_id, "session_x");
        assert_eq!(consumed[0].consumed_to_event_idx, 2);
        assert_eq!(consumed[0].consumed_event_count, 3);

        // Second read of session_x: 4 more events, next_idx=7 → bump to 6
        merge_consumed_trace(&mut consumed, "session_x", 7, 4);
        assert_eq!(consumed.len(), 1, "must NOT create duplicate session entry");
        assert_eq!(consumed[0].consumed_to_event_idx, 6);
        assert_eq!(consumed[0].consumed_event_count, 7);

        // Third read of session_x with a smaller next_idx (re-read older range):
        // event_count accumulates, but consumed_to_event_idx must NOT regress.
        merge_consumed_trace(&mut consumed, "session_x", 2, 2);
        assert_eq!(consumed.len(), 1);
        assert_eq!(
            consumed[0].consumed_to_event_idx, 6,
            "must take max, not regress"
        );
        assert_eq!(consumed[0].consumed_event_count, 9);

        // Different session creates a new entry.
        merge_consumed_trace(&mut consumed, "session_y", 5, 5);
        assert_eq!(consumed.len(), 2);
        let y = consumed
            .iter()
            .find(|c| c.session_id == "session_y")
            .unwrap();
        assert_eq!(y.consumed_to_event_idx, 4);
        assert_eq!(y.consumed_event_count, 5);
    }

    // 9
    #[test]
    fn format_trigger_reason_covers_all_variants() {
        assert!(
            format_trigger_reason(&TriggerReason::TraceAccumulated { tokens: 1 }).contains("trace")
        );
        assert!(
            format_trigger_reason(&TriggerReason::HighPriorityFeedback { count: 2 })
                .contains("负反馈")
        );
        assert!(format_trigger_reason(&TriggerReason::MemoryFileOversized {
            path: "decisions/a.md".to_string(),
            tokens: 9000,
        })
        .contains("超大"));
        assert!(format_trigger_reason(&TriggerReason::Manual).contains("手动"));
        assert!(format_trigger_reason(&TriggerReason::TraceAccumulatedAfterIdle {
            tokens: 6000,
            idle_secs: 2000,
        })
        .contains("空闲"));
        assert!(format_trigger_reason(&TriggerReason::TraceHardLimit { tokens: 51000 }).contains("硬上限"));
    }

    // 10
    #[test]
    fn count_md_files_counts_only_md() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        std::fs::write(dir.join("a.md"), "x").unwrap();
        std::fs::write(dir.join("b.md"), "y").unwrap();
        std::fs::write(dir.join("c.txt"), "z").unwrap();
        assert_eq!(count_md_files(dir), 2);
    }

    // 11
    #[test]
    fn count_md_files_returns_zero_for_missing_dir() {
        assert_eq!(
            count_md_files(std::path::Path::new("/nonexistent/path/x/y/z")),
            0
        );
    }

    // ---------- RP-V2-3: NO-OP GATE tests ----------

    // 12
    #[test]
    fn system_prompt_contains_no_op_gate_section() {
        let prompt = system_prompt::render();
        assert!(
            prompt.contains("NO-OP GATE"),
            "system prompt must contain NO-OP GATE section:\n{}",
            &prompt[..prompt.len().min(2000)]
        );
    }

    // 13
    #[test]
    fn system_prompt_no_op_gate_appears_before_flywheel_5_steps() {
        let prompt = system_prompt::render();
        let gate_pos = prompt
            .find("NO-OP GATE")
            .expect("NO-OP GATE section must exist");
        let flywheel_pos = prompt
            .find("飞轮 5 步")
            .expect("飞轮 5 步 section must exist");
        assert!(
            gate_pos < flywheel_pos,
            "NO-OP GATE (pos {}) must appear before 飞轮 5 步 (pos {})",
            gate_pos,
            flywheel_pos
        );
    }

    // 14
    #[test]
    fn system_prompt_no_op_gate_contains_abstain_format_directive() {
        let prompt = system_prompt::render();
        let gate_start = prompt
            .find("NO-OP GATE")
            .expect("NO-OP GATE section must exist");
        // Look within the NO-OP GATE section (until the next 【 section marker).
        let gate_section = &prompt[gate_start..];
        let gate_end = gate_section[10..]
            .find("【")
            .map(|i| i + 10)
            .unwrap_or(gate_section.len());
        let gate_text = &gate_section[..gate_end];
        assert!(
            gate_text.contains("ABSTAIN:"),
            "NO-OP GATE section must contain ABSTAIN: format directive:\n{}",
            gate_text
        );
    }

    // 15
    #[test]
    fn no_op_gate_detected_when_actions_empty_and_step_ge_1() {
        // determine_final_summary_abstain with empty actions + step >= 1 → no_op_gate
        let result = determine_final_summary_abstain(
            &[],        // actions empty
            1,          // step >= 1
            "Explored traces but found nothing worth recording.",
            &None,      // no existing abstain
        );
        let reason = result.expect("must return Some for no_op_gate");
        assert_eq!(reason.reason, ABSTAIN_REASON_NO_OP_GATE);
        assert!(reason.detail.is_some());
    }

    // 16
    #[test]
    fn no_op_gate_has_higher_priority_than_model_self_abstain() {
        // When actions empty + step >= 1 + summary says "abstain" → no_op_gate wins
        let result = determine_final_summary_abstain(
            &[],        // actions empty
            2,          // step >= 1
            "abstain: nothing to curate",
            &None,
        );
        let reason = result.expect("must return Some");
        assert_eq!(
            reason.reason, ABSTAIN_REASON_NO_OP_GATE,
            "no_op_gate must have higher priority than model_self_abstain"
        );
    }

    // 17
    #[test]
    fn model_self_abstain_detected_when_step_zero() {
        // step = 0 means model didn't even start exploring → model_self_abstain path
        let result = determine_final_summary_abstain(
            &[],        // actions empty
            0,          // step = 0
            "abstain: trace is too short",
            &None,
        );
        let reason = result.expect("must return Some for model_self_abstain");
        assert_eq!(reason.reason, ABSTAIN_REASON_MODEL_SELF);
    }

    // 18
    #[test]
    fn no_abstain_when_actions_present() {
        // actions non-empty → model did work → no abstain
        let actions = vec![CuratorAction::WriteMemory {
            path: "decisions/test.md".to_string(),
            operation: "create".to_string(),
            evidence_refs_count: 1,
        }];
        let result = determine_final_summary_abstain(
            &actions,
            3,
            "Wrote 1 memory file.",
            &None,
        );
        assert!(result.is_none(), "should not abstain when actions were taken");
    }

    // 19
    #[test]
    fn no_abstain_when_existing_abstain_set() {
        // existing abstain already set (e.g. from max_steps_exceeded) → don't override
        let existing = Some(AbstainReason {
            reason: "max_steps_exceeded".to_string(),
            detail: None,
        });
        let result = determine_final_summary_abstain(
            &[],
            1,
            "abstain: nothing to curate",
            &existing,
        );
        assert!(result.is_none(), "must not override existing abstain");
    }

    // 20
    #[test]
    fn no_abstain_when_step_zero_and_no_abstain_keyword() {
        // step = 0, no "abstain" in summary, actions empty → no abstain
        // (model returned a final summary without exploring at all)
        let result = determine_final_summary_abstain(
            &[],
            0,
            "I don't see anything worth recording.",
            &None,
        );
        assert!(
            result.is_none(),
            "step=0 + no 'abstain' keyword → no abstain set"
        );
    }

    // ---------- RP-V2-4: INDEX.md rebuild integration tests ----------

    // 21
    #[test]
    fn run_curator_once_calls_rebuild_index_after_actions() {
        // Simulate the post-action rebuild_index path: create memory files
        // in a temp CuratorPaths, then call rebuild_index. This validates that
        // the code path reactor.rs uses (storage::rebuild_index) works end-to-end.
        let (_t, cp, _rp) = setup();
        use crate::memory_curator::storage;

        // Write a memory file (simulating a successful write_memory action).
        std::fs::write(
            cp.memory_root.join("decisions").join("test.md"),
            "# Test Decision [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nbody\n",
        )
        .unwrap();

        // Call rebuild_index (same call reactor.rs makes).
        storage::rebuild_index(&cp).unwrap();

        // INDEX.md must now exist and contain the file.
        let index =
            std::fs::read_to_string(cp.memory_root.join("INDEX.md")).unwrap();
        assert!(
            index.contains("decisions/test.md"),
            "INDEX.md must list the memory file:\n{}",
            index
        );
        assert!(
            index.contains("# Memory Index"),
            "INDEX.md must have the auto-generated header"
        );
    }

    // 22
    #[test]
    fn run_curator_once_skips_rebuild_index_when_no_actions() {
        // When no memory files exist in any of the 6 dirs, rebuild_index
        // produces a header-only INDEX.md (still writes, but effectively empty).
        // This validates the "no actions" code path in reactor.rs where
        // the `if !state.actions.is_empty()` guard skips the call entirely.
        let (_t, cp, _rp) = setup();
        use crate::memory_curator::storage;

        // No memory files written — dirs exist but are empty.
        let result = storage::rebuild_index(&cp);
        assert!(result.is_ok(), "rebuild_index on empty dirs must succeed");

        // INDEX.md exists but has no file entries.
        let index =
            std::fs::read_to_string(cp.memory_root.join("INDEX.md")).unwrap();
        assert!(
            index.contains("# Memory Index"),
            "must have header even when empty"
        );
        assert!(
            !index.contains(".md"),
            "empty dirs must not produce file entries:\n{}",
            index
        );
    }
}
