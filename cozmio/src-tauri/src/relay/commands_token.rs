use super::*;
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
        crate::maintenance::notification_manager::consume_pending_notification(&trace_id, &token)?;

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

    crate::memory::experience_recorder::record_popup_user_action(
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

    match crate::relay::bridge::dispatch_confirmed_intervention(app.clone(), request) {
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
        crate::maintenance::notification_manager::consume_pending_notification(&trace_id, &token)?;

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
        crate::memory::experience_recorder::record_popup_user_action(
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
