mod config_commands;
mod iteration_commands;
mod model_commands;
mod observer_commands;
mod relay_commands;
mod session_commands;
mod state_commands;
mod task_commands;
mod update_commands;

#[cfg(test)]
mod tests;

// Re-export all sub-module public items
#[allow(unused_imports)]
pub use config_commands::*;
#[allow(unused_imports)]
pub use iteration_commands::*;
#[allow(unused_imports)]
pub use model_commands::*;
#[allow(unused_imports)]
pub use observer_commands::*;
#[allow(unused_imports)]
pub use relay_commands::*;
pub use session_commands::*;
pub use state_commands::*;
#[allow(unused_imports)]
pub use task_commands::*;
#[allow(unused_imports)]
pub use update_commands::*;

use crate::app_running::{is_running, set_running};
use crate::config::Config;
use crate::logging::{ActionLogger, ActionRecord};
use crate::relay_bridge::{self, send_inference_request_with_context, RelayDispatchRequest};
use crate::tray::update_tray_icon;
use crate::tray::{TrayIcon, TrayState};
use crate::ui_state::{
    CurrentTaskInfo, JudgmentInfo, MemoryContentItem, MemoryDebugInfo, MemoryRetrievalHealthInfo,
    PendingConfirmationInfo, PromptDebugInfo, RecallEventItem, RecallFeedbackItem,
    RecallMemoryItem, RelayExecutionInfo, RuntimeSignalInfo, StateUpdate, WindowInfo,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use tauri::{Emitter, Manager, State};

/// Represents a single execution session built from ledger records
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExecutionSession {
    pub session_id: String,
    pub trace_id: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub task_summary: String,
    pub status: String, // "pending" | "running" | "completed" | "failed"
    pub progress_count: u32,
    pub result_summary: Option<String>,
}

/// A single progress event within a session
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProgressEvent {
    pub timestamp: i64,
    pub event_type: String,
    #[serde(alias = "level")]
    pub status_label: String,
    pub message: String,
}

/// Application global state managed by Tauri
pub struct AppState {
    pub config: RwLock<Config>,
    pub logger: ActionLogger,
    pub tray_state: RwLock<TrayState>,
    pub tray_handle: RwLock<Option<TrayIcon>>,
    pub current_window: RwLock<Option<WindowInfo>>,
    pub last_judgment: RwLock<Option<JudgmentInfo>>,
    pub runtime_signal: RwLock<Option<RuntimeSignalInfo>>,
    pub prompt_debug: RwLock<Option<PromptDebugInfo>>,
    pub memory_debug: RwLock<Option<MemoryDebugInfo>>,
    pub pending_confirmation: RwLock<Option<PendingConfirmationInfo>>,
    pub current_task: RwLock<Option<CurrentTaskInfo>>,
    pub relay_execution: RwLock<Option<RelayExecutionInfo>>,
    /// Source label for last inference result: "Local Agent Box" or "Local Mock"
    pub inference_source: RwLock<Option<String>>,
    pub update_state: RwLock<crate::updater::UpdateState>,
    #[cfg(feature = "legacy_popup_loop")]
    pub ledger_manager: crate::archive::legacy_ledger::ledger::LedgerManager,
}

unsafe impl Send for AppState {}
unsafe impl Sync for AppState {}

impl AppState {
    pub fn new() -> Self {
        #[cfg(feature = "legacy_popup_loop")]
        let ledger_manager = {
            let ledger_base = dirs::data_dir()
                .unwrap_or_else(|| std::env::temp_dir())
                .join("cozmio")
                .join("ledger");
            crate::archive::legacy_ledger::ledger::LedgerManager::new(ledger_base)
                .expect("Failed to initialize ledger manager")
        };
        let initial_config = match Config::load() {
            Ok(config) => config,
            Err(error) => {
                log::error!(
                    "[CONFIG] Failed to load persisted config for AppState, falling back to defaults: {}",
                    error
                );
                Config::default()
            }
        };
        Self {
            config: RwLock::new(initial_config),
            logger: ActionLogger::new(),
            tray_state: RwLock::new(TrayState::default()),
            tray_handle: RwLock::new(None),
            current_window: RwLock::new(None),
            last_judgment: RwLock::new(None),
            runtime_signal: RwLock::new(None),
            prompt_debug: RwLock::new(None),
            memory_debug: RwLock::new(None),
            pending_confirmation: RwLock::new(None),
            current_task: RwLock::new(None),
            relay_execution: RwLock::new(None),
            inference_source: RwLock::new(None),
            update_state: RwLock::new(crate::updater::UpdateState::None),
            #[cfg(feature = "legacy_popup_loop")]
            ledger_manager,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Get the current configuration
#[tauri::command]
pub fn get_config(state: State<AppState>) -> Result<Config, String> {
    state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            Ok(p.into_inner().clone())
        },
        |g| Ok(g.clone()),
    )
}

/// Save the configuration
#[tauri::command]
pub fn save_config(
    app: tauri::AppHandle,
    state: State<AppState>,
    config: Config,
) -> Result<(), String> {
    let saved_config = config.clone();
    saved_config.save()?;
    match state.config.write() {
        Ok(mut guard) => *guard = saved_config,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] config write lock poisoned, recovering");
            *poisoned.into_inner() = config;
        }
    }
    emit_state_update(&app);
    Ok(())
}

/// Get action history with optional limit
#[tauri::command]
pub fn get_history(
    state: State<AppState>,
    limit: Option<usize>,
) -> Result<Vec<ActionRecord>, String> {
    let limit = limit.unwrap_or(100);
    state.logger.get_recent(limit)
}

/// Clear all action history
#[tauri::command]
pub fn clear_history(state: State<AppState>) -> Result<(), String> {
    state.logger.clear()
}

/// Get the current tray state
#[tauri::command]
pub fn get_tray_state(state: State<AppState>) -> Result<TrayState, String> {
    Ok(*state.tray_state.read().unwrap())
}

/// Set the tray state
#[tauri::command]
pub fn set_tray_state(state: State<AppState>, new_state: TrayState) -> Result<(), String> {
    *state.tray_state.write().unwrap() = new_state;
    Ok(())
}

/// Start the running state
#[tauri::command]
pub fn start_running(app: tauri::AppHandle) -> Result<String, String> {
    set_running(true);
    crate::runtime_state::record_running_state();
    let _ = app.emit("running-state-changed", "Running");
    emit_state_update(&app);
    Ok("Running".to_string())
}

