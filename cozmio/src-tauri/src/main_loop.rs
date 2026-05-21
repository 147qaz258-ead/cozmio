use crate::fact_stream::client::FactStreamClient;
use crate::fact_stream::sampler::Sampler;
use crate::fact_stream::schema::ScreenRect;
use crate::fact_stream::storage::FactStreamStorage;
use crate::fact_stream::writer::FactStreamWriter;
use crate::app_running::is_running;
use crate::commands::{self, AppState};
use crate::config::Config;
use crate::logging::{
    ActionLogger, ActionRecord, FactualActionRecord, FactualEventType, SystemRoute,
};
use crate::model_client::ModelClient;
use crate::prompt_context::build_popup_context_debug;
use crate::tray::TrayState;
use crate::ui_state::{
    JudgmentInfo, PendingConfirmationInfo, PromptDebugChannel, PromptDebugInfo, RuntimeSignalInfo,
    WindowInfo,
};
use crate::updater::{load_update_state, save_update_state, UpdateChecker, UpdateState};
use crate::window_monitor::WindowMonitor;
use base64::Engine;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Tracks model health — logs consecutive errors but does NOT silently switch models.
struct ModelHealth {
    consecutive_errors: u32,
    model_name: String,
    cooldown_until: Option<Instant>,
    last_error_text: Option<String>,
    cooldown_signal_recorded: bool,
}

impl ModelHealth {
    const COOLDOWN_AFTER_ERRORS: u32 = 3;
    const COOLDOWN_SECS: u64 = 60;

    fn new(model_name: String) -> Self {
        ModelHealth {
            consecutive_errors: 0,
            model_name,
            cooldown_until: None,
            last_error_text: None,
            cooldown_signal_recorded: false,
        }
    }

    fn record_success(&mut self) {
        if self.consecutive_errors > 0 {
            log::info!(
                "[MODEL_HEALTH] Model recovered after {} errors, staying on {}",
                self.consecutive_errors,
                self.model_name
            );
        }
        self.consecutive_errors = 0;
        self.cooldown_until = None;
        self.last_error_text = None;
        self.cooldown_signal_recorded = false;
    }

    fn record_error(&mut self, error_text: &str) {
        self.record_error_at(error_text, Instant::now());
    }

    fn record_error_at(&mut self, error_text: &str, now: Instant) {
        if is_model_cooldown_error(error_text) {
            self.consecutive_errors += 1;
        } else {
            self.consecutive_errors = 0;
        }
        self.last_error_text = Some(error_text.to_string());

        if self.consecutive_errors >= Self::COOLDOWN_AFTER_ERRORS {
            self.cooldown_until = Some(now + Duration::from_secs(Self::COOLDOWN_SECS));
            self.cooldown_signal_recorded = false;
        }

        log::warn!(
            "[MODEL_HEALTH] {} consecutive errors on model {} — not degrading; user must change model in settings",
            self.consecutive_errors,
            self.model_name
        );
    }

    fn is_cooling_down(&self) -> bool {
        self.is_cooling_down_at(Instant::now())
    }

    fn is_cooling_down_at(&self, now: Instant) -> bool {
        self.cooldown_until
            .map(|until| until > now)
            .unwrap_or(false)
    }

    fn cooldown_remaining_secs(&self) -> u64 {
        self.cooldown_remaining_secs_at(Instant::now())
    }

    fn cooldown_remaining_secs_at(&self, now: Instant) -> u64 {
        self.cooldown_until
            .map(|until| {
                let remaining_ms = until.saturating_duration_since(now).as_millis();
                ((remaining_ms + 999) / 1000).max(1) as u64
            })
            .unwrap_or(0)
    }

    fn mark_cooldown_signal_recorded(&mut self) {
        self.cooldown_signal_recorded = true;
    }

    fn current_model(&self) -> &str {
        &self.model_name
    }
}

fn is_model_cooldown_error(error_text: &str) -> bool {
    error_text.contains("模型调用繁忙")
        || error_text.contains("HTTP request failed")
        || error_text.contains("timed out")
}

/// Queued popup output waiting for display/confirmation
struct QueuedOutput {
    task_text: String,
    trace_id: String,
    source_window: String,
    source_process: String,
    created_at: i64,
}

/// Inbox that queues model outputs to prevent loss during rapid consecutive calls
struct OutputInbox {
    pending: Mutex<VecDeque<QueuedOutput>>,
}

impl OutputInbox {
    fn new() -> Self {
        OutputInbox {
            pending: Mutex::new(VecDeque::new()),
        }
    }

    fn enqueue(&self, output: QueuedOutput) {
        if let Ok(mut queue) = self.pending.lock() {
            log::info!(
                "[OUTPUT_INBOX] Enqueued output trace_id={}, queue_len={}",
                output.trace_id,
                queue.len() + 1
            );
            queue.push_back(output);
        }
    }

    fn dequeue(&self) -> Option<QueuedOutput> {
        let result = self.pending.lock().ok()?.pop_front();
        if result.is_some() {
            log::info!(
                "[OUTPUT_INBOX] Dequeued output, remaining={}",
                self.pending.lock().map(|q| q.len()).unwrap_or(0)
            );
        }
        result
    }

    #[allow(dead_code)]
    fn len(&self) -> usize {
        self.pending.lock().map(|q| q.len()).unwrap_or(0)
    }
}

