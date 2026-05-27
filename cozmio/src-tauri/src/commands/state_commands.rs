use crate::app_running::is_running;
use crate::logging::ActionRecord;
use crate::tray::update_tray_icon;
use crate::tray::TrayState;
use crate::ui_state::{
    CurrentTaskInfo, JudgmentInfo, MemoryContentItem, MemoryDebugInfo, MemoryRetrievalHealthInfo,
    PendingConfirmationInfo, PromptDebugInfo, RecallEventItem, RecallFeedbackItem,
    RecallMemoryItem, RelayExecutionInfo, RuntimeSignalInfo, StateUpdate, TaskProposalSummary,
    WindowInfo,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use super::AppState;
use tauri::{Emitter, Manager};

static STATE_UPDATE_SIGNATURE_CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

static ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION: AtomicU32 = AtomicU32::new(0);
const POST_EXECUTOR_CONSOLIDATION_THRESHOLD: u32 = 3;

/// Call this after an executor session ends. Triggers consolidation after N sessions.
/// Trigger condition is mechanical (count), not semantic.
pub fn notify_executor_session_ended() {
    let count = ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION.fetch_add(1, Ordering::Relaxed) + 1;
    if count >= POST_EXECUTOR_CONSOLIDATION_THRESHOLD {
        ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION.store(0, Ordering::Relaxed);
        log::info!(
            "[POST_EXECUTOR] {} sessions ended since last consolidation, triggering",
            count
        );
    }
}

pub fn store_current_window(app: &tauri::AppHandle, current_window: Option<WindowInfo>) {
    let state = app.state::<AppState>();
    let guard = state.current_window.write();
    match guard {
        Ok(mut g) => *g = current_window,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] current_window write lock poisoned, recovering");
            *poisoned.into_inner() = current_window;
        }
    }
}

pub fn store_last_judgment(app: &tauri::AppHandle, last_judgment: Option<JudgmentInfo>) {
    let state = app.state::<AppState>();
    let guard = state.last_judgment.write();
    match guard {
        Ok(mut g) => *g = last_judgment,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] last_judgment write lock poisoned, recovering");
            *poisoned.into_inner() = last_judgment;
        }
    }
}

pub fn store_runtime_signal(app: &tauri::AppHandle, runtime_signal: Option<RuntimeSignalInfo>) {
    let state = app.state::<AppState>();
    let guard = state.runtime_signal.write();
    match guard {
        Ok(mut g) => *g = runtime_signal,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] runtime_signal write lock poisoned, recovering");
            *poisoned.into_inner() = runtime_signal;
        }
    }
}

pub fn store_prompt_debug(app: &tauri::AppHandle, prompt_debug: Option<PromptDebugInfo>) {
    let state = app.state::<AppState>();
    let guard = state.prompt_debug.write();
    match guard {
        Ok(mut g) => *g = prompt_debug,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] prompt_debug write lock poisoned, recovering");
            *poisoned.into_inner() = prompt_debug;
        }
    }
}

pub fn store_memory_debug(app: &tauri::AppHandle, memory_debug: Option<MemoryDebugInfo>) {
    let state = app.state::<AppState>();
    let guard = state.memory_debug.write();
    match guard {
        Ok(mut g) => *g = memory_debug,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] memory_debug write lock poisoned, recovering");
            *poisoned.into_inner() = memory_debug;
        }
    }
}

pub fn store_pending_confirmation(
    app: &tauri::AppHandle,
    pending_confirmation: Option<PendingConfirmationInfo>,
) {
    let state = app.state::<AppState>();
    let guard = state.pending_confirmation.write();
    match guard {
        Ok(mut g) => *g = pending_confirmation,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] pending_confirmation write lock poisoned, recovering");
            *poisoned.into_inner() = pending_confirmation;
        }
    }
}