/// Stop the running state
#[tauri::command]
pub fn stop_running(app: tauri::AppHandle) -> Result<String, String> {
    set_running(false);
    // Reset tray state so UI doesn't show stale "processing"
    {
        let state = app.state::<AppState>();
        *state.tray_state.write().unwrap() = TrayState::Idle;
    }
    crate::runtime_state::record_running_state();
    let _ = app.emit("running-state-changed", "Stopped");
    emit_state_update(&app);
    Ok("Stopped".to_string())
}

/// Get the current running state
#[tauri::command]
pub fn get_running_state() -> String {
    if is_running() { "Running" } else { "Stopped" }.to_string()
}

/// Show the main window and focus it
#[tauri::command]
pub fn show_main_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Hide the main window
#[tauri::command]
pub fn hide_main_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Get the current runtime state
#[tauri::command]
pub fn get_runtime_state() -> Result<crate::runtime_state::RuntimeState, String> {
    Ok(crate::runtime_state::read_state())
}

/// Get the current UI snapshot, including cached window and judgment data.
#[tauri::command]
pub fn get_ui_state(state: State<AppState>) -> Result<StateUpdate, String> {
    Ok(build_state_update(state.inner()))
}

#[tauri::command]
pub fn confirm_pending_task(app: tauri::AppHandle) -> Result<String, String> {
    let pending = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    }
    .ok_or_else(|| String::from("No pending confirmation task"))?;

    store_pending_confirmation(&app, None);
    crate::notification_manager::clear_pending_notification();

    // Step 1: Send inference request to Box Worker via Relay
    // This uses the new REQ_INFERENCE (type 7) path for Box model inference
    let trace_id = pending.trace_id.clone();
    let window_title = pending.source_window.clone();
    let process_name = pending.source_process.clone();

    crate::experience_recorder::record_popup_user_action(
        "popup_confirmed",
        &trace_id,
        &window_title,
        &process_name,
        &pending.task_text,
    );

    log::info!(
        "Confirm pending task - sending inference to Box Worker, trace_id={}",
        trace_id
    );

    match send_inference_request_with_context(
        &trace_id,
        &window_title,
        &process_name,
        &[], // recent_actions empty for now
        Some(&pending.task_text),
        pending.runtime_context.as_deref(),
        120, // timeout 120s
    ) {
        Ok(result) => {
            // Box inference succeeded - dispatch payload_text via relay
            // so Claude Code/execution side receives it and can perform real actions
            log::info!(
                "Box inference succeeded trace_id={}, dispatching payload_text via relay (length={})",
                trace_id,
                result.payload_text.len()
            );

            // Store inference source label so UI shows "Local Agent Box"
            {
                let state = app.state::<AppState>();
                *state.inference_source.write().unwrap() = Some(String::from("Local Agent Box"));
            }

            // Build relay dispatch request using Box's payload_text as the task text
            store_current_task(
                &app,
                Some(CurrentTaskInfo {
                    trace_id: trace_id.clone(),
                    task_text: result.payload_text.clone(),
                    source_window: pending.source_window.clone(),
                    source_process: pending.source_process.clone(),
                    created_at: pending.created_at,
                    task_state: String::from("dispatching"),
                }),
            );
            store_relay_execution(&app, None);

            let request = RelayDispatchRequest::from_task_text_with_context(
                &trace_id,
                &result.payload_text, // Use Box-generated payload_text as the task
                &pending.source_window,
                &pending.source_process,
                pending.runtime_context.as_deref(),
            );

            match relay_bridge::dispatch_confirmed_intervention(app.clone(), request) {
                Ok(session_id) => {
                    log::info!(
                        "Box payload_text dispatched via relay session={} for trace_id={}",
                        session_id,
                        trace_id
                    );
                    store_last_judgment(
                        &app,
                        Some(JudgmentInfo {
                            judgment: String::from("CONTINUE"),
                            model_text: result.payload_text.clone(),
                            status_label: String::from("CONTINUE"),
                            confidence_score: 0.0,
                            grounds: format!("Box inference for trace_id={}", trace_id),
                            system_action: format!("box-inference:relay:{session_id}"),
                            recent_window_activity: None,
                        }),
                    );
                    log_task_action(
                        &app,
                        ActionRecord {
                            timestamp: chrono::Utc::now().timestamp(),
                            trace_id: Some(trace_id.clone()),
                            session_id: Some(session_id.clone()),
                            window_title: pending.source_window,
                            judgment: String::from("CONTINUE"),
                            model_text: format!(
                                "box inference dispatched relay session={}",
                                session_id
                            ),
                            status_label: String::from("CONTINUE"),
                            confidence_score: 0.0,
                            grounds: String::from("Box inference result"),
                            system_action: String::from("box-inference"),
                            content_text: Some(pending.task_text),
                            result_text: Some(result.payload_text),
                            error_text: result.error,
                            user_feedback: None,
                            model_name: None,
                            captured_at: None,
                            call_started_at: None,
                            call_duration_ms: None,
                            request_source: None,
                            has_image: None,
                            http_status: None,
                            transport_error: None,
                        },
                    );
                    emit_state_update(&app);
                    Ok(session_id)
                }
                Err(e) => {
                    log::error!("Failed to dispatch Box payload_text: {}", e);
                    store_current_task_state(&app, "dispatch_error");
                    store_last_judgment(
                        &app,
                        Some(JudgmentInfo {
                            judgment: String::from("CONTINUE"),
                            model_text: result.payload_text.clone(),
                            status_label: String::from("ERROR"),
                            confidence_score: 0.0,
                            grounds: format!(
                                "Box inference succeeded but relay dispatch failed: {}",
                                e
                            ),
                            system_action: String::from("box-inference:dispatch-error"),
                            recent_window_activity: None,
                        }),
                    );
                    log_task_action(
                        &app,
                        ActionRecord {
                            timestamp: chrono::Utc::now().timestamp(),
                            trace_id: Some(trace_id.clone()),
                            session_id: None,
                            window_title: pending.source_window.clone(),
                            judgment: String::from("CONTINUE"),
                            model_text: String::from(
                                "box inference succeeded but relay dispatch failed",
                            ),
                            status_label: String::from("ERROR"),
                            confidence_score: 0.0,
                            grounds: format!(
                                "Box inference succeeded but relay dispatch failed: {}",
                                e
                            ),
                            system_action: String::from("box-inference:dispatch-error"),
                            content_text: Some(result.payload_text.clone()),
                            result_text: None,
                            error_text: Some(e.clone()),
                            user_feedback: None,
                            model_name: None,
                            captured_at: None,
                            call_started_at: None,
                            call_duration_ms: None,
                            request_source: None,
                            has_image: None,
                            http_status: None,
                            transport_error: None,
                        },
                    );
                    emit_state_update(&app);
                    Err(e)
                }
            }
        }
        Err(inference_err) => {
            // Box inference failed - fall back to relay dispatch
            log::warn!(
                "Box inference failed for trace_id={}, falling back to relay dispatch: {}",
                trace_id,
                inference_err
            );

            // Store inference source label so UI shows "Local Mock" on failure
            {
                let state = app.state::<AppState>();
                *state.inference_source.write().unwrap() = Some(String::from("Local Mock"));
            }

            // Proceed with relay dispatch as fallback
            store_current_task(
                &app,
                Some(CurrentTaskInfo {
                    trace_id: trace_id.clone(),
                    task_text: pending.task_text.clone(),
                    source_window: pending.source_window.clone(),
                    source_process: pending.source_process.clone(),
                    created_at: pending.created_at,
                    task_state: String::from("dispatching"),
                }),
            );
            store_relay_execution(&app, None);

            let request = RelayDispatchRequest::from_task_text_with_context(
                &trace_id,
                &pending.task_text,
                &pending.source_window,
                &pending.source_process,
                pending.runtime_context.as_deref(),
            );

            match relay_bridge::dispatch_confirmed_intervention(app.clone(), request) {
                Ok(session_id) => {
                    log::info!(
                        "Desktop user confirmed task, relay session started session={} window='{}' process='{}'",
                        session_id,
                        pending.source_window,
                        pending.source_process
                    );
                    store_last_judgment(
                        &app,
                        Some(JudgmentInfo {
                            judgment: String::from("CONTINUE"),
                            model_text: pending.task_text.clone(),
                            status_label: String::from("CONTINUE"),
                            confidence_score: 0.0,
                            grounds: format!("Manual confirm for trace_id={}", trace_id),
                            system_action: format!("relay-dispatched:{session_id}"),
                            recent_window_activity: None,
                        }),
                    );
                    log_task_action(
                        &app,
                        ActionRecord {
                            timestamp: chrono::Utc::now().timestamp(),
                            trace_id: Some(trace_id.clone()),
                            session_id: Some(session_id.clone()),
                            window_title: pending.source_window,
                            judgment: String::from("CONTINUE"),
                            model_text: String::from("manual confirm dispatched relay"),
                            status_label: String::from("CONTINUE"),
                            confidence_score: 0.0,
                            grounds: String::from("Manual confirm dispatch"),
                            system_action: String::from("relay-dispatched"),
                            content_text: Some(pending.task_text),
                            result_text: None,
                            error_text: None,
                            user_feedback: None,
                            model_name: None,
                            captured_at: None,
                            call_started_at: None,
                            call_duration_ms: None,
                            request_source: None,
                            has_image: None,
                            http_status: None,
                            transport_error: None,
                        },
                    );
                    emit_state_update(&app);
                    Ok(session_id)
                }
                Err(error) => {
                    store_current_task_state(&app, "dispatch_error");
                    store_last_judgment(
                        &app,
                        Some(JudgmentInfo {
                            judgment: String::from("CONTINUE"),
                            model_text: String::from("用户已确认，但 Relay 派发失败"),
                            status_label: String::from("ERROR"),
                            confidence_score: 0.0,
                            grounds: error.clone(),
                            system_action: String::from("relay-dispatch-error"),
                            recent_window_activity: None,
                        }),
                    );
                    log_task_action(
                        &app,
                        ActionRecord {
                            timestamp: chrono::Utc::now().timestamp(),
                            trace_id: Some(trace_id.clone()),
                            session_id: None,
                            window_title: pending.source_window.clone(),
                            judgment: String::from("CONTINUE"),
                            model_text: String::from("relay dispatch failed"),
                            status_label: String::from("ERROR"),
                            confidence_score: 0.0,
                            grounds: error.clone(),
                            system_action: String::from("relay-dispatch-error"),
                            content_text: Some(pending.task_text),
                            result_text: None,
                            error_text: Some(error.clone()),
                            user_feedback: None,
                            model_name: None,
                            captured_at: None,
                            call_started_at: None,
                            call_duration_ms: None,
                            request_source: None,
                            has_image: None,
                            http_status: None,
                            transport_error: None,
                        },
                    );
                    emit_state_update(&app);
                    Err(error)
                }
            }
        }
    }
}