/// Start the main monitoring loop
///
/// This function runs indefinitely, polling for window changes and processing them.
pub fn start_main_loop(app_handle: AppHandle, config: Config, logger: ActionLogger) {
    log::info!("Starting main monitoring loop");

    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");
    let storage = FactStreamStorage::new(&data_dir);
    let writer = FactStreamWriter::new(storage);
    let mut fact_sampler = Sampler::new(writer);
    let mut monitor = WindowMonitor::new();
    let initial_model_name = config.model_name.clone();
    let startup_config = config.clone();
    {
        let state = app_handle.state::<AppState>();
        let guard = state.config.write();
        match guard {
            Ok(mut g) => *g = config,
            Err(poisoned) => {
                log::error!("[LOCK_POISON] config write lock poisoned at startup, recovering");
                *poisoned.into_inner() = startup_config;
            }
        }
    }
    let mut last_error_signature: Option<String> = None;
    let mut startup_update_check_done = false;
    let mut iteration_start: Option<std::time::Instant> = None;
    let mut consecutive_panics: u32 = 0;
    let mut last_evaluated_window_title = String::new();
    let mut last_evaluated_at: Option<i64> = None;
    let mut model_health = ModelHealth::new(initial_model_name);
    let inbox = OutputInbox::new();

    loop {
        // Watchdog: detect long-running iterations by elapsed time.
        if let Some(start) = iteration_start {
            let elapsed = start.elapsed();
            if elapsed > Duration::from_secs(60) {
                log::warn!(
                    "[WATCHDOG] Main loop iteration took {:.1}s (>{:.0}s threshold). Possible hang detected.",
                    elapsed.as_secs_f64(),
                    60.0
                );
            }
        }
        iteration_start = Some(std::time::Instant::now());
        let state = app_handle.state::<AppState>();
        let active_config = commands::current_config_snapshot(state.inner());

        // Reset model health if user changed the model in settings
        if active_config.model_name != model_health.model_name {
            model_health = ModelHealth::new(active_config.model_name.clone());
        }

        let poll_interval = Duration::from_secs(active_config.poll_interval_secs.max(1));

        // === Startup update check (once per startup) ===
        if !startup_update_check_done {
            let last_check = active_config.last_check_at.as_ref();
            let should_check = last_check
                .map(|t| {
                    if let Ok(last) = chrono::DateTime::parse_from_rfc3339(t) {
                        let elapsed = chrono::Utc::now()
                            .signed_duration_since(last.with_timezone(&chrono::Utc));
                        elapsed.num_seconds() > 24 * 3600
                    } else {
                        true
                    }
                })
                .unwrap_or(true);

            if should_check {
                // Skip update check if URL is still the placeholder
                if crate::updater::DEFAULT_UPDATE_URL.contains("example.com") {
                    log::info!("Skipping update check: update URL is placeholder");
                } else {
                    log::info!("Checking for updates on startup...");
                    let app = app_handle.clone();
                    tauri::async_runtime::spawn(async move {
                        if let Err(e) = run_update_check(&app).await {
                            log::error!("Startup update check failed: {}", e);
                        }
                    });
                }
            }
            startup_update_check_done = true;
        }
        // === Update check end ===

        // Step 1: Check running state - if not running, wait
        // Heartbeat log - every iteration, whether waiting or processing
        let pending = commands::has_pending_confirmation(&app_handle);
        let active = commands::has_active_task(&app_handle);
        let is_waiting = pending || active;
        log::info!(
            "[MAIN_LOOP] Heartbeat is_running={} pending={} active={} waiting={}",
            is_running(),
            pending,
            active,
            is_waiting
        );

        if !is_running() {
            // Ensure tray state reflects stopped status
            set_tray_state(&app_handle, TrayState::Idle);
            log::debug!("Main loop paused, waiting...");
            thread::sleep(poll_interval);
            continue;
        }

        if !is_waiting {
            crate::memory_consolidation::schedule_idle_consolidation_if_due();
            crate::memory_compaction::schedule_runtime_compaction_if_due();
            crate::memory_commands::schedule_embedding_backfill_if_due();
            crate::memory_commands::schedule_event_embedding_backfill_if_due();

            // Self-iteration auto-trigger: check thresholds on every idle tick
            if let Some(reason) = crate::self_iteration::self_iteration_trigger().should_propose() {
                log::info!("[self-iteration] auto-triggered: {}", reason);
                let counters = crate::self_iteration::self_iteration_trigger().counters_snapshot();
                match crate::self_iteration::record_auto_trigger_artifact(&reason, &counters) {
                    Ok(checkpoint) => {
                        log::info!(
                            "[self-iteration] durable artifact persisted: checkpoint_id={}",
                            checkpoint.checkpoint_id
                        );
                    }
                    Err(err) => {
                        log::warn!(
                            "[self-iteration] failed to persist durable artifact: {}",
                            err
                        );
                    }
                }
                crate::self_iteration::self_iteration_trigger().reset();
            }
        }

        if is_waiting {
            let state = app_handle.state::<AppState>();

            // Check for stale pending confirmations - auto-expire after 60 seconds
            if pending {
                let pending_confirmation = match state.pending_confirmation.read() {
                    Ok(guard) => guard.clone(),
                    Err(poisoned) => {
                        log::error!("[LOCK_POISON] pending_confirmation read lock poisoned");
                        poisoned.into_inner().clone()
                    }
                };
                if let Some(pc) = pending_confirmation.as_ref() {
                    let age_secs = chrono::Utc::now().timestamp() - pc.created_at;
                    if age_secs > 60 {
                        log::warn!(
                            "[MAIN_LOOP] Pending confirmation expired after {}s (trace_id={}), clearing",
                            age_secs,
                            pc.trace_id
                        );
                        crate::experience_recorder::record_popup_user_action(
                            "confirmation_expired",
                            &pc.trace_id,
                            &pc.source_window,
                            &pc.source_process,
                            &pc.task_text,
                        );
                        crate::memory_consolidation::schedule_consolidation_after_event(
                            "confirmation_expired",
                        );
                        let _ = commands::store_pending_confirmation_safe(&app_handle, None);
                        let _ = commands::store_current_task_safe(&app_handle, None);
                        let _ = commands::store_relay_execution_safe(&app_handle, None);
                        drop(state);
                        thread::sleep(poll_interval);
                        continue;
                    }
                }
            }

            // Check for stale active tasks - auto-expire after 5 minutes
            if active {
                let current_task = match state.current_task.read() {
                    Ok(guard) => guard.clone(),
                    Err(poisoned) => {
                        log::error!("[LOCK_POISON] current_task read lock poisoned");
                        poisoned.into_inner().clone()
                    }
                };
                if let Some(task) = current_task.as_ref() {
                    let age_secs = chrono::Utc::now().timestamp() - task.created_at;
                    if age_secs > 300 {
                        log::warn!(
                            "[MAIN_LOOP] Active task expired after {}s (trace_id={}, state={}), clearing",
                            age_secs,
                            task.trace_id,
                            task.task_state
                        );
                        let _ = commands::store_pending_confirmation_safe(&app_handle, None);
                        let _ = commands::store_current_task_safe(&app_handle, None);
                        let _ = commands::store_relay_execution_safe(&app_handle, None);
                        drop(state);
                        thread::sleep(poll_interval);
                        continue;
                    }
                }
            }

            drop(state);
            log::info!("Main loop waiting for pending confirmation or active relay task");
            set_tray_state(&app_handle, TrayState::Idle);
            commands::emit_state_update(&app_handle);
            thread::sleep(poll_interval);
            continue;
        }

        // OutputInbox: process queued output when system is idle
        if let Some(queued) = inbox.dequeue() {
            log::info!(
                "[OUTPUT_INBOX] Processing queued output trace_id={} from inbox",
                queued.trace_id
            );
            // Record the dequeued output as a popup displayed
            crate::runtime_state::record_popup();
            crate::experience_recorder::record_popup_displayed(
                &queued.trace_id,
                &queued.source_window,
                &queued.source_process,
                &queued.task_text,
            );
            // Store as pending confirmation for the UI
            let pending_confirmation = Some(PendingConfirmationInfo {
                trace_id: queued.trace_id.clone(),
                task_text: queued.task_text.clone(),
                user_how: None,
                source_window: queued.source_window.clone(),
                source_process: queued.source_process.clone(),
                created_at: queued.created_at,
                recent_window_activity: None,
                runtime_context: None,
            });
            let _ = commands::store_current_task_safe(&app_handle, None);
            let _ = commands::store_relay_execution_safe(&app_handle, None);
            let _ = commands::store_pending_confirmation_safe(&app_handle, pending_confirmation);
            let notification_pending = crate::types::NotificationPending::new(
                queued.trace_id.clone(),
                queued.task_text.clone(),
                None,
            );
            if let Err(e) =
                crate::notification_manager::send_confirmation_notification(&notification_pending)
            {
                log::error!("[OUTPUT_INBOX] Failed to send queued notification: {}", e);
            }
            commands::emit_state_update(&app_handle);
            thread::sleep(poll_interval);
            continue;
        }

        // Record loop iteration tick
        crate::runtime_state::increment_tick();

        // Set processing state while working
        set_tray_state(&app_handle, TrayState::Processing);

        // Step 2: Capture current window
        let snapshot = match monitor.capture() {
            Ok(s) => s,
            Err(e) => {
                log::warn!("Failed to capture window: {}", e);
                // Reset to idle state
                set_tray_state(&app_handle, TrayState::Idle);
                store_error_judgment(
                    &app_handle,
                    &logger,
                    &mut last_error_signature,
                    "CAPTURE_ERROR",
                    "-",
                    &e,
                    None,
                );
                commands::emit_state_update(&app_handle);
                thread::sleep(poll_interval);
                continue;
            }
        };

        let current_window = WindowInfo {
            title: snapshot.window_info.title.clone(),
            process_name: snapshot.window_info.process_name.clone(),
            process_id: snapshot.window_info.process_id,
            monitor_index: snapshot.window_info.monitor_index,
        };
        crate::experience_recorder::record_observation(
            None,
            &snapshot.window_info.title,
            &snapshot.window_info.process_name,
            snapshot.timestamp,
        );
        commands::store_current_window(&app_handle, Some(current_window));
        commands::emit_state_update(&app_handle);

        // Step 3: Noise filtering (standalone)
        {
            let process_name = &snapshot.window_info.process_name;
            let window_title = &snapshot.window_info.title;
            if process_name == "cozmio.exe" {
                log::debug!("Skipping cozmio.exe itself");
                set_tray_state(&app_handle, TrayState::Idle);
                commands::emit_state_update(&app_handle);
                thread::sleep(poll_interval);
                continue;
            }
            if (process_name == "cmd.exe" || process_name == "powershell.exe")
                && window_title.contains("cozmio")
            {
                log::debug!("Skipping cozmio-related console window");
                set_tray_state(&app_handle, TrayState::Idle);
                commands::emit_state_update(&app_handle);
                thread::sleep(poll_interval);
                continue;
            }
        }

        let current_rect = ScreenRect {
            x: snapshot.window_info.rect.x,
            y: snapshot.window_info.rect.y,
            width: snapshot.window_info.rect.width,
            height: snapshot.window_info.rect.height,
        };
        let screenshot_bytes = decode_screenshot_base64(&snapshot.screenshot_base64);
        if let Err(error) = fact_sampler.process_capture(
            &snapshot.window_info.title,
            &snapshot.window_info.process_name,
            snapshot.window_info.process_id,
            None,
            current_rect,
            screenshot_bytes,
            Instant::now(),
        ) {
            log::warn!("Failed to append fact stream snapshot: {}", error);
        }

        // Step 4: Check for window change (if detection enabled)
        if should_skip_unchanged_window(
            &active_config,
            &snapshot.window_info.title,
            snapshot.timestamp,
            &last_evaluated_window_title,
            last_evaluated_at,
            monitor.has_changed(&snapshot),
        ) {
            log::debug!("No window change detected, skipping");
            set_tray_state(&app_handle, TrayState::Idle);
            commands::emit_state_update(&app_handle);
            thread::sleep(poll_interval);
            continue;
        }

        log::info!("Window changed: {}", snapshot.window_info.title);

        let recent_window_activity = FactStreamClient::from_data_dir(&data_dir)
            .and_then(|client| {
                client.recent_activity_text(
                    &snapshot.window_info.title,
                    &snapshot.window_info.process_name,
                )
            })
            .unwrap_or_else(|error| {
                log::warn!("Failed to load recent fact stream activity: {}", error);
                format!("recent_window_activity_last_5m: unavailable ({})", error)
            });

        if model_health.is_cooling_down() {
            let remaining_secs = model_health.cooldown_remaining_secs();
            let signal = build_model_cooldown_signal(
                &model_health,
                remaining_secs,
                Some(&snapshot.window_info.title),
                Some(&snapshot.window_info.process_name),
            );
            commands::store_runtime_signal(&app_handle, Some(signal));
            store_model_cooldown_judgment(
                &app_handle,
                remaining_secs,
                Some(recent_window_activity.clone()),
            );
            if !model_health.cooldown_signal_recorded {
                log_model_cooldown_action(
                    &logger,
                    &snapshot.window_info.title,
                    remaining_secs,
                    model_health.current_model(),
                    model_health.last_error_text.as_deref(),
                );
                model_health.mark_cooldown_signal_recorded();
            }
            set_tray_state(&app_handle, TrayState::Idle);
            commands::emit_state_update(&app_handle);
            thread::sleep(poll_interval);
            continue;
        }

        // Step 6: Build compact local context and call model - returns raw output without parsing
        let popup_debug = build_popup_context_debug(
            &logger,
            &snapshot.window_info.title,
            &snapshot.window_info.process_name,
            &recent_window_activity,
        );
        let popup_context = popup_debug.final_context.clone();
        let popup_context_preview: String = popup_context.chars().take(240).collect();
        log::debug!(
            "Popup context built ({} chars): {}",
            popup_context.len(),
            popup_context_preview
        );

        let mut call_config = active_config.clone();
        call_config.model_name = model_health.current_model().to_string();
        let model_client = ModelClient::new(call_config);
        let raw_output = match model_client.call_raw_with_context_from(
            &snapshot,
            &recent_window_activity,
            Some(&popup_context),
            "main_loop",
        ) {
            Ok(output) => {
                model_health.record_success();
                commands::store_runtime_signal(&app_handle, None);
                output
            }
            Err(e) => {
                model_health.record_error(&e);
                log::error!("Model call failed: {}", e);
                if model_health.is_cooling_down() {
                    let remaining_secs = model_health.cooldown_remaining_secs();
                    let signal = build_model_cooldown_signal(
                        &model_health,
                        remaining_secs,
                        Some(&snapshot.window_info.title),
                        Some(&snapshot.window_info.process_name),
                    );
                    commands::store_runtime_signal(&app_handle, Some(signal));
                    if !model_health.cooldown_signal_recorded {
                        log_model_cooldown_action(
                            &logger,
                            &snapshot.window_info.title,
                            remaining_secs,
                            model_health.current_model(),
                            model_health.last_error_text.as_deref(),
                        );
                        model_health.mark_cooldown_signal_recorded();
                    }
                    set_tray_state(&app_handle, TrayState::Idle);
                    commands::store_pending_confirmation(&app_handle, None);
                    store_model_cooldown_judgment(
                        &app_handle,
                        remaining_secs,
                        Some(recent_window_activity.clone()),
                    );
                    commands::emit_state_update(&app_handle);
                    thread::sleep(poll_interval);
                    continue;
                }
                // Recovery-to-decision bridge: classify failure, record recovery,
                // and create a decision item for the user to resolve.
                let recovery_trace_id =
                    format!("recovery-{}", chrono::Utc::now().timestamp_millis());
                match crate::recovery::create_recovery_decision_from_failure(
                    &recovery_trace_id,
                    &e,
                    "model_error",
                ) {
                    Ok((record, decision)) => {
                        log::warn!(
                            "[RECOVERY] recovery_id={} failure_type={:?} decision_id={}",
                            record.id,
                            record.failure_type,
                            decision.id
                        );
                    }
                    Err(rec_err) => {
                        log::warn!("[RECOVERY] Failed to create recovery decision: {}", rec_err);
                    }
                }
                set_tray_state(&app_handle, TrayState::Idle);
                // Clear stale pending confirmation when model is unreachable
                // (prevents stale popups from persisting when Ollama is down)
                commands::store_pending_confirmation(&app_handle, None);
                store_error_judgment(
                    &app_handle,
                    &logger,
                    &mut last_error_signature,
                    "MODEL_ERROR",
                    &snapshot.window_info.title,
                    &e,
                    Some(recent_window_activity.clone()),
                );
                commands::emit_state_update(&app_handle);
                thread::sleep(poll_interval);
                continue;
            }
        };

        last_error_signature = None;
        monitor.update_last_title(&snapshot.window_info.title);
        last_evaluated_window_title = snapshot.window_info.title.clone();
        last_evaluated_at = Some(snapshot.timestamp);

        log::info!(
            "Model raw output ({} chars, {}ms, model={}): {}",
            raw_output.raw_text.len(),
            raw_output.call_duration_ms,
            raw_output.model_name,
            &raw_output.raw_text[..raw_output
                .raw_text
                .char_indices()
                .take(200)
                .last()
                .map(|(i, c)| i + c.len_utf8())
                .unwrap_or(0)]
        );
        commands::store_prompt_debug(
            &app_handle,
            Some(PromptDebugInfo {
                request_source: "main_loop".to_string(),
                model_name: raw_output.model_name.clone(),
                prompt_text: raw_output.prompt_text.clone(),
                popup_context: popup_context.clone(),
                channels: popup_debug
                    .channels
                    .iter()
                    .map(|(channel, content)| PromptDebugChannel {
                        channel: channel.clone(),
                        content: content.clone(),
                    })
                    .collect(),
            }),
        );
        // Step 5: Desktop interaction contract: only an explicit agent tool call requests UI.
        let window_title = snapshot.window_info.title.clone();
        let popup_inspection =
            crate::popup_tool::inspect_request_user_attention(&raw_output.raw_text);
        let popup_tool_request = match &popup_inspection {
            crate::popup_tool::PopupToolInspection::Request(request) => Some(request.clone()),
            crate::popup_tool::PopupToolInspection::Malformed { reason } => {
                log::warn!(
                    "Ignored malformed desktop tool call trace_id={}: {}",
                    raw_output.trace_id,
                    reason
                );
                None
            }
            crate::popup_tool::PopupToolInspection::EmptyMessage => {
                log::warn!(
                    "Ignored empty desktop tool call message trace_id={}",
                    raw_output.trace_id
                );
                None
            }
            _ => None,
        };
        let popup_requested = popup_tool_request.is_some();
        let display_model_text = model_output_for_workbench(
            &raw_output.raw_text,
            popup_tool_request
                .as_ref()
                .map(|request| request.message.as_str()),
        );
        let no_popup_reason = match &popup_inspection {
            crate::popup_tool::PopupToolInspection::NoMarker => "observation_recorded",
            crate::popup_tool::PopupToolInspection::Malformed { .. } => "malformed_tool_call",
            crate::popup_tool::PopupToolInspection::UnsupportedTool { .. } => {
                "unsupported_tool_call"
            }
            crate::popup_tool::PopupToolInspection::EmptyMessage => "empty_tool_message",
            crate::popup_tool::PopupToolInspection::Request(_) => "popup_requested",
        };

        crate::experience_recorder::record_model_output(
            &raw_output.trace_id,
            &window_title,
            &snapshot.window_info.process_name,
            &raw_output.model_name,
            &raw_output.raw_text,
            raw_output.captured_at,
            raw_output.call_duration_ms,
        );

        let original_judgment = if popup_requested {
            "desktop_tool_call=request_user_attention"
        } else {
            no_popup_reason
        }
        .to_string();
        let execution_result_str = if popup_requested {
            "popup_requested"
        } else {
            no_popup_reason
        }
        .to_string();
        let state = app_handle.state::<AppState>();
        if let Err(error) = state.logger.log_factual(FactualActionRecord {
            timestamp: chrono::Utc::now().timestamp(),
            trace_id: Some(raw_output.trace_id.clone()),
            session_id: None,
            window_title: window_title.clone(),
            event_type: FactualEventType::ModelOutput,
            system_route: SystemRoute::Unknown,
            original_judgment,
            execution_result_str,
            raw_model_text: Some(raw_output.raw_text.clone()),
            model_name: Some(raw_output.model_name.clone()),
            captured_at: Some(raw_output.captured_at),
            call_started_at: Some(raw_output.call_started_at),
            call_duration_ms: Some(raw_output.call_duration_ms),
            execution_result: None,
            error_text: None,
            user_feedback: None,
            request_source: Some("main_loop".to_string()),
            has_image: Some(true),
            http_status: None,
            transport_error: None,
        }) {
            log::error!("Failed to log raw model output: {}", error);
        }

        let system_action: String;
        let display_status_label: String;

        if let Some(tool_request) = popup_tool_request {
            // --- Autonomy Budget Gate ---
            let autonomy_state = app_handle.state::<crate::autonomy::AutonomyState>();
            let autonomy_budget = autonomy_state
                .budget
                .lock()
                .map(|mut b| {
                    b.record_tool_call();
                    b.clone()
                })
                .unwrap_or_else(|_| crate::autonomy::AutonomyBudget::default_budget());

            if autonomy_budget.mode == crate::autonomy::AutonomyMode::ObserveOnly {
                log::info!(
                    "[AUTONOMY] ObserveOnly mode — skipping popup dispatch for trace_id={}",
                    raw_output.trace_id
                );
                system_action = "observed-only".to_string();
                display_status_label = "需要确认但当前仅观察".to_string();
                // Fall through to else branch behavior
            } else if autonomy_budget.is_exhausted() {
                let reason = autonomy_budget
                    .exhaustion_reason()
                    .unwrap_or_else(|| "unknown".to_string());
                log::warn!(
                    "[AUTONOMY] Budget exhausted ({}), creating decision instead of dispatching",
                    reason
                );
                // Create a decision item for user to resolve
                let decision = crate::decision_queue::create_decision(
                    &raw_output.trace_id,
                    "budget_exhaustion",
                    &raw_output.trace_id,
                    "Autonomy budget exhausted — dispatch blocked",
                    &reason,
                    "reset_budget",
                    vec!["dismiss".to_string()],
                    vec![],
                    "high",
                );
                if let Err(e) = crate::decision_queue::append_decision(&decision) {
                    log::warn!("[DECISION_QUEUE] Failed to append decision: {}", e);
                }
                system_action = "budget-exhausted".to_string();
                display_status_label = "自治预算已用尽".to_string();
            } else {
                // OutputInbox: if a pending confirmation already exists, enqueue instead of overwriting
                {
                    let state_check = app_handle.state::<AppState>();
                    let has_existing = match state_check.pending_confirmation.read() {
                        Ok(guard) => guard.is_some(),
                        Err(poisoned) => poisoned.into_inner().is_some(),
                    };
                    drop(state_check);
                    if has_existing {
                        inbox.enqueue(QueuedOutput {
                            task_text: tool_request.message.clone(),
                            trace_id: raw_output.trace_id.clone(),
                            source_window: window_title.clone(),
                            source_process: snapshot.window_info.process_name.clone(),
                            created_at: chrono::Utc::now().timestamp(),
                        });
                        log::info!(
                            "[OUTPUT_INBOX] Pending confirmation already exists, enqueued trace_id={}",
                            raw_output.trace_id
                        );
                        system_action = "enqueued".to_string();
                        display_status_label = "已排队等待确认".to_string();
                        // Skip the rest of the dispatch — will be processed when current popup is handled
                        // Fall through to the state update section
                        set_tray_state(&app_handle, TrayState::Idle);
                        let last_judgment = JudgmentInfo {
                            judgment: "desktop_tool_call=request_user_attention".to_string(),
                            model_text: model_output_for_workbench(
                                &raw_output.raw_text,
                                Some(tool_request.message.as_str()),
                            ),
                            status_label: display_status_label,
                            confidence_score: 0.0,
                            grounds: raw_output.raw_text.clone(),
                            system_action,
                            recent_window_activity: Some(recent_window_activity.clone()),
                        };
                        commands::store_last_judgment(&app_handle, Some(last_judgment));
                        commands::emit_state_update(&app_handle);
                        thread::sleep(poll_interval);
                        continue;
                    }
                }

                // Create pending confirmation with the agent-provided tool message as task content.
                let trace_id = raw_output.trace_id.clone();
                let content_text = tool_request.message.clone();

                // --- Decision Queue: record the dispatch decision ---
                let decision = crate::decision_queue::create_decision(
                    &trace_id,
                    "dispatch_confirmation",
                    &trace_id,
                    &format!(
                        "Dispatch: {}",
                        &content_text[..content_text
                            .char_indices()
                            .take(80)
                            .last()
                            .map(|(i, c)| i + c.len_utf8())
                            .unwrap_or(0)]
                    ),
                    "Model requested user attention popup",
                    "confirm_dispatch",
                    vec!["dismiss".to_string(), "defer".to_string()],
                    vec![],
                    "medium",
                );
                if let Err(e) = crate::decision_queue::append_decision(&decision) {
                    log::warn!("[DECISION_QUEUE] Failed to append decision: {}", e);
                }

                let notification_pending = crate::types::NotificationPending::new(
                    trace_id.clone(),
                    content_text.clone(),
                    None,
                );

                system_action = "awaiting-confirmation".to_string();
                display_status_label = "等待用户确认".to_string();
                let pending_confirmation = Some(PendingConfirmationInfo {
                    trace_id,
                    task_text: content_text.clone(),
                    user_how: None,
                    source_window: window_title.clone(),
                    source_process: snapshot.window_info.process_name.clone(),
                    created_at: chrono::Utc::now().timestamp(),
                    recent_window_activity: Some(recent_window_activity.clone()),
                    runtime_context: Some(popup_context.clone()),
                });

                if let Some(ref pc) = pending_confirmation {
                    log::debug!(
                        "[MAIN_LOOP] Storing pending confirmation, trace_id={}",
                        pc.trace_id
                    );
                    let store_result = commands::store_current_task_safe(&app_handle, None);
                    log::debug!("[MAIN_LOOP] store_current_task result: {:?}", store_result);
                    let relay_result = commands::store_relay_execution_safe(&app_handle, None);
                    log::debug!(
                        "[MAIN_LOOP] store_relay_execution result: {:?}",
                        relay_result
                    );
                    let confirm_result =
                        commands::store_pending_confirmation_safe(&app_handle, Some(pc.clone()));
                    log::debug!(
                        "[MAIN_LOOP] store_pending_confirmation result: {:?}",
                        confirm_result
                    );
                }

                if let Err(e) = crate::notification_manager::send_confirmation_notification(
                    &notification_pending,
                ) {
                    log::error!("Failed to send confirmation notification: {}", e);
                    if let Some(window) = app_handle.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                } else {
                    crate::runtime_state::record_popup();
                    crate::experience_recorder::record_popup_displayed(
                        &notification_pending.trace_id,
                        &window_title,
                        &snapshot.window_info.process_name,
                        &content_text,
                    );
                }
            } // end autonomy else (normal dispatch path)
        } else {
            system_action = if matches!(
                &popup_inspection,
                crate::popup_tool::PopupToolInspection::NoMarker
            ) {
                "observation-recorded".to_string()
            } else {
                no_popup_reason.to_string()
            };
            display_status_label = if matches!(
                &popup_inspection,
                crate::popup_tool::PopupToolInspection::NoMarker
            ) {
                "已记录观察".to_string()
            } else {
                "工具调用未生效".to_string()
            };
            log::debug!(
                "[MAIN_LOOP] No popup request accepted, trace_id={}, reason={}",
                raw_output.trace_id,
                no_popup_reason
            );
        }

        // Step 7: Reset to running state
        set_tray_state(&app_handle, TrayState::Idle);

        // Step 8: Send state update to frontend
        let last_judgment = JudgmentInfo {
            judgment: if popup_requested {
                "desktop_tool_call=request_user_attention"
            } else {
                no_popup_reason
            }
            .to_string(),
            model_text: display_model_text,
            status_label: display_status_label,
            confidence_score: 0.0,
            grounds: raw_output.raw_text.clone(),
            system_action,
            recent_window_activity: Some(recent_window_activity.clone()),
        };
        commands::store_last_judgment(&app_handle, Some(last_judgment));
        commands::emit_state_update(&app_handle);

        log::debug!(
            "[MAIN_LOOP] Iteration complete, entering sleep for {:?}",
            poll_interval
        );

        // Step 10: Wait for poll interval
        thread::sleep(poll_interval);
    }
}

