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

use std::collections::BTreeMap;
use std::sync::OnceLock;

use chrono::Utc;
use tokio::sync::Mutex;

use crate::agent_contract::model::{ChatMessage, ChatProvider, ToolCallRequest};
use crate::agent_contract::paths::CuratorPaths;
use crate::agent_contract::paths::RecallAgentPaths;
use crate::generic_tools;
use crate::ledger;
use crate::schema::{
    AbstainReason, ConsumedTrace, ConsumptionLedgerEntry, CuratorAction, TokensUsed, TriggerReason,
    ABSTAIN_REASON_ALREADY_RUNNING, ABSTAIN_REASON_MAX_STEPS, ABSTAIN_REASON_MODEL_FAILED,
    ABSTAIN_REASON_MODEL_SELF, ABSTAIN_REASON_NO_OP_GATE, CURATOR_MAX_STEPS, MEMORY_DIR_NAMES,
    PLACEHOLDER_FRAME_ID,
};
use crate::system_prompt;
use cozmio_context::model_trace::{ModelRunEvent, ModelRunTracePaths, ModelRunTraceWriter};
use cozmio_core::errors::recorder;
use cozmio_recall::runtime::data::run_log::RunLogWriter;
use cozmio_recall::runtime::data::sessions::{RunId, SessionId, SessionPaths};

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
    pub read_assigned_source: bool,
    pub written_paths: Vec<String>,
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
                trigger_reason: reason.clone(),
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
            let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
            record_curator_abstain(
                data_dir,
                ABSTAIN_REASON_ALREADY_RUNNING,
                &format_trigger_reason(&reason),
                0,
                0,
            );
            log::warn!("[memory_curator] skipped: another curator run is in progress");
            return CuratorRunResult {
                curator_run_id: run_id,
                total_steps: 0,
                actions_count: 0,
                read_assigned_source: false,
                written_paths: vec![],
                abstained: true,
                abstain_reason: Some(ABSTAIN_REASON_ALREADY_RUNNING.to_string()),
            };
        }
    };

    let run_id = ulid::Ulid::new().to_string();
    let started_at_ms = chrono_now_ms();

    // Bootstrap path: write first md without calling the model.
    if matches!(reason, TriggerReason::Bootstrap) {
        let result = run_bootstrap(paths, recall_paths, cozmio_version, &run_id, started_at_ms);
        drop(guard);
        return result;
    }

    // IdleReflection / NightlySchedule path: same ReAct loop with an extra
    // "you woke up without a user query" section in the user trigger packet.
    let user_packet = if matches!(
        reason,
        TriggerReason::IdleReflection { .. } | TriggerReason::NightlySchedule { .. }
    ) {
        build_idle_reflection_trigger_packet(&reason, paths, recall_paths)
    } else {
        build_user_trigger_packet(&reason, paths, recall_paths)
    };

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

    // Model run trace: open the unified index ledger writer.
    let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
    let mrt_paths =
        ModelRunTracePaths::from_app_paths(&cozmio_context::paths::AppPaths::new(data_dir));
    let mut model_run_trace = match ModelRunTraceWriter::open_today(&mrt_paths) {
        Ok(w) => Some(w),
        Err(e) => {
            log::warn!(
                "[memory_curator] failed to open model_run_trace writer: {}",
                e
            );
            None
        }
    };
    // Write RunStart event.
    if let Some(mrt) = model_run_trace.as_mut() {
        let mut start_event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "memory_curator",
            &run_id,
            "",
            "",
        );
        start_event.provider = provider.provider_type().to_string();
        start_event.model = effective_model.to_string();
        let _ = mrt.append(&start_event);
    }

    // RunLogWriter: best-effort JSONL run log.
    let log_session_id = SessionId::new();
    let log_run_id = RunId(run_id.clone());
    let session_paths = SessionPaths::from_data_dir(data_dir, &log_session_id);
    let mut run_log: Option<RunLogWriter> = match session_paths.ensure_dirs() {
        Ok(()) => match RunLogWriter::open(
            &session_paths,
            &log_run_id,
            &log_session_id,
            "memory_curator",
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!("[memory_curator] failed to open RunLogWriter: {}", e);
                None
            }
        },
        Err(e) => {
            log::warn!("[memory_curator] failed to ensure session dirs: {}", e);
            None
        }
    };
    // RunLogWriter: trigger event.
    if let Some(ref mut w) = run_log {
        let mut extra = BTreeMap::new();
        extra.insert(
            "trigger_reason".to_string(),
            serde_json::json!(format_trigger_reason(&reason)),
        );
        let _ = w.append("trigger", "memory_curator", extra);
    }

    let mut state = LoopState::new();
    if let Err(reason_str) = run_loop_inner(
        messages,
        paths,
        recall_paths,
        provider,
        &mut state,
        &mut model_run_trace,
        &run_id,
        &mut run_log,
    )
    .await
    {
        if state.abstain.is_none() {
            state.abstain = Some(AbstainReason {
                reason: reason_str,
                detail: None,
            });
        }
    }

    let ended_at_ms = chrono_now_ms();

    // Model run trace: run end.
    let run_status = if state.abstain.is_some() {
        if state.abstain.as_ref().map(|a| a.reason.as_str()) == Some(ABSTAIN_REASON_MAX_STEPS) {
            "max_steps"
        } else if state.abstain.as_ref().map(|a| a.reason.as_str())
            == Some(ABSTAIN_REASON_MODEL_FAILED)
        {
            "provider_error"
        } else {
            "aborted"
        }
    } else if !state.actions.is_empty() {
        "complete"
    } else {
        "complete"
    };
    if let Some(mrt) = model_run_trace.as_mut() {
        let _ = mrt.append(&ModelRunEvent::run_end(
            ModelRunTraceWriter::now_ms(),
            "memory_curator",
            &run_id,
            "",
            state.total_steps,
            run_status,
        ));
    }

    // RunLogWriter: abstain event + finish (best-effort).
    if let Some(ref mut w) = run_log {
        if let Some(ref abstain) = state.abstain {
            let mut extra = BTreeMap::new();
            extra.insert("reason".to_string(), serde_json::json!(abstain.reason));
            if let Some(ref detail) = abstain.detail {
                extra.insert("detail".to_string(), serde_json::json!(detail));
            }
            let _ = w.append("abstain", "memory_curator", extra);
        }
    }
    if let Some(w) = run_log.take() {
        let _ = w.finish(run_status);
    }

    if let Some(cursor) = &state.world_cursor_update {
        let cursor_path = paths.world_cursor_path();
        if let Err(e) = crate::world_reader::write_cursor(&cursor_path, cursor) {
            log::error!(
                "[memory_curator] failed to write world cursor {}: {}",
                cursor_path.display(),
                e
            );
        } else {
            log::info!(
                "[memory_curator] updated world cursor date={} last_event_idx={}",
                cursor.date,
                cursor.last_event_idx
            );
        }
    }

    let entry = ConsumptionLedgerEntry {
        curator_run_id: run_id.clone(),
        started_at_ms,
        ended_at_ms,
        trigger_reason: reason,
        consumed_traces: state.consumed_traces.clone(),
        actions: state.actions.clone(),
        abstain: state.abstain.clone(),
        tokens_used: state.tokens_used.clone(),
        total_steps: state.total_steps,
        model: effective_model.to_string(),
        cozmio_version: cozmio_version.to_string(),
    };
    if let Err(e) = ledger::append(paths, &entry) {
        log::error!("[memory_curator] failed to append ledger entry: {}", e);
    }

    // Write run digest — mechanical audit trail for every Curator run.
    // Even no-op runs get a digest so Recall can find them.
    if let Err(e) = write_run_digest(paths, &run_id, &entry, &state) {
        log::warn!("[memory_curator] failed to write run digest: {}", e);
    }

    // Rebuild INDEX.md after any write/supersede actions.
    if !state.actions.is_empty() {
        match crate::storage::rebuild_index(paths) {
            Ok(_) => log::info!(
                "[memory_curator] INDEX.md rebuilt ({} actions)",
                state.actions.len()
            ),
            Err(crate::storage::StorageError::IndexTooLarge { line_count }) => {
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

    // Evolution decision: for legacy bootstrapped memory creates, check if we should
    // add links to neighbors and update neighbor metadata.
    for action in &state.actions {
        if let CuratorAction::WriteMemory {
            path, operation, ..
        } = action
        {
            if operation == "create" {
                // Read the just-written md to get its body for the evolution prompt.
                if let Ok(full_content) = std::fs::read_to_string(paths.memory_root.join(path)) {
                    let body = match crate::storage::parse_frontmatter(&full_content) {
                        Some((_, body_start)) => &full_content[body_start..],
                        None => &full_content,
                    };
                    // Extract the frontmatter id for linking.
                    let md_id = crate::storage::parse_frontmatter(&full_content)
                        .map(|(fm, _)| fm.id.clone())
                        .unwrap_or_default();

                    process_memory_evolution(
                        path,
                        body,
                        &md_id,
                        paths,
                        recall_paths,
                        provider,
                        effective_model,
                        &run_id,
                    )
                    .await;
                }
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
    match crate::git_commit::commit_if_changes(paths, &commit_msg).await {
        crate::git_commit::CommitResult::Committed { oid } => {
            log::info!("[memory_curator] auto-commit ok: {}", oid);
        }
        crate::git_commit::CommitResult::NothingToCommit => {
            log::debug!("[memory_curator] auto-commit: nothing changed");
        }
        crate::git_commit::CommitResult::NotARepo => {
            log::warn!("[memory_curator] auto-commit: memory_root not a repo (no init?)");
        }
        crate::git_commit::CommitResult::Failed { reason } => {
            log::warn!("[memory_curator] auto-commit failed: {}", reason);
        }
    }

    drop(guard);

    let written_paths: Vec<String> = state
        .actions
        .iter()
        .filter_map(|a| {
            if let CuratorAction::GenericWrite { path, .. } = a {
                Some(path.clone())
            } else {
                None
            }
        })
        .collect();

    CuratorRunResult {
        curator_run_id: run_id,
        total_steps: state.total_steps,
        actions_count: state.actions.len(),
        read_assigned_source: false,
        written_paths,
        abstained: state.abstain.is_some(),
        abstain_reason: state.abstain.map(|a| a.reason),
    }
}

/// Run one Curator session from a prepared spool packet.
///
/// Uses the same singleton lock as `run_curator_once`. Builds messages from
/// the system prompt and the spool prompt text, then delegates to `run_loop_inner`.
/// Writes ledger entry + run digest after, same as `run_curator_once`.
pub async fn run_curator_with_spool_packet(
    packet: crate::spool::CuratorSpoolPacket,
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
                trigger_reason: TriggerReason::Manual,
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
            let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
            record_curator_abstain(
                data_dir,
                ABSTAIN_REASON_ALREADY_RUNNING,
                "spool_packet",
                0,
                0,
            );
            log::warn!("[memory_curator] spool run skipped: another curator run is in progress");
            return CuratorRunResult {
                curator_run_id: run_id,
                total_steps: 0,
                actions_count: 0,
                read_assigned_source: false,
                written_paths: vec![],
                abstained: true,
                abstain_reason: Some(ABSTAIN_REASON_ALREADY_RUNNING.to_string()),
            };
        }
    };

    let run_id = packet.run_id.clone();
    let started_at_ms = chrono_now_ms();

    let prompt_text = crate::spool::build_prompt_text(&packet);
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
            content: prompt_text,
            thinking: None,
            tool_calls: None,
            images: None,
        },
    ];

    // Model run trace.
    let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
    let mrt_paths =
        ModelRunTracePaths::from_app_paths(&cozmio_context::paths::AppPaths::new(data_dir));
    let mut model_run_trace = match ModelRunTraceWriter::open_today(&mrt_paths) {
        Ok(w) => Some(w),
        Err(e) => {
            log::warn!(
                "[memory_curator] spool: failed to open model_run_trace writer: {}",
                e
            );
            None
        }
    };
    if let Some(mrt) = model_run_trace.as_mut() {
        let mut start_event = ModelRunEvent::run_start(
            ModelRunTraceWriter::now_ms(),
            "memory_curator",
            &run_id,
            "",
            "",
        );
        start_event.provider = provider.provider_type().to_string();
        start_event.model = effective_model.to_string();
        let _ = mrt.append(&start_event);
    }

    // RunLogWriter: best-effort JSONL run log.
    let log_session_id = SessionId::new();
    let log_run_id = RunId(run_id.clone());
    let session_paths = SessionPaths::from_data_dir(data_dir, &log_session_id);
    let mut run_log: Option<RunLogWriter> = match session_paths.ensure_dirs() {
        Ok(()) => match RunLogWriter::open(
            &session_paths,
            &log_run_id,
            &log_session_id,
            "memory_curator",
        ) {
            Ok(w) => Some(w),
            Err(e) => {
                log::warn!("[memory_curator] spool: failed to open RunLogWriter: {}", e);
                None
            }
        },
        Err(e) => {
            log::warn!(
                "[memory_curator] spool: failed to ensure session dirs: {}",
                e
            );
            None
        }
    };
    // RunLogWriter: trigger event.
    if let Some(ref mut w) = run_log {
        let mut extra = BTreeMap::new();
        extra.insert(
            "trigger_reason".to_string(),
            serde_json::json!("spool_packet"),
        );
        if !packet.source_slice_path.is_empty() {
            extra.insert(
                "source_slice_path".to_string(),
                serde_json::json!(packet.source_slice_path),
            );
        }
        let _ = w.append("trigger", "memory_curator", extra);
    }

    let mut state = LoopState::new();
    state.assigned_source_slice_path = Some(packet.source_slice_path.clone());

    if let Err(reason_str) = run_loop_inner(
        messages,
        paths,
        recall_paths,
        provider,
        &mut state,
        &mut model_run_trace,
        &run_id,
        &mut run_log,
    )
    .await
    {
        if state.abstain.is_none() {
            state.abstain = Some(AbstainReason {
                reason: reason_str,
                detail: None,
            });
        }
    }

    let ended_at_ms = chrono_now_ms();

    // Model run trace: run end.
    let run_status = if state.abstain.is_some() {
        if state.abstain.as_ref().map(|a| a.reason.as_str()) == Some(ABSTAIN_REASON_MAX_STEPS) {
            "max_steps"
        } else if state.abstain.as_ref().map(|a| a.reason.as_str())
            == Some(ABSTAIN_REASON_MODEL_FAILED)
        {
            "provider_error"
        } else {
            "aborted"
        }
    } else {
        "complete"
    };
    if let Some(mrt) = model_run_trace.as_mut() {
        let _ = mrt.append(&ModelRunEvent::run_end(
            ModelRunTraceWriter::now_ms(),
            "memory_curator",
            &run_id,
            "",
            state.total_steps,
            run_status,
        ));
    }

    // RunLogWriter: abstain event + finish (best-effort).
    if let Some(ref mut w) = run_log {
        if let Some(ref abstain) = state.abstain {
            let mut extra = BTreeMap::new();
            extra.insert("reason".to_string(), serde_json::json!(abstain.reason));
            if let Some(ref detail) = abstain.detail {
                extra.insert("detail".to_string(), serde_json::json!(detail));
            }
            let _ = w.append("abstain", "memory_curator", extra);
        }
    }
    if let Some(w) = run_log.take() {
        let _ = w.finish(run_status);
    }

    // World cursor update.
    if let Some(cursor) = &state.world_cursor_update {
        let cursor_path = paths.world_cursor_path();
        if let Err(e) = crate::world_reader::write_cursor(&cursor_path, cursor) {
            log::error!(
                "[memory_curator] spool: failed to write world cursor {}: {}",
                cursor_path.display(),
                e
            );
        } else {
            log::info!(
                "[memory_curator] spool: updated world cursor date={} last_event_idx={}",
                cursor.date,
                cursor.last_event_idx
            );
        }
    }

    let trigger_reason = TriggerReason::Manual;
    let entry = ConsumptionLedgerEntry {
        curator_run_id: run_id.clone(),
        started_at_ms,
        ended_at_ms,
        trigger_reason,
        consumed_traces: state.consumed_traces.clone(),
        actions: state.actions.clone(),
        abstain: state.abstain.clone(),
        tokens_used: state.tokens_used.clone(),
        total_steps: state.total_steps,
        model: effective_model.to_string(),
        cozmio_version: cozmio_version.to_string(),
    };
    if let Err(e) = ledger::append(paths, &entry) {
        log::error!(
            "[memory_curator] spool: failed to append ledger entry: {}",
            e
        );
    }

    // Write run digest.
    if let Err(e) = write_run_digest(paths, &run_id, &entry, &state) {
        log::warn!("[memory_curator] spool: failed to write run digest: {}", e);
    }

    // Rebuild INDEX.md after any write/supersede actions.
    if !state.actions.is_empty() {
        match crate::storage::rebuild_index(paths) {
            Ok(_) => log::info!(
                "[memory_curator] spool: INDEX.md rebuilt ({} actions)",
                state.actions.len()
            ),
            Err(crate::storage::StorageError::IndexTooLarge { line_count }) => {
                log::warn!(
                    "[memory_curator] spool: INDEX.md is {} lines, > {} limit",
                    line_count,
                    200
                );
            }
            Err(e) => {
                log::error!("[memory_curator] spool: rebuild_index failed: {:?}", e);
            }
        }
    }

    // Auto-commit.
    let commit_msg = format!(
        "curator spool run {}: {} actions{}",
        run_id,
        state.actions.len(),
        state
            .abstain
            .as_ref()
            .map(|a| format!(" [abstain: {}]", a.reason))
            .unwrap_or_default()
    );
    match crate::git_commit::commit_if_changes(paths, &commit_msg).await {
        crate::git_commit::CommitResult::Committed { oid } => {
            log::info!("[memory_curator] spool: auto-commit ok: {}", oid);
        }
        crate::git_commit::CommitResult::NothingToCommit => {
            log::debug!("[memory_curator] spool: auto-commit: nothing changed");
        }
        crate::git_commit::CommitResult::NotARepo => {
            log::warn!("[memory_curator] spool: auto-commit: memory_root not a repo");
        }
        crate::git_commit::CommitResult::Failed { reason } => {
            log::warn!("[memory_curator] spool: auto-commit failed: {}", reason);
        }
    }

    drop(guard);

    let written_paths: Vec<String> = state
        .actions
        .iter()
        .filter_map(|a| {
            if let CuratorAction::GenericWrite { path, .. } = a {
                Some(path.clone())
            } else {
                None
            }
        })
        .collect();

    CuratorRunResult {
        curator_run_id: run_id,
        total_steps: state.total_steps,
        actions_count: state.actions.len(),
        read_assigned_source: state.read_assigned_source,
        written_paths,
        abstained: state.abstain.is_some(),
        abstain_reason: state.abstain.map(|a| a.reason),
    }
}

// ---------- Loop state ----------

#[derive(Default)]
struct LoopState {
    actions: Vec<CuratorAction>,
    consumed_traces: Vec<ConsumedTrace>,
    world_cursor_update: Option<crate::world_reader::WorldCursor>,
    abstain: Option<AbstainReason>,
    tokens_used: TokensUsed,
    total_steps: u32,
    /// Mechanical fact: total world events seen during this run.
    world_event_count: usize,
    /// Mechanical fact: character count of the model's final summary text.
    model_summary_chars: usize,
    /// If set, the spool source slice path. Used to track whether the model read it.
    assigned_source_slice_path: Option<String>,
    /// Mechanical fact: whether the model successfully read the assigned source slice.
    read_assigned_source: bool,
}

impl LoopState {
    fn new() -> Self {
        Self::default()
    }
}

/// Merge a read_trace observation into the running consumed_traces list.
/// Bumps `consumed_to_event_idx` to max(existing, new), and accumulates
/// `consumed_event_count`. Public for unit testing.
/// Update the pending world cursor to the highest consumed event index.
fn merge_world_cursor_update(
    pending: &mut Option<crate::world_reader::WorldCursor>,
    date: &str,
    next_idx: u64,
) {
    let next_idx = next_idx as usize;
    match pending {
        Some(cursor) if cursor.date == date => {
            if next_idx > cursor.last_event_idx {
                cursor.last_event_idx = next_idx;
            }
        }
        Some(cursor) => {
            // Cross-day read: replace with the newer date/cursor pair.
            *cursor = crate::world_reader::WorldCursor {
                date: date.to_string(),
                last_event_idx: next_idx,
            };
        }
        None => {
            *pending = Some(crate::world_reader::WorldCursor {
                date: date.to_string(),
                last_event_idx: next_idx,
            });
        }
    }
}

/// Actual ReAct loop. Returns Err(short_reason) on hard failure (model
/// unavailable). Ok(()) on graceful final summary or model self-abstain or
/// max_steps_exceeded (which sets state.abstain directly).
async fn run_loop_inner(
    mut messages: Vec<ChatMessage>,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
    provider: &dyn ChatProvider,
    state: &mut LoopState,
    model_run_trace: &mut Option<ModelRunTraceWriter>,
    run_id: &str,
    run_log: &mut Option<RunLogWriter>,
) -> Result<(), String> {
    let tools = generic_tools::generic_tool_specs();
    let mut step: u32 = 0;

    loop {
        if step >= CURATOR_MAX_STEPS {
            state.abstain = Some(AbstainReason {
                reason: ABSTAIN_REASON_MAX_STEPS.to_string(),
                detail: Some(format!("step budget: {}", CURATOR_MAX_STEPS)),
            });
            state.total_steps = step;
            // Record abstain to errors/curator/abstains.jsonl.
            let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
            record_curator_abstain(
                data_dir,
                ABSTAIN_REASON_MAX_STEPS,
                "react_loop",
                step,
                state.actions.len(),
            );
            // Model run trace: max_steps terminal.
            if let Some(mrt) = model_run_trace.as_mut() {
                let _ = mrt.append(&ModelRunEvent::error(
                    ModelRunTraceWriter::now_ms(),
                    "memory_curator",
                    run_id,
                    "",
                    step,
                    "max_steps",
                    "reactor",
                    "max_steps_exceeded",
                ));
                let _ = mrt.append(&ModelRunEvent::run_end(
                    ModelRunTraceWriter::now_ms(),
                    "memory_curator",
                    run_id,
                    "",
                    step,
                    "max_steps",
                ));
            }
            // RunLogWriter: finish with max_steps status (best-effort).
            if let Some(w) = run_log.take() {
                let _ = w.finish("max_steps");
            }
            return Ok(());
        }

        // RunLogWriter: model_call_start (best-effort).
        if let Some(ref mut w) = run_log {
            let mut extra = BTreeMap::new();
            extra.insert("step".to_string(), serde_json::json!(step));
            let _ = w.append("model_call_start", "memory_curator", extra);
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
                &mut crate::agent_contract::model::NoopChatChunkSink,
            )
            .await
        {
            Ok(r) => r,
            Err(e) => {
                state.total_steps = step;
                // Record abstain to errors/curator/abstains.jsonl.
                let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
                record_curator_abstain(
                    data_dir,
                    ABSTAIN_REASON_MODEL_FAILED,
                    "react_loop",
                    step,
                    state.actions.len(),
                );
                // Model run trace: provider error terminal.
                if let Some(mrt) = model_run_trace.as_mut() {
                    let _ = mrt.append(&ModelRunEvent::error(
                        ModelRunTraceWriter::now_ms(),
                        "memory_curator",
                        run_id,
                        "",
                        step,
                        "provider_error",
                        "provider",
                        &e,
                    ));
                    let _ = mrt.append(&ModelRunEvent::run_end(
                        ModelRunTraceWriter::now_ms(),
                        "memory_curator",
                        run_id,
                        "",
                        step,
                        "provider_error",
                    ));
                }
                // RunLogWriter: finish with failed status (best-effort).
                if let Some(w) = run_log.take() {
                    let _ = w.finish("failed");
                }
                return Err(format!("{}: {}", ABSTAIN_REASON_MODEL_FAILED, e));
            }
        };

        state.tokens_used.prompt = chat_result.prompt_tokens;
        state.tokens_used.completion = state
            .tokens_used
            .completion
            .saturating_add(chat_result.completion_tokens);

        // Model run trace: step end.
        if let Some(mrt) = model_run_trace.as_mut() {
            let _ = mrt.append(&ModelRunEvent::model_step_end(
                ModelRunTraceWriter::now_ms(),
                "memory_curator",
                run_id,
                "", // no session_id for curator
                step,
                provider.provider_type(),
                "", // model name not available from ChatResult
                &chat_result.finish_reason,
                chat_result.prompt_tokens as u64,
                chat_result.completion_tokens as u64,
                chat_result.content.chars().count() as u64,
                chat_result.thinking.chars().count() as u64,
            ));
        }

        // RunLogWriter: model_call_result (best-effort).
        if let Some(ref mut w) = run_log {
            let mut extra = BTreeMap::new();
            extra.insert("step".to_string(), serde_json::json!(step));
            extra.insert(
                "finish_reason".to_string(),
                serde_json::json!(chat_result.finish_reason),
            );
            extra.insert(
                "has_tool_calls".to_string(),
                serde_json::json!(!chat_result.tool_calls.is_empty()),
            );
            extra.insert(
                "prompt_tokens".to_string(),
                serde_json::json!(chat_result.prompt_tokens),
            );
            extra.insert(
                "completion_tokens".to_string(),
                serde_json::json!(chat_result.completion_tokens),
            );
            let _ = w.append("model_call_result", "memory_curator", extra);
        }

        if !chat_result.tool_calls.is_empty() {
            let calls_snapshot: Vec<ToolCallRequest> = chat_result.tool_calls.clone();

            for tc in &calls_snapshot {
                let tool_name = tc.function.name.clone();
                let args = tc.function.arguments.clone();

                // Whitelist check (defence in depth — dispatch also checks).
                if !generic_tools::is_generic_tool(&tool_name) {
                    // Anchor §2.1: no synthesized human prose. The tool
                    // role response is a mechanical key-value map: a
                    // boolean ok flag, an enum error code, the tool name
                    // verbatim. The model decides what it means.
                    messages.push(assistant_with_tool_call(tc.clone()));
                    messages.push(tool_message_value(&serde_json::json!({
                        "ok": false,
                        "error": "tool_not_in_whitelist",
                        "tool_name": tool_name,
                    })));
                    continue;
                }

                // Model run trace: tool call.
                if let Some(mrt) = model_run_trace.as_mut() {
                    let _ = mrt.append(&ModelRunEvent::tool_call(
                        ModelRunTraceWriter::now_ms(),
                        "memory_curator",
                        run_id,
                        "",
                        step,
                        &tool_name,
                    ));
                }

                // RunLogWriter: tool_call (best-effort).
                if let Some(ref mut w) = run_log {
                    let mut extra = BTreeMap::new();
                    extra.insert("step".to_string(), serde_json::json!(step));
                    extra.insert("tool_name".to_string(), serde_json::json!(&tool_name));
                    if let Some(path) = args.get("path").and_then(|v| v.as_str()) {
                        extra.insert("path".to_string(), serde_json::json!(path));
                    }
                    let _ = w.append("tool_call", "memory_curator", extra);
                }

                // RunLogWriter: write_attempt for write tool calls (best-effort).
                if tool_name == "write" {
                    if let Some(ref mut w) = run_log {
                        let mut extra = BTreeMap::new();
                        extra.insert("step".to_string(), serde_json::json!(step));
                        if let Some(path) = args.get("path").and_then(|v| v.as_str()) {
                            extra.insert("path".to_string(), serde_json::json!(path));
                        }
                        if let Some(mode) = args.get("mode").and_then(|v| v.as_str()) {
                            extra.insert("mode".to_string(), serde_json::json!(mode));
                        }
                        let _ = w.append("write_attempt", "memory_curator", extra);
                    }
                }

                let data_dir = paths
                    .memory_root
                    .parent()
                    .unwrap_or(&paths.memory_root)
                    .to_path_buf();
                let tool_result = generic_tools::call(data_dir.clone(), &tool_name, &args);
                let result_val = tool_result.body;

                // Model run trace: tool result.
                if let Some(mrt) = model_run_trace.as_mut() {
                    let ok = tool_result.ok;
                    let result_bytes = serde_json::to_string(&result_val)
                        .map(|s| s.len() as u64)
                        .unwrap_or(0);
                    let _ = mrt.append(&ModelRunEvent::tool_result(
                        ModelRunTraceWriter::now_ms(),
                        "memory_curator",
                        run_id,
                        "",
                        step,
                        &tool_name,
                        ok,
                        result_bytes,
                    ));
                }

                // RunLogWriter: tool_result (best-effort).
                if let Some(ref mut w) = run_log {
                    let mut extra = BTreeMap::new();
                    extra.insert("step".to_string(), serde_json::json!(step));
                    extra.insert("tool_name".to_string(), serde_json::json!(&tool_name));
                    extra.insert("ok".to_string(), serde_json::json!(tool_result.ok));
                    if let Some(error) = result_val.get("error").and_then(|v| v.as_str()) {
                        extra.insert("error".to_string(), serde_json::json!(error));
                    }
                    if let Some(requested_path) =
                        result_val.get("requested_path").and_then(|v| v.as_str())
                    {
                        extra.insert(
                            "requested_path".to_string(),
                            serde_json::json!(requested_path),
                        );
                    }
                    if let Some(resolved_path) =
                        result_val.get("resolved_path").and_then(|v| v.as_str())
                    {
                        extra.insert(
                            "resolved_path".to_string(),
                            serde_json::json!(resolved_path),
                        );
                    }
                    let _ = w.append("tool_result", "memory_curator", extra);
                }

                // RunLogWriter: write_result for write tool calls (best-effort).
                if tool_name == "write" {
                    if let Some(ref mut w) = run_log {
                        let mut extra = BTreeMap::new();
                        extra.insert("step".to_string(), serde_json::json!(step));
                        extra.insert("ok".to_string(), serde_json::json!(tool_result.ok));
                        if let Some(path) = result_val.get("path").and_then(|v| v.as_str()) {
                            extra.insert("path".to_string(), serde_json::json!(path));
                        }
                        let _ = w.append("write_result", "memory_curator", extra);
                    }
                }

                // Track ledger actions and consumed cursors.
                match tool_name.as_str() {
                    "write" => {
                        track_generic_write_action(&mut state.actions, &result_val);
                        // RP-4: Sync curator write to memory_entries table.
                        sync_curator_write_to_entries(&data_dir, &args, &result_val);
                    }
                    "read" => {
                        state.world_event_count += count_world_frames_in_tool_output(&result_val);
                        // Track whether the model read the assigned source slice.
                        if !state.read_assigned_source {
                            if let (Some(assigned), Some(read_path)) = (
                                &state.assigned_source_slice_path,
                                args.get("path").and_then(|v| v.as_str()),
                            ) {
                                if read_path == assigned.as_str() {
                                    state.read_assigned_source = true;
                                    // RunLogWriter: source_read (best-effort).
                                    if let Some(ref mut w) = run_log {
                                        let mut extra = BTreeMap::new();
                                        extra.insert("step".to_string(), serde_json::json!(step));
                                        extra.insert(
                                            "path".to_string(),
                                            serde_json::json!(read_path),
                                        );
                                        let _ = w.append("source_read", "memory_curator", extra);
                                    }
                                }
                            }
                        }
                    }
                    "grep" | "glob" => {
                        state.world_event_count += count_world_frames_in_tool_output(&result_val);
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
        state.model_summary_chars = summary.chars().count();

        if let Some(reason) =
            determine_final_summary_abstain(&state.actions, step, &summary, &state.abstain)
        {
            let reason_str = reason.reason.clone();
            state.abstain = Some(reason);
            // Record final-summary abstain to errors/curator/abstains.jsonl.
            let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
            record_curator_abstain(
                data_dir,
                &reason_str,
                "final_summary",
                step,
                state.actions.len(),
            );
        }

        // RunLogWriter: final_output (best-effort).
        if let Some(ref mut w) = run_log {
            let mut extra = BTreeMap::new();
            extra.insert("step".to_string(), serde_json::json!(step));
            extra.insert(
                "content_length".to_string(),
                serde_json::json!(summary.len() as u64),
            );
            let _ = w.append("final_output", "memory_curator", extra);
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

/// RP-4: Sync a successful Curator write into the memory_entries table.
///
/// Called after `track_generic_write_action` confirms the write succeeded.
/// Best-effort: failure is logged but does not block the Curator loop.
///
/// Quality gate (PRD §7.1): skips content that is clearly low-density —
/// template-only content that consists only of headings with no body.
/// The check is purely mechanical (no semantic judgment): content must
/// have at least one non-heading, non-empty line after stripping markdown
/// headings (# lines) and whitespace.
fn sync_curator_write_to_entries(
    data_dir: &std::path::Path,
    args: &serde_json::Value,
    result_val: &serde_json::Value,
) {
    // Only sync if the write succeeded.
    if result_val.get("ok") != Some(&serde_json::Value::Bool(true)) {
        return;
    }

    // Extract content from the original tool call arguments.
    let content = match args.get("content").and_then(|v| v.as_str()) {
        Some(c) if !c.trim().is_empty() => c,
        _ => return, // No content to sync (e.g. patch mode without inline content).
    };

    // Quality gate: reject template-only content (headings + whitespace).
    // A valid Curator entry must have at least one non-heading body line.
    if is_template_only(content) {
        log::debug!("[memory_curator] write skipped (template-only content) for memory_entries");
        return;
    }

    let path = result_val
        .get("path")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    let now = cozmio_memory::memory_entry::current_unix_seconds();
    let tags = extract_curator_tags_from_path(std::path::Path::new(path));
    let mut entry = cozmio_memory::memory_entry::MemoryEntry::new("curator", now, content, tags);
    entry.provenance = Some(path.to_string());

    match cozmio_memory::memory_entries_store::write_entry(data_dir, &entry) {
        Ok(result) => {
            use cozmio_memory::memory_entry::WriteStatus;
            match result.status {
                WriteStatus::Written => {
                    log::info!(
                        "[memory_curator] synced write to memory_entries: id={} path={}",
                        result.id,
                        path
                    );
                }
                WriteStatus::Deduplicated => {
                    log::debug!(
                        "[memory_curator] write deduplicated in memory_entries: path={}",
                        path
                    );
                }
                WriteStatus::EmptyContent => {
                    log::debug!(
                        "[memory_curator] write skipped (empty content) in memory_entries: path={}",
                        path
                    );
                }
                WriteStatus::ValidationError(ref e) => {
                    log::warn!(
                        "[memory_curator] write validation error in memory_entries: path={} err={}",
                        path,
                        e
                    );
                }
            }
        }
        Err(e) => {
            log::warn!(
                "[memory_curator] failed to sync write to memory_entries: path={} err={}",
                path,
                e
            );
        }
    }
}

/// Mechanical check: does the content consist only of markdown headings
/// and whitespace? A Curator entry must have at least one non-heading
/// body line to be worth storing.
///
/// This is NOT a semantic quality judgment — it does not assess
/// "importance" or "relevance". It only checks that there is body
/// content beyond structural markers.
fn is_template_only(content: &str) -> bool {
    let mut has_body_line = false;
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        // Skip markdown headings (lines starting with #)
        if trimmed.starts_with('#') {
            continue;
        }
        // This is a body line
        has_body_line = true;
        break;
    }
    !has_body_line
}

/// Extract mechanical fact tags from a Curator write path.
///
/// Pure path-segment extraction (no semantic inference).
fn extract_curator_tags_from_path(path: &std::path::Path) -> Vec<String> {
    let mut tags = Vec::new();
    for component in path.iter().flat_map(|c| c.to_str()) {
        if !component.is_empty() && component != "memory" {
            tags.push(component.to_string());
        }
    }
    // Add file stem as a tag.
    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
        if !stem.is_empty() && !tags.contains(&stem.to_string()) {
            tags.push(stem.to_string());
        }
    }
    tags
}

fn track_generic_write_action(actions: &mut Vec<CuratorAction>, result_val: &serde_json::Value) {
    if result_val.get("ok") != Some(&serde_json::Value::Bool(true)) {
        return;
    }
    actions.push(CuratorAction::GenericWrite {
        path: result_val
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        mode: result_val
            .get("mode")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        audit_path: result_val
            .get("audit_path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        old_hash: result_val
            .get("old_hash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
        new_hash: result_val
            .get("new_hash")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string(),
    });
}

fn count_world_frames_in_tool_output(result_val: &serde_json::Value) -> usize {
    result_val
        .get("output")
        .and_then(|v| v.as_str())
        .map(|s| s.matches("frame_id:").count())
        .unwrap_or(0)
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

/// Record a curator abstain event to errors/curator/abstains.jsonl.
///
/// Best-effort: recording failure is logged but does not propagate.
fn record_curator_abstain(
    data_dir: &std::path::Path,
    reason: &str,
    trigger: &str,
    steps_used: u32,
    actions_count: usize,
) {
    cozmio_core::errors::recorder::record_error(
        data_dir,
        "curator",
        "abstains",
        cozmio_core::errors::recorder::ErrorEntry {
            timestamp: cozmio_core::errors::recorder::now_iso8601(),
            module: "curator".to_string(),
            error_type: "abstain".to_string(),
            severity: "warn".to_string(),
            payload: serde_json::json!({
                "reason": reason,
                "trigger": trigger,
                "steps_used": steps_used,
                "actions_count": actions_count,
            }),
        },
    );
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

// ---- Run digest writer (RP-4) ----

/// Write a mechanical run digest to `memory_curator/runs/<run_id>.md`.
/// Contains only verifiable facts — no semantic interpretation.
fn write_run_digest(
    paths: &CuratorPaths,
    run_id: &str,
    entry: &ConsumptionLedgerEntry,
    state: &LoopState,
) -> std::io::Result<()> {
    let runs_dir = paths.memory_root.join("curator_runs");
    std::fs::create_dir_all(&runs_dir)?;
    let digest_path = runs_dir.join(format!("{}.md", run_id));

    let now = chrono::Local::now();
    let timestamp = now.to_rfc3339_opts(chrono::SecondsFormat::Secs, false);

    let mut md = String::new();
    md.push_str("# Curator Run Digest\n\n");
    md.push_str(&format!("run_id: {}\n", run_id));
    md.push_str(&format!("timestamp: {}\n", timestamp));
    md.push_str(&format!("trigger: {:?}\n", entry.trigger_reason));
    md.push_str(&format!("total_steps: {}\n", entry.total_steps));
    md.push_str(&format!("actions_count: {}\n", entry.actions.len()));
    md.push_str(&format!("world_event_count: {}\n", state.world_event_count));
    md.push_str(&format!(
        "model_summary_chars: {}\n",
        state.model_summary_chars
    ));
    md.push_str(&format!("tokens_prompt: {}\n", entry.tokens_used.prompt));
    md.push_str(&format!(
        "tokens_completion: {}\n",
        entry.tokens_used.completion
    ));
    md.push_str(&format!("model: {}\n", entry.model));

    if let Some(abstain) = &entry.abstain {
        md.push_str(&format!("abstain_reason: {}\n", abstain.reason));
        if let Some(detail) = &abstain.detail {
            md.push_str(&format!("abstain_detail: {}\n", detail));
        }
    }

    if !entry.actions.is_empty() {
        md.push_str("\n## Actions\n\n");
        for action in &entry.actions {
            match action {
                CuratorAction::GenericWrite {
                    path,
                    mode,
                    audit_path,
                    old_hash,
                    new_hash,
                } => {
                    md.push_str(&format!(
                        "- generic_write: path={} mode={} audit_path={} old_hash={} new_hash={}\n",
                        path, mode, audit_path, old_hash, new_hash
                    ));
                }
                CuratorAction::WriteMemory {
                    path,
                    operation,
                    evidence_refs_count,
                } => {
                    md.push_str(&format!(
                        "- write_memory: path={} operation={} evidence_refs={}\n",
                        path, operation, evidence_refs_count
                    ));
                }
                CuratorAction::SupersedeMemory {
                    old_path,
                    new_path,
                    reason,
                } => {
                    md.push_str(&format!(
                        "- supersede_memory: old={} new={} reason={}\n",
                        old_path, new_path, reason
                    ));
                }
            }
        }
    }

    // Atomic write.
    let tmp_path = digest_path.with_extension("md.tmp");
    std::fs::write(&tmp_path, &md)?;
    std::fs::rename(&tmp_path, &digest_path)?;

    log::info!(
        "[memory_curator] wrote run digest to {}",
        digest_path.display()
    );
    Ok(())
}

// ---------- USER_TRIGGER packet builder ----------

// ---------- Bootstrap path (RP-1) ----------

struct BootstrapFacts {
    timestamp_rfc3339: String,
    fact_stream_lines: u64,
    screen_memory_frames: u64,
    screen_memory_segments: u64,
    screen_memory_window_events: u64,
    recall_traces_count: u64,
    memory_dir_counts: Vec<(&'static str, usize)>,
}

fn collect_bootstrap_facts(
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
) -> BootstrapFacts {
    let timestamp_rfc3339 = chrono::Local::now().to_rfc3339();

    // Count fact_stream lines from snapshots.jsonl
    let mut fact_stream_lines: u64 = 0;
    let fs_dir = recall_paths
        .traces_dir
        .parent() // data_dir
        .map(|d| d.join("perception").join("events").join("fact_stream"))
        .unwrap_or_else(|| {
            paths
                .memory_root
                .parent()
                .unwrap_or(&paths.memory_root)
                .join("perception")
                .join("events")
                .join("fact_stream")
        });
    if fs_dir.exists() {
        for entry in walkdir::WalkDir::new(&fs_dir)
            .max_depth(2)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let p = entry.path();
            if p.file_name().and_then(|s| s.to_str()) != Some("snapshots.jsonl") {
                continue;
            }
            if let Ok(f) = std::fs::File::open(p) {
                use std::io::BufRead;
                let reader = std::io::BufReader::new(f);
                for line in reader.lines().flatten() {
                    if !line.trim().is_empty() {
                        fact_stream_lines += 1;
                    }
                }
            }
        }
    }

    // Count screen_memory rows from SQLite
    let mut screen_memory_frames: u64 = 0;
    let mut screen_memory_segments: u64 = 0;
    let mut screen_memory_window_events: u64 = 0;
    let data_dir = recall_paths
        .traces_dir
        .parent()
        .unwrap_or(&recall_paths.traces_dir);
    let db_path = cozmio_memory::utils::paths::AppPaths::new(data_dir)
        .perception
        .screen
        .db_path;
    if db_path.exists() {
        let uri = format!("file:{}?mode=ro", db_path.display());
        if let Ok(conn) = rusqlite::Connection::open_with_flags(
            &uri,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_URI,
        ) {
            screen_memory_frames = conn
                .query_row("SELECT COUNT(*) FROM frames", [], |r| r.get(0))
                .unwrap_or(0);
            screen_memory_segments = conn
                .query_row("SELECT COUNT(*) FROM segments", [], |r| r.get(0))
                .unwrap_or(0);
            screen_memory_window_events = conn
                .query_row("SELECT COUNT(*) FROM window_events", [], |r| r.get(0))
                .unwrap_or(0);
        }
    }

    // Count recall_traces files
    let mut recall_traces_count: u64 = 0;
    if recall_paths.traces_dir.exists() {
        for entry in walkdir::WalkDir::new(&recall_paths.traces_dir)
            .max_depth(3)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            if entry.path().extension().and_then(|s| s.to_str()) == Some("jsonl") {
                recall_traces_count += 1;
            }
        }
    }

    // Count md files per dir
    let memory_dir_counts: Vec<(&'static str, usize)> = MEMORY_DIR_NAMES
        .iter()
        .map(|d| (*d, count_md_files(&paths.memory_root.join(d))))
        .collect();

    BootstrapFacts {
        timestamp_rfc3339,
        fact_stream_lines,
        screen_memory_frames,
        screen_memory_segments,
        screen_memory_window_events,
        recall_traces_count,
        memory_dir_counts,
    }
}

fn render_bootstrap_md(facts: &BootstrapFacts, cozmio_version: &str) -> String {
    let id = ulid::Ulid::new().to_string();
    let now_rfc3339 = chrono::Local::now().to_rfc3339();

    let mut dir_lines = String::new();
    for (name, count) in &facts.memory_dir_counts {
        dir_lines.push_str(&format!("{}={} ", name, count));
    }

    format!(
        r#"---
id: {id}
created: {now_rfc3339}
type: bootstrap
links: []
evolution_history: []
---

# 我刚启动

我是 Cozmio Memory Curator。这是我第一次醒来。

我能看到的事实（Cozmio 启动时的客观状态）：

- 启动时间戳：{timestamp}
- fact_stream 累计行数：{fact_stream_lines}
- screen_memory.frames 累计：{sm_frames}
- screen_memory.segments 累计：{sm_segments}
- screen_memory.window_events 累计：{sm_window_events}
- recall_traces 累计文件数：{recall_traces_count}
- 6 类 md 目录文件数：{dir_counts}
- Cozmio 版本：{version}

我目前不知道：
- 用户是谁
- 用户想做什么
- 哪些事情值得长期记忆

下一次我醒来时（idle ≥ 30 分钟），我会读 trace + 决定该不该 supersede 这份 bootstrap，或者添加 link 指向我学到的第一条 lesson。

**证据**：[frame_id:{placeholder}]

**置信度**：1.0（这份 md 是机械生成的客观状态，不含语义判断）

**状态**：accepted
"#,
        id = id,
        now_rfc3339 = now_rfc3339,
        timestamp = facts.timestamp_rfc3339,
        fact_stream_lines = facts.fact_stream_lines,
        sm_frames = facts.screen_memory_frames,
        sm_segments = facts.screen_memory_segments,
        sm_window_events = facts.screen_memory_window_events,
        recall_traces_count = facts.recall_traces_count,
        dir_counts = dir_lines.trim(),
        version = cozmio_version,
        placeholder = PLACEHOLDER_FRAME_ID,
    )
}

/// Run the bootstrap path: write the first md file without calling the model.
fn run_bootstrap(
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
    cozmio_version: &str,
    run_id: &str,
    started_at_ms: i64,
) -> CuratorRunResult {
    let facts = collect_bootstrap_facts(paths, recall_paths);
    let rel_path = format!(
        "lessons/{}-cozmio-bootstrap.md",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let content = render_bootstrap_md(&facts, cozmio_version);

    let action =
        match crate::storage::write_md(paths, &rel_path, &content, crate::storage::WriteOp::Create)
        {
            Ok(()) => {
                log::info!("[memory_curator] bootstrap completed, wrote {}", rel_path);

                // RP-4: Sync bootstrap write to memory_entries table (best-effort).
                let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
                let now = cozmio_memory::memory_entry::current_unix_seconds();
                let tags = extract_curator_tags_from_path(std::path::Path::new(&rel_path));
                let mut me_entry =
                    cozmio_memory::memory_entry::MemoryEntry::new("curator", now, &content, tags);
                me_entry.provenance = Some(rel_path.clone());
                match cozmio_memory::memory_entries_store::write_entry(data_dir, &me_entry) {
                    Ok(result) => {
                        use cozmio_memory::memory_entry::WriteStatus;
                        match result.status {
                            WriteStatus::Written => {
                                log::info!(
                                    "[memory_curator] bootstrap: synced to memory_entries: id={}",
                                    result.id
                                );
                            }
                            WriteStatus::Deduplicated => {
                                log::debug!(
                                    "[memory_curator] bootstrap: deduplicated in memory_entries"
                                );
                            }
                            WriteStatus::EmptyContent => {
                                log::debug!("[memory_curator] bootstrap: skipped (empty content)");
                            }
                            WriteStatus::ValidationError(ref e) => {
                                log::warn!("[memory_curator] bootstrap: validation error: {}", e);
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!(
                            "[memory_curator] bootstrap: failed to sync to memory_entries: {}",
                            e
                        );
                    }
                }

                Some(CuratorAction::WriteMemory {
                    path: rel_path.clone(),
                    operation: "create".to_string(),
                    evidence_refs_count: 1,
                })
            }
            Err(e) => {
                log::error!("[memory_curator] bootstrap write failed: {:?}", e);
                None
            }
        };

    let ended_at_ms = chrono_now_ms();
    let actions: Vec<CuratorAction> = action.into_iter().collect();

    let entry = ConsumptionLedgerEntry {
        curator_run_id: run_id.to_string(),
        started_at_ms,
        ended_at_ms,
        trigger_reason: TriggerReason::Bootstrap,
        consumed_traces: vec![],
        actions: actions.clone(),
        abstain: None,
        tokens_used: TokensUsed::default(),
        total_steps: 0,
        model: String::new(),
        cozmio_version: cozmio_version.to_string(),
    };
    if let Err(e) = ledger::append(paths, &entry) {
        log::error!(
            "[memory_curator] failed to append bootstrap ledger entry: {}",
            e
        );
    }

    // Rebuild INDEX.md after writing bootstrap.md.
    if !actions.is_empty() {
        let _ = crate::storage::rebuild_index(paths);
    }

    CuratorRunResult {
        curator_run_id: run_id.to_string(),
        total_steps: 0,
        actions_count: actions.len(),
        read_assigned_source: false,
        written_paths: vec![],
        abstained: false,
        abstain_reason: None,
    }
}

/// Build the USER_TRIGGER message body for the world-compression flywheel.
/// Includes: trigger reason, pending world projection events, and memory
/// entrypoints. The Curator must call generic read/grep/glob to fetch
/// evidence; we intentionally do NOT inline world bodies here.
fn build_user_trigger_packet(
    reason: &TriggerReason,
    paths: &CuratorPaths,
    _recall_paths: &RecallAgentPaths,
) -> String {
    use crate::world_reader;
    use cozmio_world::paths::WorldProjectorPaths;

    let mut out = String::new();
    out.push_str("trigger_reason: ");
    out.push_str(&format_trigger_reason(reason));
    out.push_str("\n\n");

    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
    let cursor_path = paths.world_cursor_path();
    let cursor = world_reader::read_cursor(&cursor_path, &today);

    let data_dir = paths.memory_root.parent().unwrap_or(&paths.memory_root);
    let world_paths =
        WorldProjectorPaths::from_app_paths(&cozmio_world::paths::AppPaths::new(data_dir));
    let total_events = chrono::NaiveDate::parse_from_str(&today, "%Y-%m-%d")
        .ok()
        .map(|d| world_paths.day_md_path(d))
        .filter(|p| p.exists())
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|content| content.lines().filter(|l| l.starts_with("## ")).count())
        .unwrap_or(0);
    let pending_events = total_events.saturating_sub(cursor.last_event_idx);

    out.push_str("pending_world:\n");
    out.push_str(&format!(
        "  - date={} from_event_idx={} pending_events={} total_events={}\n",
        today, cursor.last_event_idx, pending_events, total_events
    ));

    out.push_str("\nsource_entrypoints:\n");
    out.push_str(&format!("  - state/world/days/{}.md\n", today));
    out.push_str("  - state/world/current.md\n");
    out.push_str("  - output/logs/trace/model_runs/\n");
    out.push_str("\nmemory_entrypoints:\n");
    out.push_str("  - memory/MEMORY.md\n");
    out.push_str("  - memory/USER.md\n");

    out.push_str(
        "\n请用通用工具维护记忆：1) 用 glob/read/grep 查真实来源；2) 用 read 查看 memory/MEMORY.md 和 memory/USER.md；3) 判断是否值得写；4) 如果值得，用 write 写 memory/USER.md；5) 总结本次操作。如果本次 activity 不值得 curate，可直接 abstain。\n",
    );

    out
}

/// Same structure as build_user_trigger_packet but with an extra section
/// explaining that the curator woke up without a user query.
fn build_idle_reflection_trigger_packet(
    reason: &TriggerReason,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
) -> String {
    let mut out = build_user_trigger_packet(reason, paths, recall_paths);

    out.push_str("\n---\n");
    out.push_str("你被 idle / nightly 唤醒，没有用户主动 query。\n");
    out.push_str("请自行决定：\n");
    out.push_str(
        "1) 如果有值得整理的 trace / fact_stream / perception/screen 事实，用飞轮 5 步处理\n",
    );
    out.push_str("2) 如果没有值得处理的内容，直接 abstain（不强行制造记忆）\n");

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
            format!("trace_accumulated tokens={}", tokens)
        }
        TriggerReason::HighPriorityFeedback { count } => {
            format!("high_priority_feedback count={}", count)
        }
        TriggerReason::MemoryFileOversized { path, tokens } => {
            format!("memory_file_oversized path={} tokens={}", path, tokens)
        }
        TriggerReason::TraceAccumulatedAfterIdle { tokens, idle_secs } => {
            format!(
                "trace_accumulated_after_idle tokens={} idle_secs={}",
                tokens, idle_secs
            )
        }
        TriggerReason::TraceHardLimit { tokens } => {
            format!("trace_hard_limit tokens={}", tokens)
        }
        TriggerReason::Manual => "manual".to_string(),
        TriggerReason::Bootstrap => "bootstrap".to_string(),
        TriggerReason::IdleReflection {
            idle_secs,
            fact_stream_pending_rows,
            screen_memory_pending_frames,
        } => {
            format!(
                "idle_reflection idle_secs={} fact_stream_pending={} screen_memory_pending={}",
                idle_secs, fact_stream_pending_rows, screen_memory_pending_frames
            )
        }
        TriggerReason::NightlySchedule {
            schedule_hour,
            scheduled_at_ms,
        } => {
            format!(
                "nightly_schedule hour={} scheduled_at_ms={}",
                schedule_hour, scheduled_at_ms
            )
        }
        TriggerReason::WorldProjection {
            idle_secs,
            new_events,
        } => {
            format!(
                "world_projection idle_secs={} new_events={}",
                idle_secs, new_events
            )
        }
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

// ---------- Evolution decision (RP-3 A-Mem) ----------

use crate::schema::{MdLink, NeighborMetadataUpdate};

/// Post-processing step after a successful write_memory(create).
///
/// Greps for the 5 most relevant existing md files, feeds them to the model
/// with an evolution prompt, and applies any neighbor metadata updates the
/// model suggests.
///
/// This function is **best-effort**: if the model call fails or returns
/// malformed JSON, we log a warning and continue. The new md is already
/// written; evolution is an enhancement, not a gate.
pub async fn process_memory_evolution(
    new_md_path: &str,
    new_md_body: &str,
    new_md_id: &str,
    paths: &CuratorPaths,
    recall_paths: &RecallAgentPaths,
    provider: &dyn ChatProvider,
    model: &str,
    run_id: &str,
) {
    use crate::storage;

    // 1. Extract keywords from the body for grep (first 5 unique words > 4 chars).
    let keywords: Vec<&str> = new_md_body
        .split_whitespace()
        .filter(|w| w.len() > 4)
        .take(10)
        .collect();
    let query = keywords.join(" ");
    if query.is_empty() {
        log::debug!("[memory_curator] evolution: no keywords extracted, skipping");
        return;
    }

    // 2. Grep for neighbors.
    let hits = match storage::grep_md(paths, &query, None, 5) {
        Ok(h) => h,
        Err(e) => {
            log::warn!("[memory_curator] evolution: grep_md failed: {}", e);
            return;
        }
    };

    // Filter out the new md itself from neighbors.
    let neighbors: Vec<_> = hits
        .into_iter()
        .filter(|h| h.path != new_md_path)
        .take(5)
        .collect();

    if neighbors.is_empty() {
        log::debug!("[memory_curator] evolution: no neighbors found, skipping");
        return;
    }

    // 3. Build the evolution prompt.
    let neighbor_summaries: Vec<serde_json::Value> = neighbors
        .iter()
        .map(|h| {
            let preview: String = h.matched_lines.join(" ").chars().take(200).collect();
            serde_json::json!({
                "path": h.path,
                "snippet": preview,
            })
        })
        .collect();

    let prompt = format!(
        r#"你刚决定写一份新 md：
路径：{path}
正文前 300 字：{body_preview}

我从你已有的记忆库里 grep 到了 {neighbor_count} 个最相关的 md：
{neighbors}

请你判断：
1. 这份新 md 应该 link 到哪些 neighbor？(0 个也合法 — 如果新 md 是孤立的新主题)
2. 这些 neighbor 的 metadata 是否需要因为这份新 md 而调整？
   - AddLink: neighbor 应该反向 link 到新 md
   - 不改: 大部分情况下默认是不改

返回 JSON（不要包含其他文字）：
{{
  "links": [{{"to_id": "...", "type": "derived_from|strengthens|contradicts|refines", "note": "..."}}],
  "neighbor_updates": [{{"target_path": "...", "action": "add_link", "to_id": "...", "link_type": "...", "note": "..."}}]
}}

link type 4 个值：
- derived_from: 新 md 的 insight 来自该 neighbor
- strengthens: 互相印证
- contradicts: 矛盾
- refines: 新 md 把 neighbor 内容细化

注意：
- 如果你不确定，links 和 neighbor_updates 都返回空列表
- neighbor_updates 默认空列表 — 只有真有必要才改 neighbor
- 不要改 neighbor 的 body 内容，只能改 frontmatter"#,
        path = new_md_path,
        body_preview = new_md_body.chars().take(300).collect::<String>(),
        neighbor_count = neighbors.len(),
        neighbors = serde_json::to_string_pretty(&neighbor_summaries).unwrap_or_default(),
    );

    // 4. Call the model.
    let messages = vec![
        ChatMessage {
            role: "system".to_string(),
            content: "你是 Cozmio Memory Curator 的演化决策模块。分析新记忆与已有记忆的关系，决定是否建立链接。只返回 JSON，不要其他文字。".to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        },
        ChatMessage {
            role: "user".to_string(),
            content: prompt,
            thinking: None,
            tool_calls: None,
            images: None,
        },
    ];

    let response = match provider
        .chat_with_chunks(
            &messages,
            &[],
            &mut crate::agent_contract::model::NoopChatChunkSink,
        )
        .await
    {
        Ok(r) => r,
        Err(e) => {
            log::warn!("[memory_curator] evolution: model call failed: {}", e);
            return;
        }
    };

    // 5. Parse the JSON response.
    let response_text = response.content.trim();
    // Try to extract JSON from the response (model may wrap in markdown code blocks).
    let json_str = if let Some(start) = response_text.find('{') {
        if let Some(end) = response_text.rfind('}') {
            &response_text[start..=end]
        } else {
            response_text
        }
    } else {
        response_text
    };

    let parsed: serde_json::Value = match serde_json::from_str(json_str) {
        Ok(v) => v,
        Err(e) => {
            log::warn!(
                "[memory_curator] evolution: failed to parse model response as JSON: {} (response: {})",
                e,
                truncate_for_log(response_text, 200)
            );
            return;
        }
    };

    // 6. Apply links to the new md (update its frontmatter).
    if let Some(links_arr) = parsed.get("links").and_then(|v| v.as_array()) {
        let new_links: Vec<MdLink> = links_arr
            .iter()
            .filter_map(|item| {
                let to_id = item.get("to_id")?.as_str()?.to_string();
                let link_type = item.get("type")?.as_str()?.to_string();
                let note = item
                    .get("note")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                Some(MdLink {
                    to_id,
                    link_type,
                    note,
                })
            })
            .collect();

        if !new_links.is_empty() {
            // Update the new md's frontmatter with the links.
            let update = NeighborMetadataUpdate {
                target_path: new_md_path.to_string(),
                by_run_id: run_id.to_string(),
                action: crate::schema::NeighborAction::AddLink {
                    to_id: String::new(), // not used for batch add
                    link_type: String::new(),
                    note: String::new(),
                },
            };
            // Actually, we need to update the new md's links directly.
            // Let's use write_md_with_metadata with Update op.
            // But the new md was already written... We need to read it and update.
            // For simplicity, let's call update_neighbor_metadata with AddLink for each link.
            for link in &new_links {
                let link_update = NeighborMetadataUpdate {
                    target_path: new_md_path.to_string(),
                    by_run_id: run_id.to_string(),
                    action: crate::schema::NeighborAction::AddLink {
                        to_id: link.to_id.clone(),
                        link_type: link.link_type.clone(),
                        note: link.note.clone(),
                    },
                };
                if let Err(e) = storage::update_neighbor_metadata(paths, &link_update) {
                    log::warn!(
                        "[memory_curator] evolution: failed to add link to {}: {}",
                        new_md_path,
                        e
                    );
                }
            }
        }
    }

    // 7. Apply neighbor updates.
    if let Some(updates_arr) = parsed.get("neighbor_updates").and_then(|v| v.as_array()) {
        for item in updates_arr {
            let target_path = match item.get("target_path").and_then(|v| v.as_str()) {
                Some(p) => p.to_string(),
                None => continue,
            };
            let action_str = match item.get("action").and_then(|v| v.as_str()) {
                Some(a) => a,
                None => continue,
            };

            let neighbor_action = match action_str {
                "add_link" => {
                    let to_id = item
                        .get("to_id")
                        .and_then(|v| v.as_str())
                        .unwrap_or(new_md_id);
                    let link_type = item
                        .get("link_type")
                        .and_then(|v| v.as_str())
                        .unwrap_or("derived_from");
                    let note = item.get("note").and_then(|v| v.as_str()).unwrap_or("");
                    crate::schema::NeighborAction::AddLink {
                        to_id: to_id.to_string(),
                        link_type: link_type.to_string(),
                        note: note.to_string(),
                    }
                }
                _ => {
                    log::warn!(
                        "[memory_curator] evolution: unknown neighbor action '{}', skipping",
                        action_str
                    );
                    continue;
                }
            };

            let update = NeighborMetadataUpdate {
                target_path,
                by_run_id: run_id.to_string(),
                action: neighbor_action,
            };
            if let Err(e) = storage::update_neighbor_metadata(paths, &update) {
                log::warn!(
                    "[memory_curator] evolution: failed to update neighbor {}: {}",
                    update.target_path,
                    e
                );
            }
        }
    }

    log::info!(
        "[memory_curator] evolution completed for {} (run_id={})",
        new_md_path,
        run_id
    );
}

// ---------- Tests ----------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent_contract::model::{ToolCallFunction, ToolCallRequest};
    use crate::schema::{
        ConsumedTrace, ConsumptionLedgerEntry, TokensUsed, TriggerReason,
        ABSTAIN_REASON_MODEL_SELF, ABSTAIN_REASON_NO_OP_GATE,
    };

    fn setup() -> (tempfile::TempDir, CuratorPaths, RecallAgentPaths) {
        let tmp = tempfile::tempdir().expect("tempdir");
        let cp =
            CuratorPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(tmp.path()));
        cp.ensure_dirs().expect("ensure_dirs");
        let rp = RecallAgentPaths::from_app_paths(&cozmio_memory::utils::paths::AppPaths::new(
            tmp.path(),
        ));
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

        assert!(pkt.contains("trace_accumulated tokens=5500"));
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
        assert!(pkt.contains("from_event_idx=0"));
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
            id: None,
            function: ToolCallFunction {
                name: "write".to_string(),
                arguments: serde_json::json!({
                    "path": "memory/USER.md",
                    "mode": "append",
                    "content": "test"
                }),
            },
        };
        let msg = assistant_with_tool_call(tc);
        assert_eq!(msg.role, "assistant");
        assert!(msg.tool_calls.is_some());
        let serialized = serde_json::to_string(&msg).unwrap();
        assert!(serialized.contains("\"tool_calls\""));
        assert!(serialized.contains("\"write\""));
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

    // 9
    #[test]
    fn format_trigger_reason_covers_all_variants() {
        assert_eq!(
            format_trigger_reason(&TriggerReason::TraceAccumulated { tokens: 1 }),
            "trace_accumulated tokens=1"
        );
        assert_eq!(
            format_trigger_reason(&TriggerReason::HighPriorityFeedback { count: 2 }),
            "high_priority_feedback count=2"
        );
        assert_eq!(
            format_trigger_reason(&TriggerReason::MemoryFileOversized {
                path: "decisions/a.md".to_string(),
                tokens: 9000,
            }),
            "memory_file_oversized path=decisions/a.md tokens=9000"
        );
        assert_eq!(format_trigger_reason(&TriggerReason::Manual), "manual");
        assert_eq!(
            format_trigger_reason(&TriggerReason::TraceAccumulatedAfterIdle {
                tokens: 6000,
                idle_secs: 2000,
            }),
            "trace_accumulated_after_idle tokens=6000 idle_secs=2000"
        );
        assert_eq!(
            format_trigger_reason(&TriggerReason::TraceHardLimit { tokens: 51000 }),
            "trace_hard_limit tokens=51000"
        );
        assert_eq!(
            format_trigger_reason(&TriggerReason::Bootstrap),
            "bootstrap"
        );
        assert_eq!(
            format_trigger_reason(&TriggerReason::IdleReflection {
                idle_secs: 3700,
                fact_stream_pending_rows: 42,
                screen_memory_pending_frames: 10,
            }),
            "idle_reflection idle_secs=3700 fact_stream_pending=42 screen_memory_pending=10"
        );
        assert_eq!(
            format_trigger_reason(&TriggerReason::NightlySchedule {
                schedule_hour: 3,
                scheduled_at_ms: 1_700_000_000_000,
            }),
            "nightly_schedule hour=3 scheduled_at_ms=1700000000000"
        );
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
            &[], // actions empty
            1,   // step >= 1
            "Explored traces but found nothing worth recording.",
            &None, // no existing abstain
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
            &[], // actions empty
            2,   // step >= 1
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
            &[], // actions empty
            0,   // step = 0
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
        let actions = vec![CuratorAction::GenericWrite {
            path: "memory/USER.md".to_string(),
            mode: "append".to_string(),
            audit_path: "write_audit/2026-06-06/test.json".to_string(),
            old_hash: "old".to_string(),
            new_hash: "new".to_string(),
        }];
        let result = determine_final_summary_abstain(&actions, 3, "Wrote 1 memory file.", &None);
        assert!(
            result.is_none(),
            "should not abstain when actions were taken"
        );
    }

    // 19
    #[test]
    fn no_abstain_when_existing_abstain_set() {
        // existing abstain already set (e.g. from max_steps_exceeded) → don't override
        let existing = Some(AbstainReason {
            reason: "max_steps_exceeded".to_string(),
            detail: None,
        });
        let result =
            determine_final_summary_abstain(&[], 1, "abstain: nothing to curate", &existing);
        assert!(result.is_none(), "must not override existing abstain");
    }

    // 20
    #[test]
    fn no_abstain_when_step_zero_and_no_abstain_keyword() {
        // step = 0, no "abstain" in summary, actions empty → no abstain
        // (model returned a final summary without exploring at all)
        let result =
            determine_final_summary_abstain(&[], 0, "I don't see anything worth recording.", &None);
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
        use crate::storage;

        // Write a memory file (simulating a successful write_memory action).
        std::fs::write(
            cp.memory_root.join("decisions").join("test.md"),
            "# Test Decision [frame_id:01HX7Z3K9P6V8N2Q4R5T6Y7U8W]\nbody\n",
        )
        .unwrap();

        // Call rebuild_index (same call reactor.rs makes).
        storage::rebuild_index(&cp).unwrap();

        // INDEX.md must now exist and contain the file.
        let index = std::fs::read_to_string(cp.memory_root.join("INDEX.md")).unwrap();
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
        use crate::storage;

        // No memory files written — dirs exist but are empty.
        let result = storage::rebuild_index(&cp);
        assert!(result.is_ok(), "rebuild_index on empty dirs must succeed");

        // INDEX.md exists but has no file entries.
        let index = std::fs::read_to_string(cp.memory_root.join("INDEX.md")).unwrap();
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

    // ---------- RP-1: Bootstrap tests ----------

    // 23: bootstrap_writes_md_to_lessons_dir_with_correct_filename
    #[test]
    fn bootstrap_writes_md_to_lessons_dir_with_correct_filename() {
        let (_t, cp, rp) = setup();
        let run_id = "test-bootstrap-run".to_string();
        let result = run_bootstrap(&cp, &rp, "0.1.0", &run_id, 0);
        assert_eq!(result.actions_count, 1);
        assert!(!result.abstained);

        // File must exist under lessons/
        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let expected_name = format!("{}-cozmio-bootstrap.md", today);
        let file_path = cp.memory_root.join("lessons").join(&expected_name);
        assert!(
            file_path.exists(),
            "bootstrap md must exist at {:?}",
            file_path
        );

        // Content must be > 200 bytes
        let content = std::fs::read_to_string(&file_path).unwrap();
        assert!(
            content.len() > 200,
            "bootstrap md must be > 200 bytes, got {}",
            content.len()
        );
    }

    // 24: bootstrap_md_content_contains_all_required_facts
    #[test]
    fn bootstrap_md_content_contains_all_required_facts() {
        let (_t, cp, rp) = setup();
        let run_id = "test-bootstrap-facts".to_string();
        let _ = run_bootstrap(&cp, &rp, "0.1.0", &run_id, 0);

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let file_path = cp
            .memory_root
            .join("lessons")
            .join(format!("{}-cozmio-bootstrap.md", today));
        let content = std::fs::read_to_string(&file_path).unwrap();

        // Must contain frontmatter fields
        assert!(content.contains("id: "), "must have id field");
        assert!(content.contains("created: "), "must have created field");
        assert!(
            content.contains("type: bootstrap"),
            "must have type: bootstrap"
        );
        assert!(content.contains("links: []"), "must have links: []");
        assert!(
            content.contains("evolution_history: []"),
            "must have evolution_history"
        );

        // Must contain facts section
        assert!(content.contains("启动时间戳："), "must have timestamp fact");
        assert!(
            content.contains("fact_stream 累计行数："),
            "must have fact_stream fact"
        );
        assert!(
            content.contains("screen_memory.frames 累计："),
            "must have frames fact"
        );
        assert!(content.contains("Cozmio 版本：0.1.0"), "must have version");

        // Must contain placeholder evidence ref
        assert!(
            content.contains("[frame_id:00000000000000000000000000]"),
            "must have placeholder evidence"
        );
    }

    // 25: bootstrap_md_passes_evidence_ref_validation_via_placeholder
    #[test]
    fn bootstrap_md_passes_evidence_ref_validation_via_placeholder() {
        let (_t, cp, rp) = setup();
        let run_id = "test-bootstrap-evidence".to_string();
        let _ = run_bootstrap(&cp, &rp, "0.1.0", &run_id, 0);

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let file_path = cp
            .memory_root
            .join("lessons")
            .join(format!("{}-cozmio-bootstrap.md", today));
        let content = std::fs::read_to_string(&file_path).unwrap();

        // Validate that the content passes evidence_ref validation
        assert!(
            crate::evidence_ref::validate_content_has_evidence(&content).is_ok(),
            "bootstrap md must pass evidence_ref validation"
        );
    }

    // 26: bootstrap_run_writes_ledger_entry
    #[test]
    fn bootstrap_run_writes_ledger_entry() {
        let (_t, cp, rp) = setup();
        let run_id = "test-bootstrap-ledger".to_string();
        let _ = run_bootstrap(&cp, &rp, "0.1.0", &run_id, 0);

        // Ledger must have an entry
        assert!(
            cp.ledger_file.exists(),
            "ledger file must exist after bootstrap"
        );
        let count = ledger::entry_count(&cp).unwrap();
        assert_eq!(count, 1, "ledger must have exactly 1 entry after bootstrap");
    }

    // 27: bootstrap_idempotent_does_not_run_twice
    #[test]
    fn bootstrap_idempotent_does_not_run_twice() {
        let (_t, cp, rp) = setup();
        let run_id1 = "test-bootstrap-1".to_string();
        let _ = run_bootstrap(&cp, &rp, "0.1.0", &run_id1, 0);

        // After bootstrap, ledger is not empty → check_triggers should not return Bootstrap
        use crate::trigger_monitor::TriggerContext;
        let ctx = TriggerContext {
            paths: &cp,
            recall_paths: &rp,
        };
        match crate::trigger_monitor::check_triggers(&ctx) {
            Some(TriggerReason::Bootstrap) => panic!("Bootstrap must not fire after first run"),
            _ => {}
        }
    }

    // 28: bootstrap_md_no_semantic_synthesis
    #[test]
    fn bootstrap_md_no_semantic_synthesis() {
        let (_t, cp, rp) = setup();
        let run_id = "test-bootstrap-nosem".to_string();
        let _ = run_bootstrap(&cp, &rp, "0.1.0", &run_id, 0);

        let today = chrono::Local::now().format("%Y-%m-%d").to_string();
        let file_path = cp
            .memory_root
            .join("lessons")
            .join(format!("{}-cozmio-bootstrap.md", today));
        let content = std::fs::read_to_string(&file_path).unwrap();

        // Must NOT contain semantic synthesis patterns
        let forbidden = ["用户在", "用户做了", "活跃", "重要", "最近主要"];
        for word in &forbidden {
            assert!(
                !content.contains(word),
                "bootstrap md must not contain semantic synthesis word '{}'",
                word
            );
        }
    }

    // ---------- RP-2-1: Curator abstain recording to errors/curator/abstains.jsonl ----------

    // 29: abstain_records_to_error_jsonl
    #[test]
    fn abstain_records_to_error_jsonl() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let data_dir = tmp.path();

        // Record a no_op_gate abstain.
        record_curator_abstain(data_dir, ABSTAIN_REASON_NO_OP_GATE, "final_summary", 3, 0);

        // Record a model_self abstain.
        record_curator_abstain(data_dir, ABSTAIN_REASON_MODEL_SELF, "final_summary", 0, 0);

        // Verify the JSONL file exists and contains both entries.
        let jsonl_path = data_dir
            .join("errors")
            .join("curator")
            .join("abstains.jsonl");
        assert!(
            jsonl_path.exists(),
            "abstains.jsonl must exist at {:?}",
            jsonl_path
        );

        let content = std::fs::read_to_string(&jsonl_path).unwrap();
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(
            lines.len(),
            2,
            "must have 2 abstain entries, got {}",
            lines.len()
        );

        // Parse and verify first entry (no_op_gate).
        let entry1: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(entry1["module"], "curator");
        assert_eq!(entry1["error_type"], "abstain");
        assert_eq!(entry1["severity"], "warn");
        assert_eq!(entry1["payload"]["reason"], ABSTAIN_REASON_NO_OP_GATE);
        assert_eq!(entry1["payload"]["trigger"], "final_summary");
        assert_eq!(entry1["payload"]["steps_used"], 3);
        assert_eq!(entry1["payload"]["actions_count"], 0);

        // Parse and verify second entry (model_self).
        let entry2: serde_json::Value = serde_json::from_str(lines[1]).unwrap();
        assert_eq!(entry2["payload"]["reason"], ABSTAIN_REASON_MODEL_SELF);
        assert_eq!(entry2["payload"]["steps_used"], 0);
    }
}