#[tauri::command]
pub fn cancel_pending_task(app: tauri::AppHandle) -> Result<(), String> {
    let pending = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    };

    store_pending_confirmation(&app, None);
    crate::notification_manager::clear_pending_notification();
    if let Some(task) = pending {
        let task_text = task.task_text.clone();
        let source_window = task.source_window.clone();
        let source_process = task.source_process.clone();
        let trace_id = task.trace_id.clone();
        crate::experience_recorder::record_popup_user_action(
            "popup_cancelled",
            &trace_id,
            &source_window,
            &source_process,
            &task_text,
        );
        store_last_judgment(
            &app,
            Some(JudgmentInfo {
                judgment: String::from("USER_ACTION"),
                model_text: task_text.clone(),
                status_label: String::from("INFO"),
                confidence_score: 0.0,
                grounds: String::from("pending confirmation cancelled through UI"),
                system_action: String::from("cancelled"),
                recent_window_activity: None,
            }),
        );
        log_task_action(
            &app,
            ActionRecord {
                timestamp: chrono::Utc::now().timestamp(),
                trace_id: Some(task.trace_id),
                session_id: None,
                window_title: source_window,
                judgment: String::from("USER_ACTION"),
                model_text: String::from("user cancelled pending task"),
                status_label: String::from("INFO"),
                confidence_score: 0.0,
                grounds: String::from("pending confirmation cancelled through UI"),
                system_action: String::from("cancelled"),
                content_text: Some(task_text),
                result_text: None,
                error_text: None,
                user_feedback: Some(String::from("ui_cancelled")),
                model_name: None,
                captured_at: None,
                call_started_at: None,
                call_duration_ms: None,
                request_source: None,
                has_image: None,
                http_status: None,
                transport_error: None,
            },
        );
    }
    emit_state_update(&app);
    Ok(())
}