/// Run update check in background
async fn run_update_check(app_handle: &AppHandle) -> Result<(), String> {
    use crate::updater::UpdateChecker;

    let current_version = env!("CARGO_PKG_VERSION");
    let checker = UpdateChecker::new(current_version.to_string());

    let response = checker.check().await?;

    // Update last_check_at in config
    let state = app_handle.state::<AppState>();
    let mut config = state.config.read().map_or_else(
        |p| {
            log::error!("[LOCK_POISON] config read lock poisoned");
            p.into_inner().clone()
        },
        |g| g.clone(),
    );
    config.last_check_at = Some(chrono::Utc::now().to_rfc3339());
    if let Err(e) = config.save() {
        log::warn!("Failed to save config after update check: {}", e);
    } else {
        match state.config.write() {
            Ok(mut guard) => *guard = config,
            Err(poisoned) => {
                log::error!("[LOCK_POISON] config write lock poisoned, recovering");
                *poisoned.into_inner() = config;
            }
        }
    }

    if response.needs_update {
        log::info!(
            "Update available: {}, downloading...",
            response.latest_version
        );

        let download_url = response.download_url.clone();
        let signature = response.signature.clone();
        let app = app_handle.clone();

        tauri::async_runtime::spawn(async move {
            match checker.download(&download_url, &signature).await {
                Ok(msi_path) => match checker.install(&msi_path) {
                    Ok(_) => {
                        log::info!("Update installed, state set to Pending");
                        let state = app.state::<AppState>();
                        let update_state = UpdateState::Pending {
                            version: response.latest_version.clone(),
                            installed_at: chrono::Utc::now(),
                        };
                        *state.update_state.write().unwrap() = update_state.clone();
                        let _ = save_update_state(&update_state);
                        let _ = app.emit("update-ready", &response.latest_version);
                    }
                    Err(e) => log::error!("Update install failed: {}", e),
                },
                Err(e) => log::error!("Update download failed: {}", e),
            }
        });
    }

    Ok(())
}

