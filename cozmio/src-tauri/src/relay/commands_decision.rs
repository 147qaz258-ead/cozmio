use super::*;
#[tauri::command]
pub fn cancel_pending_task(app: tauri::AppHandle) -> Result<(), String> {
    let pending = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    };

    store_pending_confirmation(&app, None);
    crate::maintenance::notification_manager::clear_pending_notification();
    if let Some(task) = pending {
        let task_text = task.task_text.clone();
        let source_window = task.source_window.clone();
        let source_process = task.source_process.clone();
        let trace_id = task.trace_id.clone();
        crate::memory::experience_recorder::record_popup_user_action(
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
    crate::maintenance::notification_manager::clear_pending_notification();
    if let Some(task) = pending {
        let task_text = task.task_text.clone();
        let source_window = task.source_window.clone();
        let source_process = task.source_process.clone();
        let trace_id = task.trace_id.clone();
        crate::memory::experience_recorder::record_popup_user_action(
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