#[tauri::command]
pub fn dismiss_pending_task(app: tauri::AppHandle) -> Result<(), String> {
    let pending = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    };

    store_pending_confirmation(&app, None);
    crate::notification_manager::clear_pending_notification();
    if let Some(task) = pending {
        let task_text = task.task_text.clone();
        let source_window = task.source_window.clone();
        let source_process = task.source_process.clone();
        let trace_id = task.trace_id.clone();
        crate::experience_recorder::record_popup_user_action(
            "popup_dismissed",
            &trace_id,
            &source_window,
            &source_process,
            &task_text,
        );
        store_last_judgment(
            &app,
            Some(JudgmentInfo {
                judgment: String::from("USER_ACTION"),
                model_text: task_text.clone(),
                status_label: String::from("INFO"),
                confidence_score: 0.0,
                grounds: String::from("pending confirmation dismissed through UI"),
                system_action: String::from("dismissed"),
                recent_window_activity: None,
            }),
        );
        log_task_action(
            &app,
            ActionRecord {
                timestamp: chrono::Utc::now().timestamp(),
                trace_id: Some(task.trace_id),
                session_id: None,
                window_title: source_window,
                judgment: String::from("USER_ACTION"),
                model_text: String::from("user dismissed pending task"),
                status_label: String::from("INFO"),
                confidence_score: 0.0,
                grounds: String::from("pending confirmation dismissed through UI"),
                system_action: String::from("dismissed"),
                content_text: Some(task_text),
                result_text: None,
                error_text: None,
                user_feedback: Some(String::from("ui_dismissed")),
                model_name: None,
                captured_at: None,
                call_started_at: None,
                call_duration_ms: None,
                request_source: None,
                has_image: None,
                http_status: None,
                transport_error: None,
            },
        );
    }
    emit_state_update(&app);
    Ok(())
}

#[tauri::command]
pub fn confirm_pending_task_by_token(
    app: tauri::AppHandle,
    trace_id: String,
    token: String,
) -> Result<String, String> {
    log::info!(
        "confirm_pending_task_by_token action=confirm trace_id={} token={}",
        trace_id,
        token
    );
    let _notification =
        crate::notification_manager::consume_pending_notification(&trace_id, &token)?;

    let pending_task = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    }
    .ok_or_else(|| String::from("No pending confirmation task found"))?;

    if pending_task.trace_id != trace_id {
        log::warn!(
            "Pending confirmation trace mismatch app_state_trace_id={} protocol_trace_id={}",
            pending_task.trace_id,
            trace_id
        );
        return Err(String::from("Pending confirmation trace mismatch"));
    }

    crate::experience_recorder::record_popup_user_action(
        "popup_confirmed",
        &trace_id,
        &pending_task.source_window,
        &pending_task.source_process,
        &pending_task.task_text,
    );

    store_pending_confirmation(&app, None);
    store_current_task(
        &app,
        Some(CurrentTaskInfo {
            trace_id: pending_task.trace_id.clone(),
            task_text: pending_task.task_text.clone(),
            source_window: pending_task.source_window.clone(),
            source_process: pending_task.source_process.clone(),
            created_at: pending_task.created_at,
            task_state: String::from("dispatching"),
        }),
    );
    store_relay_execution(&app, None);

    let request = RelayDispatchRequest::from_task_text_with_context(
        &pending_task.trace_id,
        &pending_task.task_text,
        &pending_task.source_window,
        &pending_task.source_process,
        pending_task.runtime_context.as_deref(),
    );

    match relay_bridge::dispatch_confirmed_intervention(app.clone(), request) {
        Ok(session_id) => {
            log::info!(
                "Protocol confirm dispatched relay trace_id={} session_id={}",
                pending_task.trace_id,
                session_id
            );
            store_last_judgment(
                &app,
                Some(JudgmentInfo {
                    judgment: String::from("CONTINUE"),
                    model_text: pending_task.task_text.clone(),
                    status_label: String::from("CONTINUE"),
                    confidence_score: 0.0,
                    grounds: format!("Protocol confirm for trace_id={}", pending_task.trace_id),
                    system_action: format!("relay-dispatched:{}", session_id),
                    recent_window_activity: None,
                }),
            );
            log_task_action(
                &app,
                ActionRecord {
                    timestamp: chrono::Utc::now().timestamp(),
                    trace_id: Some(pending_task.trace_id),
                    session_id: Some(session_id.clone()),
                    window_title: pending_task.source_window,
                    judgment: String::from("CONTINUE"),
                    model_text: String::from("toast confirm dispatched relay"),
                    status_label: String::from("CONTINUE"),
                    confidence_score: 0.0,
                    grounds: String::from("System toast confirm"),
                    system_action: String::from("relay-dispatched"),
                    content_text: Some(pending_task.task_text),
                    result_text: None,
                    error_text: None,
                    user_feedback: None,
                    model_name: None,
                    captured_at: None,
                    call_started_at: None,
                    call_duration_ms: None,
                    request_source: None,
                    has_image: None,
                    http_status: None,
                    transport_error: None,
                },
            );
            emit_state_update(&app);
            Ok(session_id)
        }
        Err(error) => {
            store_current_task_state(&app, "dispatch_error");
            log_task_action(
                &app,
                ActionRecord {
                    timestamp: chrono::Utc::now().timestamp(),
                    trace_id: Some(trace_id.clone()),
                    session_id: None,
                    window_title: pending_task.source_window.clone(),
                    judgment: String::from("CONTINUE"),
                    model_text: String::from("toast confirm dispatch failed"),
                    status_label: String::from("ERROR"),
                    confidence_score: 0.0,
                    grounds: error.clone(),
                    system_action: String::from("relay-dispatch-error"),
                    content_text: Some(pending_task.task_text.clone()),
                    result_text: None,
                    error_text: Some(error.clone()),
                    user_feedback: None,
                    model_name: None,
                    captured_at: None,
                    call_started_at: None,
                    call_duration_ms: None,
                    request_source: None,
                    has_image: None,
                    http_status: None,
                    transport_error: None,
                },
            );
            store_last_judgment(
                &app,
                Some(JudgmentInfo {
                    judgment: String::from("CONTINUE"),
                    model_text: String::from("Protocol confirm failed"),
                    status_label: String::from("ERROR"),
                    confidence_score: 0.0,
                    grounds: error.clone(),
                    system_action: String::from("relay-dispatch-error"),
                    recent_window_activity: None,
                }),
            );
            emit_state_update(&app);
            Err(error)
        }
    }
}