/// Set the tray state in AppState
fn set_tray_state(app_handle: &AppHandle, state: TrayState) {
    let app_state = app_handle.state::<AppState>();
    let guard = app_state.tray_state.write();
    match guard {
        Ok(mut g) => *g = state,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] tray_state write lock poisoned, recovering");
            *poisoned.into_inner() = state;
        }
    }
}

fn should_skip_unchanged_window(
    config: &Config,
    window_title: &str,
    current_timestamp: i64,
    last_evaluated_window_title: &str,
    last_evaluated_at: Option<i64>,
    title_changed: bool,
) -> bool {
    if !config.window_change_detection {
        return false;
    }

    if title_changed {
        return false;
    }

    if window_title != last_evaluated_window_title {
        return false;
    }

    let recheck_secs = config.same_window_recheck_secs.max(1) as i64;
    let elapsed = last_evaluated_at
        .map(|timestamp| current_timestamp.saturating_sub(timestamp))
        .unwrap_or(recheck_secs);

    elapsed < recheck_secs
}

fn store_error_judgment(
    app_handle: &AppHandle,
    logger: &ActionLogger,
    last_error_signature: &mut Option<String>,
    error_kind: &str,
    window_title: &str,
    message: &str,
    recent_window_activity: Option<String>,
) {
    let judgment = JudgmentInfo {
        judgment: error_kind.to_string(),
        model_text: user_facing_error_text(error_kind, message),
        status_label: "ERROR".to_string(),
        confidence_score: 0.0,
        grounds: message.to_string(),
        system_action: "error".to_string(),
        recent_window_activity,
    };
    commands::store_last_judgment(app_handle, Some(judgment.clone()));

    let signature = format!("{}:{}:{}", error_kind, window_title, message);
    if last_error_signature.as_deref() == Some(signature.as_str()) {
        return;
    }

    *last_error_signature = Some(signature);
    let record = ActionRecord {
        timestamp: chrono::Utc::now().timestamp(),
        trace_id: None,
        session_id: None,
        window_title: window_title.to_string(),
        judgment: judgment.judgment,
        model_text: judgment.model_text,
        status_label: judgment.status_label,
        confidence_score: judgment.confidence_score,
        grounds: judgment.grounds,
        system_action: judgment.system_action,
        content_text: None,
        result_text: None,
        error_text: Some(message.to_string()),
        user_feedback: None,
        model_name: None,
        captured_at: None,
        call_started_at: None,
        call_duration_ms: None,
        request_source: Some("main_loop".to_string()),
        has_image: None,
        http_status: None,
        transport_error: None,
    };

    if let Err(e) = logger.log(record) {
        log::error!("Failed to log error action: {}", e);
    }
}

