use super::*;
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

pub(crate) fn mark_relay_interrupting(app: &tauri::AppHandle) {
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
            .push(crate::runtime::ui_state::RelayProgressInfo {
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