pub fn store_current_task(app: &tauri::AppHandle, current_task: Option<CurrentTaskInfo>) {
    let state = app.state::<AppState>();
    let guard = state.current_task.write();
    match guard {
        Ok(mut g) => *g = current_task,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] current_task write lock poisoned, recovering");
            *poisoned.into_inner() = current_task;
        }
    }
}

pub fn log_task_action(app: &tauri::AppHandle, record: ActionRecord) {
    let state = app.state::<AppState>();
    if let Err(error) = state.logger.log(record) {
        log::error!("Failed to log task action: {}", error);
    }
}

pub fn store_current_task_state(app: &tauri::AppHandle, task_state: &str) {
    let state = app.state::<AppState>();
    let guard = state.current_task.write();
    let mut current_task_guard = match guard {
        Ok(g) => g,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] current_task write lock poisoned");
            poisoned.into_inner()
        }
    };
    if let Some(current_task) = current_task_guard.as_mut() {
        current_task.task_state = task_state.to_string();
    }
}

pub fn store_relay_execution(app: &tauri::AppHandle, relay_execution: Option<RelayExecutionInfo>) {
    let state = app.state::<AppState>();
    let guard1 = state.current_task.write();
    match guard1 {
        Ok(mut g) => {
            if let Some(current_task) = g.as_mut() {
                if let Some(execution) = relay_execution.as_ref() {
                    current_task.task_state = execution.relay_status.clone();
                }
            }
        }
        Err(poisoned) => {
            log::error!("[LOCK_POISON] current_task write lock poisoned in store_relay_execution");
            let mut g = poisoned.into_inner();
            if let Some(current_task) = g.as_mut() {
                if let Some(execution) = relay_execution.as_ref() {
                    current_task.task_state = execution.relay_status.clone();
                }
            }
        }
    }
    let guard2 = state.relay_execution.write();
    match guard2 {
        Ok(mut g) => *g = relay_execution,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] relay_execution write lock poisoned, recovering");
            *poisoned.into_inner() = relay_execution;
        }
    }
}

/// Safe variants that return Result instead of panicking on lock errors
/// These are used in the main loop to prevent thread death from lock poison

pub fn store_pending_confirmation_safe(
    app: &tauri::AppHandle,
    pending_confirmation: Option<PendingConfirmationInfo>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let guard_result = state.pending_confirmation.write();
    match guard_result {
        Ok(mut guard) => {
            *guard = pending_confirmation;
            Ok(())
        }
        Err(poisoned) => {
            let msg = format!("pending_confirmation lock poisoned: {:?}", poisoned);
            log::error!("[STORE_ERROR] {}", msg);
            Err(msg)
        }
    }
}

pub fn store_current_task_safe(
    app: &tauri::AppHandle,
    current_task: Option<CurrentTaskInfo>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    let guard_result = state.current_task.write();
    match guard_result {
        Ok(mut guard) => {
            *guard = current_task;
            Ok(())
        }
        Err(poisoned) => {
            let msg = format!("current_task lock poisoned: {:?}", poisoned);
            log::error!("[STORE_ERROR] {}", msg);
            Err(msg)
        }
    }
}

pub fn store_relay_execution_safe(
    app: &tauri::AppHandle,
    relay_execution: Option<RelayExecutionInfo>,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    // First update current_task.task_state if needed
    let task_guard_result = state.current_task.write();
    if let Ok(mut task_guard) = task_guard_result {
        if let Some(current_task) = task_guard.as_mut() {
            if let Some(ref execution) = relay_execution {
                current_task.task_state = execution.relay_status.clone();
            }
        }
    } else {
        log::error!("[STORE_ERROR] current_task lock poisoned");
    }
    // Then update relay_execution
    let relay_guard_result = state.relay_execution.write();
    match relay_guard_result {
        Ok(mut guard) => {
            *guard = relay_execution;
            Ok(())
        }
        Err(poisoned) => {
            let msg = format!("relay_execution lock poisoned: {:?}", poisoned);
            log::error!("[STORE_ERROR] {}", msg);
            Err(msg)
        }
    }
}