fn build_model_cooldown_signal(
    model_health: &ModelHealth,
    remaining_secs: u64,
    window_title: Option<&str>,
    process_name: Option<&str>,
) -> RuntimeSignalInfo {
    let observed_at = chrono::Utc::now().timestamp();
    let error_text = model_health.last_error_text.clone().unwrap_or_default();
    RuntimeSignalInfo {
        signal_id: format!("model-health-{observed_at}"),
        source: "main_loop".to_string(),
        observed_at,
        window_title: window_title.map(|value| value.to_string()),
        process_name: process_name.map(|value| value.to_string()),
        facts: vec![
            format!("same_error_count={}", model_health.consecutive_errors),
            "request_source=main_loop".to_string(),
            format!("model_name={}", model_health.current_model()),
            format!("cooldown_remaining_seconds={remaining_secs}"),
            format!("error_text={}", truncate_chars(&error_text, 240)),
        ],
        source_refs: vec!["main_loop:model_health".to_string()],
        raw_excerpt: if error_text.is_empty() {
            None
        } else {
            Some(truncate_chars(&error_text, 500))
        },
    }
}

fn store_model_cooldown_judgment(
    app_handle: &AppHandle,
    remaining_secs: u64,
    recent_window_activity: Option<String>,
) {
    let text = format!("模型暂时不可用，观察暂停 {} 秒", remaining_secs);
    commands::store_last_judgment(
        app_handle,
        Some(JudgmentInfo {
            judgment: "MODEL_COOLDOWN".to_string(),
            model_text: text.clone(),
            status_label: text,
            confidence_score: 0.0,
            grounds: "request_source=main_loop".to_string(),
            system_action: "model-cooldown".to_string(),
            recent_window_activity,
        }),
    );
}

