use super::*;
#[tauri::command]
pub fn confirm_pending_task(app: tauri::AppHandle) -> Result<String, String> {
    let pending = {
        let state = app.state::<AppState>();
        let pending = state.pending_confirmation.read().unwrap().clone();
        pending
    }
    .ok_or_else(|| String::from("No pending confirmation task"))?;
    store_pending_confirmation(&app, None);
    crate::maintenance::notification_manager::clear_pending_notification();
    let trace_id = pending.trace_id.clone();
    let window_title = pending.source_window.clone();
    let process_name = pending.source_process.clone();
    crate::memory::experience_recorder::record_popup_user_action(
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
            log::info!(
                "Box inference succeeded trace_id={}, dispatching payload_text via relay (length={})",
                trace_id,
                result.payload_text.len()
            );
            {
                let state = app.state::<AppState>();
                *state.inference_source.write().unwrap() = Some(String::from("Local Agent Box"));
            }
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
            match crate::relay::bridge::dispatch_confirmed_intervention(app.clone(), request) {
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
            log::warn!(
                "Box inference failed for trace_id={}, falling back to relay dispatch: {}",
                trace_id,
                inference_err
            );
            {
                let state = app.state::<AppState>();
                *state.inference_source.write().unwrap() = Some(String::from("Local Mock"));
            }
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
            match crate::relay::bridge::dispatch_confirmed_intervention(app.clone(), request) {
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