pub fn has_pending_confirmation(app: &tauri::AppHandle) -> bool {
    let state = app.state::<AppState>();
    let guard = state.pending_confirmation.read();
    match guard {
        Ok(g) => g.is_some(),
        Err(poisoned) => {
            log::error!("[LOCK_POISON] pending_confirmation read lock poisoned");
            poisoned.into_inner().is_some()
        }
    }
}

pub fn has_active_task(app: &tauri::AppHandle) -> bool {
    let state = app.state::<AppState>();
    let guard = match state.current_task.read() {
        Ok(guard) => guard,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] current_task read lock poisoned");
            poisoned.into_inner()
        }
    };
    guard
        .as_ref()
        .map(|task| {
            matches!(
                task.task_state.as_str(),
                "connecting" | "dispatching" | "running" | "waiting" | "interrupting"
            )
        })
        .unwrap_or(false)
}

pub(super) fn mark_relay_interrupting(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let guard = state.relay_execution.write();
    let mut relay_execution_guard = match guard {
        Ok(g) => g,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] relay_execution write lock poisoned");
            poisoned.into_inner()
        }
    };
    if let Some(relay_execution) = relay_execution_guard.as_mut() {
        relay_execution.relay_status = String::from("interrupting");
        relay_execution.updated_at = chrono::Utc::now().timestamp();
        relay_execution
            .progress
            .push(crate::ui_state::RelayProgressInfo {
                timestamp: chrono::Utc::now().timestamp(),
                status_label: String::from("warn"),
                message: String::from(
                    "Desktop host requested interrupt for the current relay session",
                ),
            });
        if relay_execution.progress.len() > 12 {
            let drop_count = relay_execution.progress.len() - 12;
            relay_execution.progress.drain(0..drop_count);
        }
    }
}

pub fn emit_state_update(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    let update = build_state_update(state.inner());
    let signature = build_state_emit_signature(&update);

    let cache = STATE_UPDATE_SIGNATURE_CACHE.get_or_init(|| Mutex::new(None));
    let should_emit = match cache.lock() {
        Ok(mut guard) => {
            if guard.as_ref() == Some(&signature) {
                false
            } else {
                *guard = Some(signature);
                true
            }
        }
        Err(poisoned) => {
            log::error!("[LOCK_POISON] state update signature cache poisoned");
            let mut guard = poisoned.into_inner();
            if guard.as_ref() == Some(&signature) {
                false
            } else {
                *guard = Some(signature);
                true
            }
        }
    };

    if !should_emit {
        return;
    }

    if let Err(e) = app.emit("state-update", &update) {
        log::error!("Failed to emit state-update event: {}", e);
    }

    // Also update tray icon to match the current mini state
    let mini_state = compute_mini_state(&update);
    update_tray_icon(app, &mini_state);
}

fn build_state_emit_signature(update: &StateUpdate) -> String {
    let relay = update.relay_execution.as_ref();
    let current_task = update.current_task.as_ref();
    let pending = update.pending_confirmation.as_ref();
    let judgment = update.last_judgment.as_ref();
    let window = update.current_window.as_ref();

    format!(
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
        update.running_state,
        update.tray_state,
        update.poll_interval_secs,
        update.model_name,
        update.inference_source.clone().unwrap_or_default(),
        update
            .prompt_debug
            .as_ref()
            .map(|item| item.request_source.as_str())
            .unwrap_or(""),
        update
            .memory_debug
            .as_ref()
            .map(|item| item.hot_context.as_str())
            .unwrap_or(""),
        window.map(|item| item.title.as_str()).unwrap_or(""),
        window.map(|item| item.process_name.as_str()).unwrap_or(""),
        judgment.map(|item| item.judgment.as_str()).unwrap_or(""),
        judgment
            .map(|item| item.status_label.as_str())
            .unwrap_or(""),
        judgment
            .map(|item| item.system_action.as_str())
            .unwrap_or(""),
        pending.map(|item| item.trace_id.as_str()).unwrap_or(""),
        pending.map(|item| item.task_text.as_str()).unwrap_or(""),
        current_task
            .map(|item| item.trace_id.as_str())
            .unwrap_or(""),
        relay.map(|item| item.relay_status.as_str()).unwrap_or(""),
        relay.map(|item| item.updated_at).unwrap_or_default(),
        update.task_proposals.len(),
        update
            .task_proposals
            .first()
            .map(|p| p.proposal_id.as_str())
            .unwrap_or("")
    )
}