fn log_model_cooldown_action(
    logger: &ActionLogger,
    window_title: &str,
    remaining_secs: u64,
    model_name: &str,
    error_text: Option<&str>,
) {
    let error_text = error_text.unwrap_or_default();
    if let Err(error) = logger.log_factual(FactualActionRecord {
        timestamp: chrono::Utc::now().timestamp(),
        trace_id: None,
        session_id: None,
        window_title: window_title.to_string(),
        event_type: FactualEventType::ModelError,
        system_route: SystemRoute::Unknown,
        original_judgment: "MODEL_COOLDOWN".to_string(),
        execution_result_str: format!("model-cooldown:{remaining_secs}s"),
        raw_model_text: None,
        model_name: Some(model_name.to_string()),
        captured_at: None,
        call_started_at: None,
        call_duration_ms: None,
        execution_result: Some(format!("cooldown_remaining_seconds={remaining_secs}")),
        error_text: Some(error_text.to_string()),
        user_feedback: None,
        request_source: Some("main_loop".to_string()),
        has_image: None,
        http_status: None,
        transport_error: Some(error_text.to_string()),
    }) {
        log::error!("Failed to log model cooldown action: {}", error);
    }
}

fn truncate_chars(value: &str, max_chars: usize) -> String {
    if value.chars().count() <= max_chars {
        return value.to_string();
    }
    value.chars().take(max_chars).collect()
}

