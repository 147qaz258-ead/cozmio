use crate::commands::{build_state_update, emit_state_update, AppState};
use crate::config::Config;
use crate::logging::ActionRecord;
use crate::runtime::app_running::{is_running, set_running};
use crate::runtime::tray::TrayState;
use crate::runtime::ui_state::StateUpdate;
use tauri::{Emitter, Manager, State};

#[tauri::command]
pub fn runtime_get_manifest(
) -> Result<crate::runtime::capability_manifest::RuntimeCapabilityManifest, String> {
    crate::runtime::capability_manifest::build_runtime_manifest()
}

#[tauri::command]
pub fn runtime_list_sessions(
) -> Result<Vec<crate::runtime::session_manifest::RuntimeSessionSummary>, String> {
    crate::runtime::session_manifest::list_runtime_sessions()
}

#[tauri::command]
pub fn runtime_get_session(
    session_id: String,
) -> Result<crate::runtime::session_manifest::RuntimeSessionDetail, String> {
    crate::runtime::session_manifest::get_runtime_session(&session_id)
}

#[tauri::command]
pub fn runtime_list_artifacts(
    session_id: Option<String>,
) -> Result<Vec<crate::runtime::artifact_manifest::RuntimeArtifactSummary>, String> {
    crate::runtime::artifact_manifest::list_runtime_artifacts(session_id.as_deref())
}

#[tauri::command]
pub fn runtime_read_artifact(
    artifact_id: String,
) -> Result<crate::runtime::artifact_manifest::RuntimeArtifact, String> {
    crate::runtime::artifact_manifest::read_runtime_artifact(&artifact_id)
}

#[tauri::command]
pub fn runtime_list_events(
    session_id: String,
    run_id: Option<String>,
    from_seq: Option<u64>,
    limit: Option<usize>,
) -> Result<crate::runtime::event_manifest::RuntimeEventPage, String> {
    crate::runtime::event_manifest::runtime_list_events(
        &session_id,
        run_id.as_deref(),
        from_seq,
        limit,
    )
}

#[tauri::command]
pub async fn runtime_invoke_action(
    app: tauri::AppHandle,
    capability_id: String,
    action_id: String,
    params: Option<serde_json::Value>,
) -> Result<serde_json::Value, String> {
    let params = params.unwrap_or(serde_json::Value::Object(Default::default()));
    let result = crate::runtime::action_facade::runtime_invoke_action(
        app,
        &capability_id,
        &action_id,
        params,
    )
    .await?;
    match result {
        crate::runtime::action_facade::RuntimeActionResult::String(s) => {
            Ok(serde_json::Value::String(s))
        }
        crate::runtime::action_facade::RuntimeActionResult::Json(v) => Ok(v),
        crate::runtime::action_facade::RuntimeActionResult::Empty => Ok(serde_json::Value::Null),
    }
}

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
    let saved_root = merge_legacy_config_into_root_config(&config)?;
    crate::runtime::config::save_root_config(&saved_root)?;
    let saved_config =
        crate::runtime::config::EffectiveConfig { root: saved_root }.to_legacy_config();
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

fn merge_legacy_config_into_root_config(
    config: &Config,
) -> Result<crate::runtime::config::CozmioConfig, String> {
    let mut root = crate::runtime::config::load_root_config()?;
    let mapped = crate::runtime::config::migrate::map_legacy_to_new(config);
    root.models.providers = mapped.models.providers;
    root.models.routes = mapped.models.routes;
    root.models.default_route = mapped.models.default_route;
    root.agents = mapped.agents;
    root.screen.enabled = mapped.screen.enabled;
    root.screen.screenpipe_base_url = mapped.screen.screenpipe_base_url;
    root.screen.screenpipe_content_type = mapped.screen.screenpipe_content_type;
    root.screen.import_limit = mapped.screen.import_limit;
    root.screen.poll_interval_secs = mapped.screen.poll_interval_secs;
    root.screen.same_window_recheck_secs = mapped.screen.same_window_recheck_secs;
    root.ocr.backend_id = mapped.ocr.backend_id;
    root.ocr.device = mapped.ocr.device;
    root.ocr.det_limit_side_len = mapped.ocr.det_limit_side_len;
    root.ocr.confidence_floor_for_world = mapped.ocr.confidence_floor_for_world;
    root.memory.root = mapped.memory.root;
    root.memory.flywheel_enabled = mapped.memory.flywheel_enabled;
    root.memory.maintenance_mode = mapped.memory.maintenance_mode;
    root.memory.consolidation_model = mapped.memory.consolidation_model;
    root.memory.curator_model = mapped.memory.curator_model;
    root.memory.curator_nightly_hour = mapped.memory.curator_nightly_hour;
    Ok(root)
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
    crate::runtime::state::record_running_state();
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
    crate::runtime::state::record_running_state();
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
pub fn get_runtime_state() -> Result<crate::runtime::state::RuntimeState, String> {
    Ok(crate::runtime::state::read_state())
}

/// Get the current UI snapshot, including cached window and judgment data.
#[tauri::command]
pub fn get_ui_state(state: State<AppState>) -> Result<StateUpdate, String> {
    Ok(build_state_update(state.inner()))
}

/// Returns the absolute path to the root runtime config file (cozmio.json).
#[tauri::command]
pub fn get_runtime_config_path() -> Result<String, String> {
    crate::runtime::config::config_file_path().map(|p| p.to_string_lossy().into_owned())
}

/// Load the root runtime config (cozmio.json).
#[tauri::command]
pub fn get_runtime_config() -> Result<crate::runtime::config::CozmioConfig, String> {
    crate::runtime::config::load_root_config()
}

/// Save the root runtime config (cozmio.json).
#[tauri::command]
pub fn save_runtime_config(
    app: tauri::AppHandle,
    state: State<AppState>,
    config: crate::runtime::config::CozmioConfig,
) -> Result<(), String> {
    crate::runtime::config::save_root_config(&config)?;
    let legacy_config = crate::runtime::config::EffectiveConfig { root: config }.to_legacy_config();
    match state.config.write() {
        Ok(mut guard) => *guard = legacy_config,
        Err(poisoned) => {
            log::error!("[LOCK_POISON] config write lock poisoned, recovering");
            *poisoned.into_inner() = crate::runtime::config::load_effective_config()
                .map(|effective| effective.to_legacy_config())
                .unwrap_or_default();
        }
    }
    emit_state_update(&app);
    Ok(())
}

/// RP-30: Respond to a foreground intervention by writing a feedback record
/// to the perception bus.
///
/// Maps the frontend response string ("do" / "dont" / "skip") to a
/// `UserAction`, constructs a feedback `BusRecordV1`, and appends it to
/// the perception bus jsonl. The `changelog_ref` field carries the
/// `intervention_id` so downstream consumers can link feedback to the
/// original intervention.
///
/// For v1, a fresh `BusWriter` is created per call (feedback writes are
/// infrequent — once per intervention — so the overhead is acceptable).
#[tauri::command]
pub fn respond_to_intervention(
    intervention_id: String,
    response: String,
    session_id: Option<String>,
) -> Result<(), String> {
    let action = cozmio_judgment::implicit_feedback::response_to_user_action(&response);

    log::info!(
        "[intervention] response received: intervention_id={} response={} action={:?}",
        intervention_id,
        response,
        action
    );

    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");

    let sid = session_id.unwrap_or_else(|| "unknown".to_string());

    cozmio_judgment::implicit_feedback::write_feedback_to_bus(
        &data_dir,
        &intervention_id,
        &sid,
        action,
    )?;

    Ok(())
}
