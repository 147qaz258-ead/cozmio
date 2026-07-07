use super::*;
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
    crate::memory::experience_recorder::record_relay_dispatch(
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

    crate::relay::bridge::interrupt_session(app.clone(), &session_id)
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
    let runtime_context = String::new();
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

    match crate::relay::bridge::dispatch_confirmed_intervention(app.clone(), request) {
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

// ── Relay job queue commands ──────────────────────────────────────
