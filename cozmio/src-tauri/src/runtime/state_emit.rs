use super::*;
use crate::runtime::state_commands::state_memory_health::build_state_update;
use crate::runtime::state_commands::state_mini::compute_mini_state;
static STATE_UPDATE_SIGNATURE_CACHE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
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