#[tauri::command]
pub fn cancel_pending_task_by_token(
    app: tauri::AppHandle,
    trace_id: String,
    token: String,
) -> Result<(), String> {
    log::info!(
        "cancel_pending_task_by_token action=cancel trace_id={} token={}",
        trace_id,
        token
    );
    let _notification =
        crate::notification_manager::consume_pending_notification(&trace_id, &token)?;

    let pending_task = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    };

    store_pending_confirmation(&app, None);

    if let Some(task) = pending_task {
        if task.trace_id != trace_id {
            log::warn!(
                "Pending cancel trace mismatch app_state_trace_id={} protocol_trace_id={}",
                task.trace_id,
                trace_id
            );
            return Err(String::from("Pending confirmation trace mismatch"));
        }
        crate::experience_recorder::record_popup_user_action(
            "popup_cancelled",
            &trace_id,
            &task.source_window,
            &task.source_process,
            &task.task_text,
        );
        store_last_judgment(
            &app,
            Some(JudgmentInfo {
                judgment: String::from("CONTINUE"),
                model_text: task.task_text.clone(),
                status_label: String::from("CONTINUE"),
                confidence_score: 0.0,
                grounds: format!("Protocol cancel for trace_id={}", trace_id),
                system_action: String::from("cancelled_by_protocol"),
                recent_window_activity: None,
            }),
        );
        log_task_action(
            &app,
            ActionRecord {
                timestamp: chrono::Utc::now().timestamp(),
                trace_id: Some(trace_id),
                session_id: None,
                window_title: task.source_window,
                judgment: String::from("CONTINUE"),
                model_text: String::from("toast cancel dismissed dispatch"),
                status_label: String::from("CONTINUE"),
                confidence_score: 0.0,
                grounds: String::from("System toast cancel"),
                system_action: String::from("cancelled_by_protocol"),
                content_text: Some(task.task_text),
                result_text: None,
                error_text: None,
                user_feedback: Some(String::from("ui_cancelled")),
                model_name: None,
                captured_at: None,
                call_started_at: None,
                call_duration_ms: None,
                request_source: None,
                has_image: None,
                http_status: None,
                transport_error: None,
            },
        );
    }

    emit_state_update(&app);
    Ok(())
}

#[tauri::command]
pub fn interrupt_current_task(app: tauri::AppHandle) -> Result<(), String> {
    let relay_execution = {
        let state = app.state::<AppState>();
        let relay_execution = state.relay_execution.read().unwrap().clone();
        relay_execution
    };
    let session_id = relay_execution
        .as_ref()
        .and_then(|execution| execution.session_id.clone())
        .ok_or_else(|| String::from("No active relay session"))?;

    log::info!(
        "Desktop user requested interrupt for relay session {}",
        session_id
    );
    crate::experience_recorder::record_relay_dispatch(
        relay_execution
            .as_ref()
            .and_then(|execution| execution.trace_id.as_deref()),
        Some(&session_id),
        "user_interrupted_execution",
        "",
        "",
        "",
        Some("desktop user requested relay interrupt"),
    );
    store_current_task_state(&app, "interrupting");
    mark_relay_interrupting(&app);
    emit_state_update(&app);

    relay_bridge::interrupt_session(app.clone(), &session_id)
}

#[tauri::command]
pub fn run_relay_demo(app: tauri::AppHandle) -> Result<String, String> {
    let current_window = {
        let state = app.state::<AppState>();
        let current_window = state.current_window.read().unwrap().clone();
        current_window
    };

    let window_title = current_window
        .as_ref()
        .map(|window| window.title.as_str())
        .filter(|title| !title.trim().is_empty())
        .unwrap_or("[Manual Relay Demo]");
    let process_name = current_window
        .as_ref()
        .map(|window| window.process_name.as_str())
        .filter(|process| !process.trim().is_empty())
        .unwrap_or("cozmio.exe");
    let reason = String::from(
        "User requested a desktop-host Relay verification run from the Cozmio status panel.",
    );
    let runtime_context = {
        #[cfg(feature = "legacy_popup_loop")]
        {
            let state = app.state::<AppState>();
            crate::archive::legacy_popup::prompt_context::build_popup_context(
                &state.logger,
                window_title,
                process_name,
                "recent_window_activity_last_5m: unavailable",
            )
        }
        #[cfg(not(feature = "legacy_popup_loop"))]
        {
            // prompt_context popup builder is archived; relay demo passes the
            // bare reason through without the legacy popup framing.
            String::new()
        }
    };
    let request = RelayDispatchRequest::from_task_text_with_context(
        "",
        &reason,
        window_title,
        process_name,
        Some(&runtime_context),
    );
    log::info!(
        "Desktop relay demo confirmed from status panel window='{}' process='{}'",
        window_title,
        process_name
    );

    match relay_bridge::dispatch_confirmed_intervention(app.clone(), request) {
        Ok(session_id) => {
            store_last_judgment(
                &app,
                Some(JudgmentInfo {
                    judgment: String::from("CONTINUE"),
                    model_text: String::from("桌面端已确认并自动派发到 Relay"),
                    status_label: String::from("CONTINUE"),
                    confidence_score: 0.0,
                    grounds: reason,
                    system_action: format!("relay-dispatched:{session_id}"),
                    recent_window_activity: None,
                }),
            );
            emit_state_update(&app);
            Ok(session_id)
        }
        Err(error) => {
            store_last_judgment(
                &app,
                Some(JudgmentInfo {
                    judgment: String::from("CONTINUE"),
                    model_text: String::from("桌面端发起了 Relay 验证，但派发失败"),
                    status_label: String::from("CONTINUE"),
                    confidence_score: 0.0,
                    grounds: error.clone(),
                    system_action: String::from("relay-dispatch-error"),
                    recent_window_activity: None,
                }),
            );
            emit_state_update(&app);
            Err(error)
        }
    }
}

/// List available models from Ollama
#[tauri::command]
pub fn list_models() -> Result<Vec<String>, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    let url = config.ollama_url.clone();
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(5))
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(format!("{}/api/tags", url))
        .send()
        .map_err(|e| format!("Failed to connect to {}: {}", url, e))?;

    #[derive(serde::Deserialize)]
    struct TagsResponse {
        models: Vec<ModelInfo>,
    }
    #[derive(serde::Deserialize)]
    struct ModelInfo {
        name: String,
    }

    let tags: TagsResponse = response
        .json()
        .map_err(|e| format!("Failed to parse response: {}", e))?;

    Ok(tags.models.into_iter().map(|m| m.name).collect())
}