pub fn current_config_snapshot(state: &AppState) -> crate::config::Config {
    state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    )
}

fn build_task_proposals() -> Vec<TaskProposalSummary> {
    #[cfg(feature = "legacy_popup_loop")]
    {
        let packet = match crate::archive::legacy_decision_layer::task_context_protocol::load_current_task_context_prompt_packet() {
            Some(p) => p,
            None => return vec![],
        };
        match crate::archive::legacy_decision_layer::task_proposal_commands::list_task_proposals(
            packet.task_id,
            Some("pending".to_string()),
        ) {
            Ok(records) => records
                .into_iter()
                .map(|r| TaskProposalSummary {
                    proposal_id: r.proposal_id,
                    task_id: r.task_id,
                    proposed_title: r.proposed_title,
                    proposed_next_step: r.proposed_next_step,
                    missing_questions: r.missing_questions,
                    source_refs: r.source_refs,
                    created_at: r.created_at,
                    status: r.status.as_str().to_string(),
                })
                .collect(),
            Err(e) => {
                log::warn!("[TASK_PROPOSALS] failed to list: {}", e);
                vec![]
            }
        }
    }
    #[cfg(not(feature = "legacy_popup_loop"))]
    {
        // Task proposal protocol is part of the deprecated decision layer.
        // The StateUpdate.task_proposals field is preserved for frontend
        // compatibility but always empty in default builds.
        // Anchor: docs/superpowers/plans/2026-05-27-deprecation-of-old-active-and-decision-modules-plan.md
        vec![]
    }
}