fn decode_screenshot_base64(encoded: &str) -> Option<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(encoded).ok()
}

#[cfg(test)]
mod tests {
    use super::should_skip_unchanged_window;
    use super::{ModelHealth, OutputInbox, QueuedOutput};
    use crate::config::Config;
    use std::time::{Duration, Instant};

    #[test]
    fn unchanged_window_skips_before_recheck_deadline() {
        let config = Config::default();
        assert!(should_skip_unchanged_window(
            &config,
            "Claude Code",
            110,
            "Claude Code",
            Some(100),
            false,
        ));
    }

    #[test]
    fn unchanged_window_rechecks_after_deadline() {
        let config = Config::default();
        assert!(!should_skip_unchanged_window(
            &config,
            "Claude Code",
            200,
            "Claude Code",
            Some(100),
            false,
        ));
    }

    #[test]
    fn output_inbox_enqueue_dequeue_fifo() {
        let inbox = OutputInbox::new();
        assert_eq!(inbox.len(), 0);
        assert!(inbox.dequeue().is_none());

        inbox.enqueue(QueuedOutput {
            task_text: "first".to_string(),
            trace_id: "t1".to_string(),
            source_window: "window1".to_string(),
            source_process: "proc1".to_string(),
            created_at: 1000,
        });
        inbox.enqueue(QueuedOutput {
            task_text: "second".to_string(),
            trace_id: "t2".to_string(),
            source_window: "window2".to_string(),
            source_process: "proc2".to_string(),
            created_at: 2000,
        });
        assert_eq!(inbox.len(), 2);

        let first = inbox.dequeue().unwrap();
        assert_eq!(first.trace_id, "t1");
        assert_eq!(first.task_text, "first");
        assert_eq!(inbox.len(), 1);

        let second = inbox.dequeue().unwrap();
        assert_eq!(second.trace_id, "t2");
        assert_eq!(second.task_text, "second");
        assert_eq!(inbox.len(), 0);

        assert!(inbox.dequeue().is_none());
    }