/// List available models from cloud API (OpenAI-compatible endpoint)
#[tauri::command]
pub fn list_cloud_models() -> Result<Vec<String>, String> {
    let config = Config::load().map_err(|e| e.to_string())?;
    if config.provider_type != "openai_compatible" {
        return Err("当前模型来源不是云端 API".to_string());
    }
    let endpoint = config.cloud_endpoint.trim().to_string();
    let api_key = config.cloud_api_key.trim().to_string();
    if endpoint.is_empty() || api_key.is_empty() {
        return Err("云端 API 地址或密钥为空".to_string());
    }
    let url = format!("{}/v1/models", endpoint.trim_end_matches('/'));
    let client = reqwest::blocking::Client::builder()
        .timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;

    let response = client
        .get(&url)
        .header("Authorization", format!("Bearer {}", api_key))
        .send()
        .map_err(|e| format!("连接 {} 失败: {}", url, e))?;

    if !response.status().is_success() {
        return Err(format!("API 返回错误: {}", response.status()));
    }

    #[derive(serde::Deserialize)]
    struct ModelsResponse {
        data: Vec<ModelItem>,
    }
    #[derive(serde::Deserialize)]
    struct ModelItem {
        id: String,
    }

    let models: ModelsResponse = response
        .json()
        .map_err(|e| format!("解析响应失败: {}", e))?;

    Ok(models.data.into_iter().map(|m| m.id).collect())
}

/// Send a verification toast with action buttons (for technical verification only)
#[tauri::command]
pub fn mini_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    match action.as_str() {
        "confirm" => {
            confirm_pending_task(app)?;
            Ok(())
        }
        "interrupt" => {
            interrupt_current_task(app)?;
            Ok(())
        }
        "toggle" => {
            if is_running() {
                set_running(false);
                // Reset tray state so UI doesn't show stale "processing"
                {
                    let state = app.state::<AppState>();
                    *state.tray_state.write().unwrap() = TrayState::Idle;
                }
                crate::runtime_state::record_running_state();
                let _ = app.emit("running-state-changed", "Stopped");
            } else {
                set_running(true);
                crate::runtime_state::record_running_state();
                let _ = app.emit("running-state-changed", "Running");
            }
            emit_state_update(&app);
            Ok(())
        }
        _ => Err(format!("unknown action: {}", action)),
    }
}

/// Get the current update state
#[tauri::command]
pub fn get_update_state(state: State<AppState>) -> Result<crate::updater::UpdateState, String> {
    Ok(state.update_state.read().unwrap().clone())
}

/// Get the application version baked into the binary.
#[tauri::command]
pub fn get_app_version() -> Result<String, String> {
    Ok(env!("CARGO_PKG_VERSION").to_string())
}

/// Trigger update check manually
#[tauri::command]
pub async fn check_for_updates(app_handle: tauri::AppHandle) -> Result<bool, String> {
    use crate::updater::{save_update_state, UpdateChecker};

    let current_version = env!("CARGO_PKG_VERSION").to_string();
    let checker = UpdateChecker::new(current_version.clone());
    let response = checker.check().await?;

    if response.needs_update {
        log::info!("Update available: {}", response.latest_version);
        let download_url = response.download_url.clone();
        let signature = response.signature.clone();
        let latest_version = response.latest_version.clone();
        let app = app_handle.clone();
        let version_for_install = current_version.clone();

        tauri::async_runtime::spawn(async move {
            match checker.download(&download_url, &signature).await {
                Ok(msi_path) => {
                    // Run MSI install in a blocking task since it uses blocking I/O
                    let msi_path_owned = msi_path.clone();
                    let install_result = tokio::task::spawn_blocking(move || {
                        let checker = UpdateChecker::new(version_for_install.clone());
                        checker.install(&msi_path_owned)
                    })
                    .await;

                    match install_result {
                        Ok(Ok(_)) => {
                            log::info!("Update installed, state set to Pending");
                            let state = app.state::<AppState>();
                            let update_state = crate::updater::UpdateState::Pending {
                                version: latest_version.clone(),
                                installed_at: chrono::Utc::now(),
                            };
                            *state.update_state.write().unwrap() = update_state.clone();
                            let _ = save_update_state(&update_state);
                            let _ = app.emit("update-ready", &latest_version);
                        }
                        Ok(Err(e)) => log::error!("Update install failed: {}", e),
                        Err(e) => log::error!("Update install task failed: {}", e),
                    }
                }
                Err(e) => log::error!("Update download failed: {}", e),
            }
        });
        Ok(true)
    } else {
        Ok(false)
    }
}

/// Restart the application
#[tauri::command]
pub fn restart_application() -> Result<(), String> {
    log::info!("Restarting application...");
    std::process::Command::new("shutdown")
        .args(&["/r", "/t", "5", "/c", "Cozmio 更新重启"])
        .spawn()
        .map_err(|e| format!("Failed to spawn shutdown: {}", e))?;
    Ok(())
}

/// Dismiss update reminder (user clicked "later")
#[tauri::command]
pub fn dismiss_update_reminder(state: State<AppState>) -> Result<(), String> {
    let mut update_state = state.update_state.write().unwrap();
    *update_state = crate::updater::UpdateState::None;
    crate::updater::save_update_state(&crate::updater::UpdateState::None)?;
    log::info!("User dismissed update reminder");
    Ok(())
}

/// Get execution sessions from ledger grouped by session_id
#[tauri::command]
pub fn get_execution_sessions(
    state: State<AppState>,
    limit: Option<u32>,
) -> Result<Vec<ExecutionSession>, String> {
    let limit = limit.unwrap_or(20) as usize;
    let records = state.logger.get_recent(limit * 3)?; // fetch more to group

    // Group records by session_id that have valid session_id
    // Skip records with no session_id
    let mut sessions_map: std::collections::HashMap<String, Vec<ActionRecord>> =
        std::collections::HashMap::new();

    for record in records {
        if let Some(ref sid) = record.session_id {
            sessions_map.entry(sid.clone()).or_default().push(record);
        }
    }

    // Build ExecutionSession from grouped records
    let mut sessions: Vec<ExecutionSession> = sessions_map
        .into_iter()
        .map(|(session_id, recs)| {
            // Sort by timestamp ascending
            let mut recs = recs;
            recs.sort_by(|a, b| a.timestamp.cmp(&b.timestamp));

            let started_at = recs.first().map(|r| r.timestamp).unwrap_or(0);
            let ended_at = recs.last().map(|r| r.timestamp);

            // Determine status from system_action (last record's system_action)
            let last_action = recs.last().map(|r| r.system_action.as_str()).unwrap_or("");
            let status = match last_action {
                "executed" | "completed" => "completed",
                "failed" | "error" => "failed",
                "running" | "dispatching" => "running",
                _ => "pending",
            };

            // task_summary = first record's next_step or window_title
            let task_summary = recs
                .first()
                .map(|r| {
                    if !r.judgment.is_empty() {
                        r.judgment.clone()
                    } else if !r.window_title.is_empty() {
                        r.window_title.clone()
                    } else {
                        "unknown task".to_string()
                    }
                })
                .unwrap_or_else(|| "unknown task".to_string());

            let progress_count = recs.len() as u32;

            ExecutionSession {
                session_id,
                trace_id: recs.first().and_then(|r| r.trace_id.clone()),
                started_at,
                ended_at,
                task_summary,
                status: status.to_string(),
                progress_count,
                result_summary: recs.last().and_then(|r| r.result_text.clone()),
            }
        })
        .collect();

    // Sort by started_at descending (newest first)
    sessions.sort_by(|a, b| b.started_at.cmp(&a.started_at));
    sessions.truncate(limit);

    Ok(sessions)
}