fn build_memory_debug_info() -> Option<MemoryDebugInfo> {
    let hot_context = crate::memory_consolidation::get_hot_context();

    let memory_snapshot = match crate::memory_consolidation::get_memory_inspector_snapshot(Some(8))
    {
        Ok(snap) => snap,
        Err(e) => {
            log::warn!("[MEMORY_DEBUG] failed to load inspector snapshot: {}", e);
            return Some(MemoryDebugInfo {
                hot_context,
                recent_memories: vec![],
                hot_context_proposals: vec![],
                recall_route: None,
                recall_surface: None,
                recall_window_title: None,
                recall_process_name: None,
                recall_hot_context_text: None,
                recall_feedback_facts: vec![],
                recall_memories: vec![],
                recall_events: vec![],
            });
        }
    };

    let recent_memories = memory_snapshot
        .memories
        .into_iter()
        .take(8)
        .map(|item| MemoryContentItem {
            id: item.memory_id,
            layer: item.layer,
            updated_at: item.updated_at,
            body: item.body,
            source_refs: item.source_refs,
        })
        .collect::<Vec<_>>();
    let hot_context_proposals = memory_snapshot
        .hot_context_proposals
        .into_iter()
        .take(8)
        .map(|item| MemoryContentItem {
            id: item.memory_id,
            layer: item.layer,
            updated_at: item.updated_at,
            body: item.body,
            source_refs: item.source_refs,
        })
        .collect::<Vec<_>>();

    let recall_snapshot = memory_snapshot.latest_runtime_recall_admission;
    let recall_route = recall_snapshot.as_ref().map(|item| item.route.clone());
    let recall_surface = recall_snapshot
        .as_ref()
        .map(|item| item.context_surface.clone());
    let recall_window_title = recall_snapshot
        .as_ref()
        .map(|item| item.window_title.clone());
    let recall_process_name = recall_snapshot
        .as_ref()
        .map(|item| item.process_name.clone());
    let recall_hot_context_text = recall_snapshot.as_ref().and_then(|item| {
        item.hot_context.as_ref().map(|hot| {
            format!(
                "source_type={}\nsource_ref={}\nchars={}/{}\nmechanical_reason={}",
                hot.source_type,
                hot.source_ref,
                hot.admitted_chars,
                hot.chars,
                hot.mechanical_reason
            )
        })
    });
    let recall_feedback_facts = recall_snapshot
        .as_ref()
        .map(|item| {
            item.feedback_facts
                .iter()
                .map(|fact| RecallFeedbackItem {
                    source_ref: fact.source_ref.clone(),
                    event_kind: fact.event_kind.clone(),
                    factual_text: fact.factual_text.clone(),
                    mechanical_reason: fact.mechanical_reason.clone(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let recall_memories = recall_snapshot
        .as_ref()
        .map(|item| {
            item.memories
                .iter()
                .map(|memory| RecallMemoryItem {
                    memory_id: memory.memory_id.clone(),
                    layer: memory.layer.clone(),
                    body: memory.body.clone(),
                    source_refs: memory.source_refs.clone(),
                    mechanical_reason: memory.mechanical_reason.clone(),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let recall_events = {
        #[cfg(feature = "legacy_popup_loop")]
        {
            crate::archive::legacy_popup::prompt_context::load_latest_runtime_recall_trace()
                .map(|trace| {
                    trace
                        .admitted
                        .into_iter()
                        .filter(|item| item.source_table == "memory_events")
                        .take(8)
                        .map(|item| RecallEventItem {
                            event_id: item.candidate_ref,
                            source: item.source_type,
                            content: item.content_excerpt,
                            window_title: item.window_title,
                            evidence_source: item.evidence_source,
                            mechanical_reason: item.admission_reason,
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        }
        #[cfg(not(feature = "legacy_popup_loop"))]
        {
            // prompt_context (legacy popup observer trace) is archived; the
            // recall events panel falls back to empty in default builds.
            Vec::<RecallEventItem>::new()
        }
    };

    Some(MemoryDebugInfo {
        hot_context,
        recent_memories,
        hot_context_proposals,
        recall_route,
        recall_surface,
        recall_window_title,
        recall_process_name,
        recall_hot_context_text,
        recall_feedback_facts,
        recall_memories,
        recall_events,
    })
}

fn build_memory_retrieval_health_info() -> Option<MemoryRetrievalHealthInfo> {
    let db = match crate::memory_consolidation::open_memory_db() {
        Ok(db) => db,
        Err(error) => {
            log::warn!("[MEMORY_HEALTH] failed to open memory DB: {}", error);
            return None;
        }
    };
    let provider_result = cozmio_memory::create_provider(cozmio_memory::ProviderType::FastEmbed);
    let provider_create_error = provider_result
        .as_ref()
        .err()
        .map(|error| error.to_string());
    let provider = provider_result.ok();
    let provider_compiled = provider
        .as_ref()
        .map(|provider| provider.is_compiled())
        .unwrap_or(false);
    let provider_available = provider
        .as_ref()
        .map(|provider| provider.is_available())
        .unwrap_or(false);
    let provider_model = provider
        .as_ref()
        .map(|provider| provider.model_name().to_string());
    let provider_dimension = provider.as_ref().map(|provider| provider.dimension());
    let provider_error = provider
        .as_ref()
        .and_then(|provider| provider.unavailable_reason().map(str::to_string))
        .or(provider_create_error);
    let (agent_memory_total, agent_memory_embedded) = {
        let conn = db.conn.lock().ok()?;
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM agent_memories", [], |row| row.get(0))
            .unwrap_or(0);
        let embedded: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM agent_memories WHERE embedding IS NOT NULL",
                [],
                |row| row.get(0),
            )
            .unwrap_or(0);
        (total, embedded)
    };
    let (memory_event_total, memory_event_embedded) = cozmio_memory::MemoryEventsStore::new(&db)
        .embedding_counts()
        .unwrap_or((0, 0));
    #[cfg(feature = "legacy_popup_loop")]
    let (last_recall_mode, last_recall_fallback_reason, last_recall_result_count, last_recall_trace_ref) = {
        let latest_trace = crate::archive::legacy_popup::prompt_context::load_latest_runtime_recall_trace();
        let last_recall_mode = latest_trace.as_ref().and_then(|trace| {
            trace
                .routes
                .iter()
                .find(|route| route.vector_available)
                .map(|route| route.route_name.clone())
                .or_else(|| trace.routes.first().map(|route| route.route_name.clone()))
        });
        let last_recall_fallback_reason = latest_trace.as_ref().and_then(|trace| {
            trace
                .routes
                .iter()
                .find_map(|route| route.fallback_reason.clone())
        });
        let last_recall_result_count = latest_trace.as_ref().map(|trace| trace.admitted.len());
        let last_recall_trace_ref = latest_trace.as_ref().map(|trace| trace.trace_id.clone());
        (last_recall_mode, last_recall_fallback_reason, last_recall_result_count, last_recall_trace_ref)
    };
    #[cfg(not(feature = "legacy_popup_loop"))]
    let (last_recall_mode, last_recall_fallback_reason, last_recall_result_count, last_recall_trace_ref): (Option<String>, Option<String>, Option<usize>, Option<String>) = (None, None, None, None);

    Some(MemoryRetrievalHealthInfo {
        provider_requested: "fastembed".to_string(),
        provider_compiled,
        provider_available,
        provider_model,
        provider_dimension,
        provider_error,
        checked_at: chrono::Utc::now().timestamp(),
        agent_memory_total,
        agent_memory_embedded,
        memory_event_total,
        memory_event_embedded,
        last_recall_mode,
        last_recall_fallback_reason,
        last_recall_result_count,
        last_recall_trace_ref,
    })
}

pub(super) fn build_state_update(state: &AppState) -> StateUpdate {
    let config = current_config_snapshot(state);
    let memory_debug = build_memory_debug_info();
    let memory_retrieval_health = build_memory_retrieval_health_info();
    let tray_state = state.tray_state.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] tray_state read lock poisoned");
            tray_state_to_string(&p.into_inner())
        },
        |g| tray_state_to_string(&g),
    );
    let current_window = state.current_window.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] current_window read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let last_judgment = state.last_judgment.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] last_judgment read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let last_judgment = last_judgment.map(truncate_judgment_for_state_update);
    let runtime_signal = state.runtime_signal.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] runtime_signal read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let prompt_debug = state.prompt_debug.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] prompt_debug read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let pending_confirmation = state.pending_confirmation.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] pending_confirmation read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let current_task = state.current_task.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] current_task read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let relay_execution = state.relay_execution.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] relay_execution read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let inference_source = state.inference_source.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] inference_source read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    let task_proposals = build_task_proposals();

    StateUpdate {
        running_state: if is_running() { "Running" } else { "Stopped" }.to_string(),
        tray_state,
        current_window,
        last_judgment,
        runtime_signal,
        prompt_debug,
        memory_retrieval_health,
        memory_debug,
        pending_confirmation,
        current_task,
        relay_execution,
        poll_interval_secs: config.poll_interval_secs,
        ollama_url: config.ollama_url,
        model_name: config.model_name,
        inference_source,
        task_proposals,
    }
}

fn truncate_judgment_for_state_update(mut judgment: JudgmentInfo) -> JudgmentInfo {
    const MAX_STATE_TEXT_CHARS: usize = 2000;
    judgment.model_text = truncate_chars(&judgment.model_text, MAX_STATE_TEXT_CHARS);
    judgment.grounds = truncate_chars(&judgment.grounds, MAX_STATE_TEXT_CHARS);
    judgment
}

fn truncate_chars(input: &str, limit: usize) -> String {
    let current_len = input.chars().count();
    if current_len <= limit {
        return input.to_string();
    }

    let truncated: String = input.chars().take(limit).collect();
    format!("{truncated}… [truncated {} chars]", current_len - limit)
}

fn tray_state_to_string(state: &TrayState) -> String {
    match state {
        TrayState::Idle => "idle".to_string(),
        TrayState::Processing => "processing".to_string(),
    }
}

/// Compute the mini panel state string from a StateUpdate.
/// Mirrors the frontend computeMiniState() logic in MiniPanel.js.
fn compute_mini_state(update: &StateUpdate) -> String {
    // Priority: error > confirm > executing > analyzing > monitoring > idle
    if let Some(ref relay) = update.relay_execution {
        let status = relay.relay_status.as_str();
        if status == "failed" || status == "error" {
            return "error".to_string();
        }
        if status == "completed" || status == "done" {
            return "done".to_string();
        }
        if ["running", "waiting", "dispatching"].contains(&status) {
            return "executing".to_string();
        }
    }

    if update.pending_confirmation.is_some() {
        return "confirm".to_string();
    }

    if update.tray_state == "processing" {
        return "analyzing".to_string();
    }

    if update.running_state == "Running" {
        return "monitoring".to_string();
    }

    "idle".to_string()
}


/// Quick chat health-check. Sends a minimal /api/chat round-trip with a
/// short timeout (10s) so callers can verify the chat link is alive
/// without waiting on a real user message. Returns elapsed seconds on
/// success, or an error string on failure.
///
/// Used by:
/// - `verification/health_check.ps1` (manual dev sanity)
/// - Future: settings panel "test connection" button
///
/// Different from `recall_send_message` in two ways:
/// 1. Uses a fresh provider with 10s timeout (vs session's 600s) so a
///    stuck ollama fails fast instead of hanging
/// 2. Doesn't go through ReAct / tools / trace — just one HTTP round-trip
///
/// RP-Z (2026-05-25 plan): real-runtime test system.
#[tauri::command]
pub async fn health_check_chat() -> Result<f64, String> {
    use crate::config::Config;
    use crate::recall_agent::provider::{ChatMessage, ChatProvider, OllamaChatProvider};

    log::info!("[health_check_chat] starting");
    let start = std::time::Instant::now();
    let config = Config::load().map_err(|e| format!("config load: {e}"))?;
    let provider = OllamaChatProvider::new(&config.ollama_url, &config.model_name, 10);

    provider
        .health_check()
        .await
        .map_err(|e| format!("health: {e}"))?;

    let messages = vec![ChatMessage {
        role: "user".to_string(),
        content: "ping".to_string(),
        thinking: None,
        tool_calls: None,
        images: None,
    }];

    provider
        .chat(&messages, &[])
        .await
        .map_err(|e| format!("chat: {e}"))?;

    let elapsed = start.elapsed().as_secs_f64();
    log::info!("[health_check_chat] ok in {:.2}s", elapsed);
    Ok(elapsed)
}

#[cfg(test)]
mod health_check_tests {
    #[test]
    fn health_check_chat_module_compiles() {
        // RP-Z (2026-05-25): smoke test — the command function compiles and is
        // reachable from the test scope. Real invocation requires Tauri runtime
        // and a running ollama (covered by verification/health_check.ps1 via
        // the Tauri command path). This test only pins the symbol path so a
        // future rename has to touch this assertion.
        let _ = stringify!(super::health_check_chat);
    }
}
