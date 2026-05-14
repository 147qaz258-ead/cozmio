use crate::app_running::{is_running, set_running};
use crate::config::Config;
use crate::logging::{ActionLogger, ActionRecord};
use crate::relay_bridge::{self, send_inference_request_with_context, RelayDispatchRequest};
use crate::tray::update_tray_icon;
use crate::tray::{TrayIcon, TrayState};
use crate::ui_state::{
    CurrentTaskInfo, JudgmentInfo, MemoryContentItem, MemoryDebugInfo, PendingConfirmationInfo,
    PromptDebugInfo, RecallFeedbackItem, RecallMemoryItem, RelayExecutionInfo, StateUpdate,
    WindowInfo,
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

static STATE_UPDATE_SIGNATURE_CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();

static ENDED_SESSIONS_SINCE_LAST_CONSOLIDATION: AtomicU32 = AtomicU32::new(0);
const POST_EXECUTOR_CONSOLIDATION_THRESHOLD: u32 = 3;

/// Application global state managed by Tauri
pub struct AppState {
    pub config: RwLock<Config>,
    pub logger: ActionLogger,
    pub tray_state: RwLock<TrayState>,
    pub tray_handle: RwLock<Option<TrayIcon>>,
    pub current_window: RwLock<Option<WindowInfo>>,
    pub last_judgment: RwLock<Option<JudgmentInfo>>,
    pub prompt_debug: RwLock<Option<PromptDebugInfo>>,
    pub memory_debug: RwLock<Option<MemoryDebugInfo>>,
    pub pending_confirmation: RwLock<Option<PendingConfirmationInfo>>,
    pub current_task: RwLock<Option<CurrentTaskInfo>>,
    pub relay_execution: RwLock<Option<RelayExecutionInfo>>,
    /// Source label for last inference result: "Local Agent Box" or "Local Mock"
    pub inference_source: RwLock<Option<String>>,
    pub update_state: RwLock<crate::updater::UpdateState>,
    pub ledger_manager: crate::ledger::LedgerManager,
}

unsafe impl Send for AppState {}
unsafe impl Sync for AppState {}

impl AppState {
    pub fn new() -> Self {
        let ledger_base = dirs::data_dir()
            .unwrap_or_else(|| std::env::temp_dir())
            .join("cozmio")
            .join("ledger");
        let ledger_manager = crate::ledger::LedgerManager::new(ledger_base)
            .expect("Failed to initialize ledger manager");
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
            prompt_debug: RwLock::new(None),
            memory_debug: RwLock::new(None),
            pending_confirmation: RwLock::new(None),
            current_task: RwLock::new(None),
            relay_execution: RwLock::new(None),
            inference_source: RwLock::new(None),
            update_state: RwLock::new(crate::updater::UpdateState::None),
            ledger_manager,
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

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
        crate::memory_consolidation::schedule_consolidation_after_event("post_executor_sessions");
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
    crate::memory_consolidation::schedule_consolidation_after_event("popup_confirmed");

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
                            process_context: None,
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
                            process_context: None,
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
                            process_context: None,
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
                            process_context: None,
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
        crate::memory_consolidation::schedule_consolidation_after_event("popup_cancelled");
        store_last_judgment(
            &app,
            Some(JudgmentInfo {
                judgment: String::from("USER_ACTION"),
                model_text: task_text.clone(),
                status_label: String::from("INFO"),
                confidence_score: 0.0,
                grounds: String::from("pending confirmation cancelled through UI"),
                system_action: String::from("cancelled"),
                process_context: None,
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
        crate::memory_consolidation::schedule_consolidation_after_event("popup_dismissed");
        store_last_judgment(
            &app,
            Some(JudgmentInfo {
                judgment: String::from("USER_ACTION"),
                model_text: task_text.clone(),
                status_label: String::from("INFO"),
                confidence_score: 0.0,
                grounds: String::from("pending confirmation dismissed through UI"),
                system_action: String::from("dismissed"),
                process_context: None,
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
    crate::memory_consolidation::schedule_consolidation_after_event("popup_confirmed");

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
                    process_context: None,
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
                    process_context: None,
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
        crate::memory_consolidation::schedule_consolidation_after_event("popup_cancelled");
        store_last_judgment(
            &app,
            Some(JudgmentInfo {
                judgment: String::from("CONTINUE"),
                model_text: task.task_text.clone(),
                status_label: String::from("CONTINUE"),
                confidence_score: 0.0,
                grounds: format!("Protocol cancel for trace_id={}", trace_id),
                system_action: String::from("cancelled_by_protocol"),
                process_context: None,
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
        let state = app.state::<AppState>();
        crate::prompt_context::build_popup_context(
            &state.logger,
            window_title,
            process_name,
            &crate::window_monitor::ProcessContext::default(),
        )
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
                    process_context: None,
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
                    process_context: None,
                }),
            );
            emit_state_update(&app);
            Err(error)
        }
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

fn mark_relay_interrupting(app: &tauri::AppHandle) {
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
        "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}",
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
        relay.map(|item| item.updated_at).unwrap_or_default()
    )
}

pub fn current_config_snapshot(state: &AppState) -> Config {
    state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    )
}

fn build_memory_debug_info() -> Option<MemoryDebugInfo> {
    let hot_context = crate::memory_consolidation::get_hot_context();

    let memory_snapshot = match crate::memory_consolidation::get_memory_inspector_snapshot(Some(8)) {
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
                hot.source_type, hot.source_ref, hot.admitted_chars, hot.chars, hot.mechanical_reason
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
    })
}
fn build_state_update(state: &AppState) -> StateUpdate {
    let config = current_config_snapshot(state);
    let memory_debug = build_memory_debug_info();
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

    StateUpdate {
        running_state: if is_running() { "Running" } else { "Stopped" }.to_string(),
        tray_state,
        current_window,
        last_judgment,
        prompt_debug,
        memory_debug,
        pending_confirmation,
        current_task,
        relay_execution,
        poll_interval_secs: config.poll_interval_secs,
        ollama_url: config.ollama_url,
        model_name: config.model_name,
        inference_source,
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

/// Send a verification toast with action buttons (for technical verification only)
#[tauri::command]
pub fn send_verification_toast(trace_id: String) -> Result<String, String> {
    crate::toast_verification::send_verification_toast(&trace_id)?;
    Ok(format!("Toast sent for trace_id={}", trace_id))
}

/// Get verification result
#[tauri::command]
pub fn get_verification_result() -> Result<crate::toast_verification::VerificationResult, String> {
    crate::toast_verification::get_verification_result()
        .ok_or_else(|| String::from("No verification result yet"))
}

/// Handle mini panel actions: confirm, interrupt, toggle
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

/// Reset verification state
#[tauri::command]
pub fn reset_verification() -> Result<String, String> {
    crate::toast_verification::reset_verification();
    Ok("Verification state reset".to_string())
}

/// Get the current update state
#[tauri::command]
pub fn get_update_state(state: State<AppState>) -> Result<crate::updater::UpdateState, String> {
    Ok(state.update_state.read().unwrap().clone())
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

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExecutorSessionDetail {
    pub session: Option<ExecutionSession>,
    pub progress: Vec<ProgressEvent>,
    pub trace_events: Vec<crate::trace_ledger::TraceEvent>,
    pub executor_session: Option<crate::executor_adapter::ExecutorSession>,
    pub executor_events: Vec<crate::executor_adapter::ExecutorEvent>,
    pub session_episode: Option<crate::session_episode::SessionEpisode>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct SessionFeedbackResponse {
    pub recorded: bool,
    pub experience_source_ref: Option<String>,
    pub memory_id: Option<String>,
    pub memory_layer: Option<String>,
    pub source_refs: Vec<String>,
}

#[tauri::command]
pub fn list_executor_adapters(
    state: State<AppState>,
) -> Result<Vec<crate::executor_adapter::ExecutorAdapterInfo>, String> {
    let relay_execution = state
        .relay_execution
        .read()
        .ok()
        .and_then(|value| value.clone());
    Ok(crate::executor_adapter::default_adapter_infos(
        relay_execution.as_ref(),
        &crate::claude_code_observer::current_status(),
    ))
}

#[tauri::command]
pub fn list_executor_sessions(
    state: State<AppState>,
    limit: Option<u32>,
) -> Result<Vec<crate::executor_adapter::ExecutorSession>, String> {
    let max = limit.unwrap_or(50) as usize;
    let mut sessions: Vec<crate::executor_adapter::ExecutorSession> =
        get_execution_sessions(state, Some(max as u32))?
            .iter()
            .map(crate::executor_adapter::build_session_from_execution)
            .collect();

    sessions.extend(crate::executor_adapter::claude_sessions_from_status(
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

#[tauri::command]
pub fn list_executor_events(
    state: State<AppState>,
    session_id: String,
) -> Result<Vec<crate::executor_adapter::ExecutorEvent>, String> {
    let sessions = get_execution_sessions(state.clone(), Some(100))?;
    let session = sessions
        .iter()
        .find(|session| session.session_id == session_id);
    if session.is_none() {
        let events = crate::executor_adapter::claude_events_for_session(
            &crate::claude_code_observer::current_status(),
            &session_id,
        );
        capture_executor_memory_suggestions_from_events(&events)?;
        return Ok(events);
    }
    let trace_id = session.and_then(|session| session.trace_id.clone());
    let progress = get_session_progress(state, session_id.clone())?;
    let trace_events = crate::trace_ledger::list_events(trace_id.as_deref())?;
    let events = crate::executor_adapter::events_for_session(
        session,
        &progress,
        &trace_events,
        crate::claude_code_observer::current_status(),
    );
    capture_executor_memory_suggestions_from_events(&events)?;
    Ok(events)
}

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
        .map(crate::executor_adapter::build_session_from_execution)
        .or_else(|| {
            crate::executor_adapter::claude_sessions_from_status(&claude_status)
                .into_iter()
                .find(|session| session.cozmio_session_id == session_id)
        });
    let executor_events = if session.is_some() {
        crate::executor_adapter::events_for_session(
            session.as_ref(),
            &progress,
            &trace_events,
            claude_status,
        )
    } else {
        crate::executor_adapter::claude_events_for_session(&claude_status, &session_id)
    };
    capture_executor_memory_suggestions_from_events(&executor_events)?;
    let session_episode = executor_session
        .as_ref()
        .map(|session| crate::session_episode::build_session_episode(session, &executor_events));
    Ok(ExecutorSessionDetail {
        session,
        progress,
        trace_events,
        executor_session,
        executor_events,
        session_episode,
    })
}

fn open_executor_memory_db() -> Result<cozmio_memory::Database, String> {
    let path = cozmio_memory::Database::memory_dir().join("cozmio.db");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let db = cozmio_memory::Database::new(&path).map_err(|e| e.to_string())?;
    cozmio_memory::run_migrations(&db).map_err(|e| e.to_string())?;
    Ok(db)
}

fn capture_executor_memory_suggestions_from_events(
    events: &[crate::executor_adapter::ExecutorEvent],
) -> Result<Vec<i64>, String> {
    let db = open_executor_memory_db()?;
    capture_executor_memory_suggestions_from_events_with_db(events, &db)
}

fn capture_executor_memory_suggestions_from_events_with_db(
    events: &[crate::executor_adapter::ExecutorEvent],
    db: &cozmio_memory::Database,
) -> Result<Vec<i64>, String> {
    let store = cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(db);
    let mut ids = Vec::new();
    for event in events {
        if let Some(suggestion) = crate::executor_adapter::build_suggestion_dto_from_event(event) {
            let id = store
                .insert_pending_if_absent(
                    &suggestion.raw_text,
                    suggestion.session_id.as_deref(),
                    suggestion.executor_id.as_deref(),
                    suggestion.provider.as_deref(),
                    suggestion.trace_id.as_deref(),
                    suggestion.event_id.as_deref(),
                )
                .map_err(|e| e.to_string())?;
            ids.push(id);
        }
    }
    Ok(ids)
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
    if feedback_kind == "not_useful" {
        crate::self_iteration::self_iteration_trigger().record_unfavorable_feedback();
    }
    crate::memory_consolidation::schedule_consolidation_after_event("session_feedback_user_click");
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

#[tauri::command]
pub fn create_self_iteration_session(
    user_goal: String,
) -> Result<crate::self_iteration::PendingSessionProposal, String> {
    Ok(crate::self_iteration::create_self_iteration_session(
        user_goal,
    ))
}

#[tauri::command]
pub fn dispatch_self_iteration_session(
    app: tauri::AppHandle,
    proposal: crate::self_iteration::PendingSessionProposal,
) -> Result<String, String> {
    let config = Config::load().unwrap_or_default();
    if config.shadow_mode_enabled {
        let shadow = crate::shadow_mode::create_shadow_proposal_from_self_iteration(&proposal)?;
        return Ok(format!("shadow:{}", shadow.id));
    }

    dispatch_self_iteration_session_direct(app, proposal)
}

pub(crate) fn dispatch_self_iteration_session_direct(
    app: tauri::AppHandle,
    proposal: crate::self_iteration::PendingSessionProposal,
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

// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_app_state_new() {
        let state = AppState::new();
        assert_eq!(
            state.config.read().unwrap().ollama_url,
            "http://127.0.0.1:11434"
        );
        assert_eq!(*state.tray_state.read().unwrap(), TrayState::Idle);
    }

    #[test]
    fn test_app_state_with_rwlock() {
        let state = AppState::new();
        *state.tray_state.write().unwrap() = TrayState::Processing;
        assert_eq!(*state.tray_state.read().unwrap(), TrayState::Processing);
    }

    #[test]
    fn test_tray_state_serialize() {
        use serde_json;
        let state = TrayState::Idle;
        let json = serde_json::to_string(&state).unwrap();
        let parsed: TrayState = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, TrayState::Idle);
    }

    fn test_memory_db() -> cozmio_memory::Database {
        let dir = tempdir().unwrap();
        let path = dir.path().join("executor_suggestions.db");
        let db = cozmio_memory::Database::new(&path).unwrap();
        cozmio_memory::schema::run_migrations(&db).unwrap();
        db
    }

    fn executor_event(event_id: &str, body: &str) -> crate::executor_adapter::ExecutorEvent {
        crate::executor_adapter::ExecutorEvent {
            event_id: event_id.to_string(),
            cozmio_session_id: "session-1".to_string(),
            executor_id: "relay".to_string(),
            provider_session_id: "provider-1".to_string(),
            trace_id: "trace-1".to_string(),
            timestamp: 42,
            kind: "stdout".to_string(),
            title: "Executor output".to_string(),
            body: body.to_string(),
            severity: "info".to_string(),
            raw_ref: Some(crate::executor_adapter::SourceRef {
                source_type: "executor_event".to_string(),
                locator: event_id.to_string(),
                timestamp: Some(42),
            }),
        }
    }

    #[test]
    fn executor_event_with_marker_creates_pending_suggestion_row() {
        let db = test_memory_db();
        let body = "Done.\nCozmio 记忆建议：\n- Preserve this exact text.\n";
        let event = executor_event("event-1", body);

        let ids = capture_executor_memory_suggestions_from_events_with_db(&[event], &db).unwrap();

        assert_eq!(ids.len(), 1);
        let store =
            cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(&db);
        let suggestion = store.get(ids[0]).unwrap().unwrap();
        assert_eq!(
            suggestion.raw_text,
            "Cozmio 记忆建议：\n- Preserve this exact text.\n"
        );
        assert_eq!(suggestion.lifecycle, "pending");
        assert_eq!(suggestion.session_id, Some("session-1".to_string()));
        assert_eq!(suggestion.executor_id, Some("relay".to_string()));
        assert_eq!(suggestion.provider, Some("provider-1".to_string()));
        assert_eq!(suggestion.trace_id, Some("trace-1".to_string()));
        assert_eq!(suggestion.event_id, Some("event-1".to_string()));
        assert_eq!(suggestion.accepted_memory_id, None);
    }

    #[test]
    fn executor_event_without_marker_creates_no_suggestion_row() {
        let db = test_memory_db();
        let event = executor_event("event-2", "Done without a memory suggestion.");

        let ids = capture_executor_memory_suggestions_from_events_with_db(&[event], &db).unwrap();

        assert!(ids.is_empty());
        let store =
            cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(&db);
        assert!(store.list_all().unwrap().is_empty());
    }

    #[test]
    fn executor_event_capture_is_idempotent_and_accept_writes_agent_memory() {
        let db = test_memory_db();
        let event = executor_event(
            "event-3",
            "Done.\nCozmio Memory Suggestion: keep cargo test evidence",
        );

        let first =
            capture_executor_memory_suggestions_from_events_with_db(&[event.clone()], &db).unwrap();
        let second =
            capture_executor_memory_suggestions_from_events_with_db(&[event], &db).unwrap();
        assert_eq!(first, second);

        let store =
            cozmio_memory::executor_memory_suggestion::ExecutorMemorySuggestionStore::new(&db);
        assert_eq!(store.list_all().unwrap().len(), 1);

        let memory_id = store.accept(first[0], None).unwrap();
        let memory_store = cozmio_memory::agent_memory::AgentMemoryStore::new(&db);
        let memory = memory_store.get(memory_id).unwrap().unwrap();
        assert_eq!(
            memory.body,
            "Cozmio Memory Suggestion: keep cargo test evidence"
        );
        assert_eq!(memory.lifecycle, "active");
        assert_eq!(memory.producer, "executor-memory-suggestion-channel");
        let source_refs: Vec<String> = serde_json::from_str(&memory.source_refs_json).unwrap();
        assert!(source_refs.contains(&"session:session-1".to_string()));
        assert!(source_refs.contains(&"executor:relay".to_string()));
        assert!(source_refs.contains(&"provider:provider-1".to_string()));
        assert!(source_refs.contains(&"trace:trace-1".to_string()));
        assert!(source_refs.contains(&"event:event-3".to_string()));
    }
}