/// Get progress events for a specific session
#[tauri::command]
pub fn get_session_progress(
    state: State<AppState>,
    session_id: String,
) -> Result<Vec<ProgressEvent>, String> {
    let records = state.logger.get_recent(200)?;

    let events: Vec<ProgressEvent> = records
        .into_iter()
        .filter(|r| r.session_id.as_ref() == Some(&session_id))
        .map(|r| {
            let event_type = match r.system_action.as_str() {
                "dispatching" => "dispatching",
                "running" => "running",
                "completed" => "completed",
                "failed" => "failed",
                "error" => "error",
                _ => "progress",
            };
            ProgressEvent {
                timestamp: r.timestamp,
                event_type: event_type.to_string(),
                status_label: r.status_label,
                message: r.result_text.or(r.error_text).unwrap_or_default(),
            }
        })
        .collect();

    Ok(events)
}

#[cfg(feature = "legacy_popup_loop")]
#[tauri::command]
pub fn list_executor_adapters(
    state: State<AppState>,
) -> Result<Vec<crate::archive::legacy_executor_layer::executor_adapter::ExecutorAdapterInfo>, String> {
    let relay_execution = state
        .relay_execution
        .read()
        .ok()
        .and_then(|value| value.clone());
    Ok(crate::archive::legacy_executor_layer::executor_adapter::default_adapter_infos(
        relay_execution.as_ref(),
        &crate::claude_code_observer::current_status(),
    ))
}

#[cfg(feature = "legacy_popup_loop")]
#[tauri::command]
pub fn list_executor_sessions(
    state: State<AppState>,
    limit: Option<u32>,
) -> Result<Vec<crate::archive::legacy_executor_layer::executor_adapter::ExecutorSession>, String> {
    let max = limit.unwrap_or(50) as usize;
    let mut sessions: Vec<crate::archive::legacy_executor_layer::executor_adapter::ExecutorSession> =
        get_execution_sessions(state, Some(max as u32))?
            .iter()
            .map(crate::archive::legacy_executor_layer::executor_adapter::build_session_from_execution)
            .collect();

    sessions.extend(crate::archive::legacy_executor_layer::executor_adapter::claude_sessions_from_status(
        &crate::claude_code_observer::current_status(),
    ));
    sessions.sort_by(|a, b| {
        b.updated_at
            .unwrap_or(0)
            .cmp(&a.updated_at.unwrap_or(0))
            .then(b.started_at.unwrap_or(0).cmp(&a.started_at.unwrap_or(0)))
    });
    sessions.truncate(max);
    Ok(sessions)
}

#[cfg(feature = "legacy_popup_loop")]
#[tauri::command]
pub fn list_executor_events(
    state: State<AppState>,
    session_id: String,
) -> Result<Vec<crate::archive::legacy_executor_layer::executor_adapter::ExecutorEvent>, String> {
    let sessions = get_execution_sessions(state.clone(), Some(100))?;
    let session = sessions
        .iter()
        .find(|session| session.session_id == session_id);
    if session.is_none() {
        let events = crate::archive::legacy_executor_layer::executor_adapter::claude_events_for_session(
            &crate::claude_code_observer::current_status(),
            &session_id,
        );
        capture_executor_memory_suggestions_from_events(&events)?;
        return Ok(events);
    }
    let trace_id = session.and_then(|session| session.trace_id.clone());
    let progress = get_session_progress(state, session_id.clone())?;
    let trace_events = crate::trace_ledger::list_events(trace_id.as_deref())?;
    let events = crate::archive::legacy_executor_layer::executor_adapter::events_for_session(
        session,
        &progress,
        &trace_events,
        crate::claude_code_observer::current_status(),
    );
    capture_executor_memory_suggestions_from_events(&events)?;
    Ok(events)
}

#[cfg(feature = "legacy_popup_loop")]
#[tauri::command]
pub fn get_executor_session_detail(
    state: State<AppState>,
    session_id: String,
) -> Result<ExecutorSessionDetail, String> {
    let sessions = get_execution_sessions(state.clone(), Some(100))?;
    let session = sessions
        .into_iter()
        .find(|session| session.session_id == session_id);
    let trace_id = session
        .as_ref()
        .and_then(|session| session.trace_id.clone());
    let progress = get_session_progress(state, session_id.clone())?;
    let trace_events = crate::trace_ledger::list_events(trace_id.as_deref())?;
    let claude_status = crate::claude_code_observer::current_status();
    let executor_session = session
        .as_ref()
        .map(crate::archive::legacy_executor_layer::executor_adapter::build_session_from_execution)
        .or_else(|| {
            crate::archive::legacy_executor_layer::executor_adapter::claude_sessions_from_status(&claude_status)
                .into_iter()
                .find(|session| session.cozmio_session_id == session_id)
        });
    let executor_events = if session.is_some() {
        crate::archive::legacy_executor_layer::executor_adapter::events_for_session(
            session.as_ref(),
            &progress,
            &trace_events,
            claude_status,
        )
    } else {
        crate::archive::legacy_executor_layer::executor_adapter::claude_events_for_session(&claude_status, &session_id)
    };
    capture_executor_memory_suggestions_from_events(&executor_events)?;
    let session_episode = executor_session
        .as_ref()
        .map(|session| crate::archive::legacy_executor_layer::session_episode::build_session_episode(session, &executor_events));
    Ok(ExecutorSessionDetail {
        session,
        progress,
        trace_events,
        executor_session,
        executor_events,
        session_episode,
    })
}