    #[test]
    fn model_health_enters_cooldown_after_three_transport_errors() {
        let mut health = ModelHealth::new("qwen3-vl:4b".to_string());
        let now = Instant::now();

        health.record_error_at("模型调用繁忙：当前 memory_consolidation", now);
        assert!(!health.is_cooling_down_at(now));
        health.record_error_at(
            "HTTP request failed while calling Ollama",
            now + Duration::from_secs(1),
        );
        assert!(!health.is_cooling_down_at(now + Duration::from_secs(1)));
        health.record_error_at("request timed out", now + Duration::from_secs(2));

        assert!(health.is_cooling_down_at(now + Duration::from_secs(2)));
        assert_eq!(
            health.cooldown_remaining_secs_at(now + Duration::from_secs(2)),
            60
        );
    }

    #[test]
    fn model_health_success_clears_error_count_and_cooldown() {
        let mut health = ModelHealth::new("qwen3-vl:4b".to_string());
        let now = Instant::now();

        health.record_error_at("模型调用繁忙", now);
        health.record_error_at("HTTP request failed", now + Duration::from_secs(1));
        health.record_error_at("timed out", now + Duration::from_secs(2));
        assert!(health.is_cooling_down_at(now + Duration::from_secs(2)));

        health.record_success();

        assert_eq!(health.consecutive_errors, 0);
        assert!(!health.is_cooling_down_at(now + Duration::from_secs(3)));
        assert!(health.last_error_text.is_none());
    }
}

fn log_follow_up_action(
    logger: &ActionLogger,
    window_title: &str,
    judgment: &str,
    model_text: &str,
    system_action: &str,
) {
    let record = ActionRecord {
        timestamp: chrono::Utc::now().timestamp(),
        trace_id: None,
        session_id: None,
        window_title: window_title.to_string(),
        judgment: judgment.to_string(),
        model_text: model_text.to_string(),
        status_label: judgment.to_string(),
        confidence_score: 0.0,
        grounds: model_text.to_string(),
        system_action: system_action.to_string(),
        content_text: Some(model_text.to_string()),
        result_text: None,
        error_text: None,
        user_feedback: None,
        model_name: None,
        captured_at: None,
        call_started_at: None,
        call_duration_ms: None,
        request_source: Some("main_loop".to_string()),
        has_image: None,
        http_status: None,
        transport_error: None,
    };

    if let Err(e) = logger.log(record) {
        log::error!("Failed to log follow-up action: {}", e);
    }
}

fn user_facing_error_text(error_kind: &str, message: &str) -> String {
    match error_kind {
        "MODEL_ERROR" => format!(
            "模型调用失败，请检查 Ollama 地址、模型名称或服务状态：{}",
            message
        ),
        "CAPTURE_ERROR" => format!("窗口捕获失败，当前没有可分析的窗口信息：{}", message),
        "EXECUTOR_ERROR" => format!("结果执行失败，系统没有完成提示动作：{}", message),
        _ => message.to_string(),
    }
}

fn model_output_for_workbench(raw_text: &str, confirmation_message: Option<&str>) -> String {
    let mut display_text = strip_cozmio_tool_call_blocks(raw_text).trim().to_string();
    if display_text.is_empty() {
        display_text = "模型未返回观察。".to_string();
    }

    if let Some(message) = confirmation_message {
        display_text.push_str(
            "
需要用户确认：",
        );
        display_text.push_str(message.trim());
    }

    display_text
}

fn strip_cozmio_tool_call_blocks(input: &str) -> String {
    const TOOL_OPEN: &str = "<cozmio_tool_call>";
    const TOOL_CLOSE: &str = "</cozmio_tool_call>";

    let mut remaining = input;
    let mut output = String::new();

    loop {
        let Some(start) = remaining.find(TOOL_OPEN) else {
            output.push_str(remaining);
            break;
        };

        output.push_str(&remaining[..start]);
        let body_start = start + TOOL_OPEN.len();
        let Some(relative_end) = remaining[body_start..].find(TOOL_CLOSE) else {
            break;
        };
        let block_end = body_start + relative_end + TOOL_CLOSE.len();
        remaining = &remaining[block_end..];
    }

    output.trim().to_string()
}

fn contains_section(text: &str, label: &str) -> bool {
    text.lines()
        .any(|line| line.trim_start().starts_with(label))
}