#[tauri::command]
pub fn record_session_feedback(
    session_id: String,
    trace_id: Option<String>,
    feedback_kind: String,
    feedback_text: Option<String>,
    source_refs: Option<Vec<String>>,
    memory_candidate: Option<bool>,
) -> Result<SessionFeedbackResponse, String> {
    let recorded = crate::experience_recorder::record_session_feedback_memory_candidate(
        &session_id,
        trace_id.as_deref(),
        &feedback_kind,
        feedback_text.as_deref(),
        source_refs.unwrap_or_default(),
        memory_candidate.unwrap_or(false) || feedback_kind == "memory_candidate",
    )?;
    // Mechanical trigger: count unfavorable feedback for self-iteration proposal
    #[cfg(feature = "legacy_popup_loop")]
    if feedback_kind == "not_useful" {
        crate::archive::legacy_decision_layer::self_iteration::self_iteration_trigger().record_unfavorable_feedback();
    }
    if recorded.is_some() {
        std::thread::spawn(|| {
            match crate::memory_commands::embed_pending_agent_memories_impl(64) {
                Ok(result) => {
                    log::info!(
                    "agent memory embedding backfill after feedback: embedded={} skipped={} failed={} provider={} model={} dimension={} reasons={:?}",
                    result.embedded,
                    result.skipped,
                    result.failed,
                    result.provider,
                    result.model,
                    result.dimension,
                    result.failure_reasons
                );
                }
                Err(error) => {
                    log::warn!("agent memory embedding backfill after feedback failed: {error}");
                }
            }
        });
    }

    Ok(match recorded {
        Some(record) => SessionFeedbackResponse {
            recorded: true,
            experience_source_ref: Some(record.experience_source_ref),
            memory_id: Some(record.memory_id),
            memory_layer: Some(record.memory_layer),
            source_refs: record.source_refs,
        },
        None => SessionFeedbackResponse {
            recorded: false,
            experience_source_ref: None,
            memory_id: None,
            memory_layer: None,
            source_refs: Vec::new(),
        },
    })
}

#[tauri::command]
pub fn list_trace_events(
    trace_id: Option<String>,
) -> Result<Vec<crate::trace_ledger::TraceEvent>, String> {
    crate::trace_ledger::list_events(trace_id.as_deref())
}

#[tauri::command]
pub fn ingest_claude_code_hook_event(
    payload: serde_json::Value,
) -> Result<crate::claude_code_observer::ClaudeCodeObserverStatus, String> {
    crate::claude_code_observer::ingest_hook_json(payload)
}

#[tauri::command]
pub fn get_claude_code_observer_status(
) -> Result<crate::claude_code_observer::ClaudeCodeObserverStatus, String> {
    Ok(crate::claude_code_observer::current_status())
}

#[tauri::command]
pub fn preview_claude_code_local_hooks(
    exe_path: String,
    project_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = project_root.map(std::path::PathBuf::from);
    crate::claude_code_observer::preview_hooks(&exe_path, root.as_deref())
}

#[tauri::command]
pub fn install_claude_code_local_hooks(
    exe_path: String,
    project_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = project_root.map(std::path::PathBuf::from);
    crate::claude_code_observer::install_hooks(&exe_path, root.as_deref())
}

#[tauri::command]
pub fn remove_claude_code_local_hooks(
    project_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = project_root.map(std::path::PathBuf::from);
    crate::claude_code_observer::remove_hooks(root.as_deref())
}

#[cfg(feature = "legacy_popup_loop")]
#[tauri::command]
pub fn create_self_iteration_session(
    user_goal: String,
) -> Result<crate::archive::legacy_decision_layer::self_iteration::PendingSessionProposal, String> {
    Ok(crate::archive::legacy_decision_layer::self_iteration::create_self_iteration_session(
        user_goal,
    ))
}

#[cfg(feature = "legacy_popup_loop")]
#[tauri::command]
pub fn dispatch_self_iteration_session(
    app: tauri::AppHandle,
    proposal: crate::archive::legacy_decision_layer::self_iteration::PendingSessionProposal,
) -> Result<String, String> {
    let config = Config::load().unwrap_or_default();
    if config.shadow_mode_enabled {
        let shadow = crate::archive::legacy_decision_layer::shadow_mode::create_shadow_proposal_from_self_iteration(&proposal)?;
        return Ok(format!("shadow:{}", shadow.id));
    }

    dispatch_self_iteration_session_direct(app, proposal)
}

#[cfg(feature = "legacy_popup_loop")]
pub(crate) fn dispatch_self_iteration_session_direct(
    app: tauri::AppHandle,
    proposal: crate::archive::legacy_decision_layer::self_iteration::PendingSessionProposal,
) -> Result<String, String> {
    // 1. Build task text from proposal
    let task_text = format!(
        "自我迭代任务。\n\n用户目标:\n{}\n\n提案说明:\n{}",
        proposal.user_goal.trim(),
        proposal.proposal_text.trim()
    );

    // 2. Build runtime_context from available source_refs
    let runtime_context = proposal
        .source_refs
        .iter()
        .filter(|fact| fact.available)
        .map(|fact| format!("来源: {}\n{}", fact.source_ref, fact.content.trim()))
        .collect::<Vec<_>>()
        .join("\n\n");

    // 3. Generate trace_id from proposal_id
    let trace_id = proposal.proposal_id.clone();

    // 4. Create RelayDispatchRequest with context
    let window_title = String::from("Cozmio Self-Iteration");
    let process_name = String::from("cozmio");
    let request = RelayDispatchRequest::from_task_text_with_context(
        &trace_id,
        &task_text,
        &window_title,
        &process_name,
        Some(&runtime_context),
    );

    // 5. Record trace event for the dispatch
    crate::trace_ledger::append_factual_event(
        "self_iteration_dispatch",
        Some(&trace_id),
        None,
        "self_iteration",
        Some(&window_title),
        Some(&process_name),
        Some(&format!(
            "proposal_id={} source_count={}",
            proposal.proposal_id,
            proposal.source_refs.len()
        )),
    );

    // 6. Call relay_bridge::dispatch_confirmed_intervention
    log::info!(
        "Dispatching self-iteration session, proposal_id={}, trace_id={}",
        proposal.proposal_id,
        trace_id
    );

    match relay_bridge::dispatch_confirmed_intervention(app, request) {
        Ok(session_id) => {
            log::info!(
                "Self-iteration session dispatched, session_id={}, trace_id={}",
                session_id,
                trace_id
            );
            Ok(session_id)
        }
        Err(e) => {
            log::error!(
                "Failed to dispatch self-iteration session, trace_id={}: {}",
                trace_id,
                e
            );
            Err(format!("Failed to dispatch self-iteration session: {}", e))
        }
    }
}
