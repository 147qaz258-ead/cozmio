#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_model_router;
mod agent_query_api;
mod app_running;
mod archive;
mod built_in_source_adapter;
mod chat_commands;
mod claude_code_observer;
mod commands;
mod config;
mod context_budget;
mod context_budget_gate;
mod context_budget_runtime;
mod context_compactor;
mod daily_context_summary;
mod eval_commands;
mod evaluation;
mod experience_recorder;
mod external_task_trace;
mod fact_stream;
mod hardware_pebble;
mod logging;
#[cfg(feature = "legacy_popup_loop")]
mod main_loop;
mod memory_commands;
mod memory_consolidation;
mod memory_curator;
mod memory_runtime;
mod mini_window;
mod model_call_coordinator;
mod model_client;
mod model_run_trace;
mod model_route_registry;
mod notification_manager;
mod permission_budget;
mod protocol_handler;
mod recall_agent;
mod relay_bridge;
mod resource_probe;
mod run_guide;
mod runtime;
mod runtime_data_contract;
mod runtime_state;
mod screen_memory;
mod skill_profile_store;
mod stage1_report;
mod subagent;
mod project_memory;
mod trace_journal;
mod trace_ledger;
mod tray;
mod types;
mod ui_state;
mod updater;
mod window_monitor;
mod world_projector;

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

fn get_log_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("cozmio.log")
}

fn setup_file_logging() {
    // 创建日志目录
    if let Some(log_dir) = get_log_path().parent() {
        let _ = std::fs::create_dir_all(log_dir);
    }

    // 使用 Mutex 包装文件句柄，确保线程安全
    static LOG_FILE: OnceLock<Mutex<File>> = OnceLock::new();

    // 打开文件用于写入（截断模式，每次启动清空）
    if let Ok(file) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&get_log_path())
    {
        LOG_FILE.set(Mutex::new(file)).ok();
    }

    // 初始化 env_logger，将所有日志写入文件
    env_logger::Builder::from_default_env()
        .filter_level(log::LevelFilter::Info)
        .format(move |buf, record| {
            let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
            let msg = format!(
                "{} [{}] {} - {}:{} | {}\n",
                timestamp,
                record.level(),
                record.target(),
                record.file().unwrap_or("unknown"),
                record.line().unwrap_or(0),
                record.args()
            );

            // 同时写入文件（如果文件可用）
            if let Some(file) = LOG_FILE.get() {
                if let Ok(mut f) = file.lock() {
                    let _ = f.write_all(msg.as_bytes());
                    let _ = f.flush();
                }
            }

            // 同时输出到 stderr（开发时可见）
            writeln!(buf, "{}", msg.trim())
        })
        .init();

    log::info!("File logging initialized at {:?}", get_log_path());
}

pub fn get_app_handle() -> Option<&'static tauri::AppHandle> {
    APP_HANDLE.get()
}

use commands::AppState;

fn main() {
    // Set up panic hook to log panics to file before process terminates
    std::panic::set_hook(Box::new(|panic_info| {
        let msg = if let Some(s) = panic_info.payload().downcast_ref::<&str>() {
            s.to_string()
        } else if let Some(s) = panic_info.payload().downcast_ref::<String>() {
            s.clone()
        } else {
            "Unknown panic".to_string()
        };
        let location = if let Some(loc) = panic_info.location() {
            format!("{}:{}:{}", loc.file(), loc.line(), loc.column())
        } else {
            "unknown location".to_string()
        };
        let log_msg = format!("[PANIC] {} at {}", msg, location);
        // Try to write to log file directly
        if let Some(log_path) = dirs::data_local_dir() {
            let log_file = log_path.join("cozmio").join("cozmio.log");
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&log_file)
            {
                use std::io::Write;
                let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
                let _ = writeln!(file, "{} [PANIC] {} at {}", timestamp, msg, location);
            }
        }
        eprintln!("{}", log_msg);
    }));

    setup_file_logging(); // 初始化文件日志
    if std::env::args().any(|arg| arg == "cozmio-hook") {
        match claude_code_observer::read_and_ingest_hook_from_stdin() {
            Ok(status) => {
                let session_id = status
                    .last_event
                    .map(|event| event.session_id)
                    .unwrap_or_default();
                eprintln!("cozmio-hook ingested session_id={session_id}");
                std::process::exit(0);
            }
            Err(error) => {
                eprintln!("cozmio-hook failed: {error}");
                std::process::exit(1);
            }
        }
    }
    // CLI: `cozmio world current` — print the most recently materialized
    // current.md to stdout. Plan RP-3 §3b. Only this one subcommand is
    // wired in this plan; full surface (today / day <date> / glob /
    // grep) ships in a follow-up plan.
    {
        let args: Vec<String> = std::env::args().collect();
        if args.len() >= 3 && args[1] == "world" && args[2] == "current" {
            let data_dir = dirs::data_local_dir()
                .unwrap_or_else(std::env::temp_dir)
                .join("cozmio");
            let current_md = data_dir.join("world").join("current.md");
            if !current_md.exists() {
                eprintln!(
                    "file not yet created, projector starts ~30s after launch (expected at {})",
                    current_md.display()
                );
                std::process::exit(1);
            }
            match std::fs::read_to_string(&current_md) {
                Ok(content) => {
                    print!("{}", content);
                    std::process::exit(0);
                }
                Err(e) => {
                    eprintln!("failed to read {}: {}", current_md.display(), e);
                    std::process::exit(1);
                }
            }
        }
        if args.len() >= 2 && args[1] == "world" {
            // `world` without a recognized subcommand → help.
            eprintln!("usage: cozmio world current");
            std::process::exit(2);
        }
    }
    log::info!("[MAIN] File logging setup complete, starting cozmio::run()");
    cozmio::run()
}

/// Phase 1 diagnostic: log screen_memory db size, WAL size, and key
/// table row counts at startup. Called from the screen_memory init
/// thread after `ensure_schema` + `run_migrations` so any first-time
/// schema work is already applied. Read-only open; never panics —
/// any failure logs a warn and returns.
///
/// Plan: docs/superpowers/plans/2026-05-28-phase1-bugs-and-diagnostics-plan.md RP-3
fn log_screen_memory_startup_stats(db_path: &std::path::Path) {
    use std::fs;

    let db_size = fs::metadata(db_path).map(|m| m.len() as i64).unwrap_or(-1);
    let wal_path = db_path.with_extension("db-wal");
    let wal_size = fs::metadata(&wal_path)
        .map(|m| m.len() as i64)
        .unwrap_or(-1);

    let conn = match rusqlite::Connection::open_with_flags(
        db_path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    ) {
        Ok(c) => c,
        Err(e) => {
            log::warn!(
                "[Startup] db_size={} wal_size={} (read-only open failed: {})",
                db_size,
                wal_size,
                e
            );
            return;
        }
    };

    let frames_n: i64 = conn
        .query_row("SELECT COUNT(*) FROM frames", [], |r| r.get(0))
        .unwrap_or(-1);
    let ocr_text_n: i64 = conn
        .query_row("SELECT COUNT(*) FROM ocr_text", [], |r| r.get(0))
        .unwrap_or(-1);
    let ocr_done_n: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM frames WHERE ocr_status='done'",
            [],
            |r| r.get(0),
        )
        .unwrap_or(-1);

    log::info!(
        "[Startup] db_size={} wal_size={} frames={} ocr_text={} ocr_done={}",
        db_size,
        wal_size,
        frames_n,
        ocr_text_n,
        ocr_done_n
    );
}

use crate::config::Config;
use crate::logging::ActionLogger;
use crate::tray::TrayManager;

mod cozmio {
    use super::*;
    use built_in_source_adapter::{
        import_agent_transcript_file_to_memory, import_app_log_to_memory,
        import_file_path_to_memory, record_command_output_to_memory, record_link_to_memory,
    };
    use commands::{
        cancel_pending_task, cancel_pending_task_by_token, check_for_updates, clear_history,
        confirm_pending_task, confirm_pending_task_by_token, dismiss_pending_task,
        dismiss_update_reminder, get_app_version, get_claude_code_observer_status, get_config,
        get_execution_sessions, get_history, get_running_state, get_runtime_state,
        get_session_progress, get_tray_state, get_ui_state, get_update_state, health_check_chat,
        hide_main_window, ingest_claude_code_hook_event, install_claude_code_local_hooks,
        interrupt_current_task, list_models, list_trace_events, mini_action,
        preview_claude_code_local_hooks, record_session_feedback, remove_claude_code_local_hooks,
        restart_application, run_relay_demo, save_config, set_tray_state, show_main_window,
        start_running, stop_running,
    };
    #[cfg(feature = "legacy_popup_loop")]
    use commands::{
        create_self_iteration_session, dispatch_self_iteration_session, get_executor_session_detail,
        list_executor_adapters, list_executor_events, list_executor_sessions,
    };
    use eval_commands::{
        create_eval_case, delete_eval_case, evaluate_sample, get_eval_case,
        get_evaluation_feedback, get_evaluation_results, get_evaluation_samples,
        import_eval_case_fixtures, list_eval_cases, mark_evaluation_feedback_reviewed,
        save_evaluation_sample, score_eval_case_run,
    };
    use memory_commands::{
        add_decision, archive_memory, build_activity_context, check_screenpipe_health,
        embed_pending_agent_memories, embed_pending_memory_events, get_decision_memory,
        get_memory_stats, get_skill_memory, get_task_threads, import_existing_logs,
        import_screenpipe_search_to_memory, reject_memory, run_suggestion_replay, search_memory,
        update_task_thread,
    };
    #[cfg(feature = "legacy_popup_loop")]
    use crate::archive::legacy_decision_layer::shadow_mode::{
        accept_shadow_proposal_command, convert_shadow_proposal_to_session,
        create_eval_case_from_shadow_rejection, get_shadow_mode_state, get_shadow_proposal_command,
        list_decision_items, list_shadow_proposals, reject_shadow_proposal_command,
        resolve_decision_item, run_shadow_behavior_evals,
    };
    #[cfg(feature = "legacy_popup_loop")]
    use crate::archive::legacy_decision_layer::task_proposal_commands::{
        accept_task_proposal, create_task_proposal, defer_task_proposal, edit_accept_task_proposal,
        list_task_proposals, reject_task_proposal,
    };
    #[cfg(feature = "legacy_popup_loop")]
    use crate::archive::legacy_memory_v1::daily_dream::generate_daily_dream;
    use tauri::Manager;
    use tauri_plugin_deep_link::DeepLinkExt;

    pub fn run() {
        log::info!("[RUN] Starting tauri builder");
        let builder = tauri::Builder::default()
            .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
                // Focus existing window when another instance launches
                if let Some(url) = args.iter().find(|arg| arg.starts_with("cozmio://")) {
                    log::info!(
                        "Single-instance deep-link activation received without forcing main window: {}",
                        url
                    );
                    if let Some(action) =
                        crate::protocol_handler::PendingProtocolAction::from_url(url)
                    {
                        process_protocol_action(app.clone(), action);
                    } else {
                        log::warn!("Failed to parse single-instance deep link URL: {}", url);
                    }
                    return;
                }
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }))
            .plugin(tauri_plugin_shell::init())
            .plugin(tauri_plugin_dialog::init())
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_deep_link::init())
            .manage(AppState::new());

        // AutonomyState is part of the legacy popup decision layer and is
        // only consulted by the gated main_loop. Default builds skip it.
        #[cfg(feature = "legacy_popup_loop")]
        let builder = builder.manage(crate::archive::legacy_decision_layer::autonomy::AutonomyState::new());

        builder
            .invoke_handler(tauri::generate_handler![
                get_config,
                save_config,
                get_history,
                clear_history,
                get_tray_state,
                set_tray_state,
                start_running,
                stop_running,
                get_running_state,
                show_main_window,
                hide_main_window,
                get_runtime_state,
                get_ui_state,
                health_check_chat,
                list_models,
                run_relay_demo,
                confirm_pending_task,
                cancel_pending_task,
                dismiss_pending_task,
                interrupt_current_task,
                get_execution_sessions,
                get_session_progress,
                #[cfg(feature = "legacy_popup_loop")]
                list_executor_adapters,
                #[cfg(feature = "legacy_popup_loop")]
                list_executor_sessions,
                #[cfg(feature = "legacy_popup_loop")]
                list_executor_events,
                #[cfg(feature = "legacy_popup_loop")]
                get_executor_session_detail,
                record_session_feedback,
                list_trace_events,
                ingest_claude_code_hook_event,
                get_claude_code_observer_status,
                preview_claude_code_local_hooks,
                install_claude_code_local_hooks,
                remove_claude_code_local_hooks,
                #[cfg(feature = "legacy_popup_loop")]
                create_self_iteration_session,
                #[cfg(feature = "legacy_popup_loop")]
                dispatch_self_iteration_session,
                confirm_pending_task_by_token,
                cancel_pending_task_by_token,
                get_memory_stats,
                embed_pending_agent_memories,
                embed_pending_memory_events,
                import_existing_logs,
                import_app_log_to_memory,
                import_file_path_to_memory,
                import_agent_transcript_file_to_memory,
                record_link_to_memory,
                record_command_output_to_memory,
                import_screenpipe_search_to_memory,
                check_screenpipe_health,
                memory_commands::screenpipe_adapter::get_screenpipe_integration_status,
                search_memory,
                build_activity_context,
                run_suggestion_replay,
                get_task_threads,
                update_task_thread,
                get_decision_memory,
                add_decision,
                get_skill_memory,
                reject_memory,
                archive_memory,
                mini_action,
                get_update_state,
                get_app_version,
                check_for_updates,
                restart_application,
                dismiss_update_reminder,
                create_eval_case,
                list_eval_cases,
                get_eval_case,
                delete_eval_case,
                save_evaluation_sample,
                evaluate_sample,
                get_evaluation_samples,
                get_evaluation_results,
                get_evaluation_feedback,
                mark_evaluation_feedback_reviewed,
                import_eval_case_fixtures,
                score_eval_case_run,
                #[cfg(feature = "legacy_popup_loop")]
                get_shadow_mode_state,
                #[cfg(feature = "legacy_popup_loop")]
                list_shadow_proposals,
                #[cfg(feature = "legacy_popup_loop")]
                get_shadow_proposal_command,
                #[cfg(feature = "legacy_popup_loop")]
                accept_shadow_proposal_command,
                #[cfg(feature = "legacy_popup_loop")]
                reject_shadow_proposal_command,
                #[cfg(feature = "legacy_popup_loop")]
                convert_shadow_proposal_to_session,
                #[cfg(feature = "legacy_popup_loop")]
                create_eval_case_from_shadow_rejection,
                #[cfg(feature = "legacy_popup_loop")]
                list_decision_items,
                #[cfg(feature = "legacy_popup_loop")]
                resolve_decision_item,
                #[cfg(feature = "legacy_popup_loop")]
                run_shadow_behavior_evals,
                #[cfg(feature = "legacy_popup_loop")]
                create_task_proposal,
                #[cfg(feature = "legacy_popup_loop")]
                list_task_proposals,
                #[cfg(feature = "legacy_popup_loop")]
                accept_task_proposal,
                #[cfg(feature = "legacy_popup_loop")]
                edit_accept_task_proposal,
                #[cfg(feature = "legacy_popup_loop")]
                reject_task_proposal,
                #[cfg(feature = "legacy_popup_loop")]
                defer_task_proposal,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::autonomy::get_autonomy_config,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::autonomy::set_autonomy_mode,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::autonomy::update_autonomy_budget,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::autonomy::reset_autonomy_usage,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::decision_queue::list_decisions,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::decision_queue::resolve_decision,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::decision_queue::dismiss_decision,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::recovery::analyze_session_failure,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::recovery::list_recovery_records,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::recovery::update_recovery_status,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_decision_layer::recovery::record_recovery_outcome_command,
                #[cfg(feature = "legacy_popup_loop")]
                generate_daily_dream,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_executor_layer::executor_suggestion_commands::list_executor_memory_suggestions,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_executor_layer::executor_suggestion_commands::accept_executor_memory_suggestion,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_executor_layer::executor_suggestion_commands::ignore_executor_memory_suggestion,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_memory_v1::daily_dream_commands::list_daily_dream_artifacts,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_memory_v1::daily_dream_commands::accept_daily_dream_proposal,
                #[cfg(feature = "legacy_popup_loop")]
                crate::archive::legacy_memory_v1::daily_dream_commands::reject_daily_dream_proposal,
                run_guide::get_run_guide,
                run_guide::set_run_guide_goal,
                run_guide::clear_run_guide_goal,
                run_guide::set_interruption_preference,
                run_guide::clear_interruption_preference,
                chat_commands::chat_with_memory,
                crate::recall_agent::commands::recall_start_session,
                crate::recall_agent::commands::recall_send_message,
                crate::recall_agent::commands::recall_stop_generation,
                crate::recall_agent::commands::recall_close_session,
                crate::skill_profile_store::save_skill,
                crate::skill_profile_store::list_skills,
                crate::skill_profile_store::delete_skill,
                crate::skill_profile_store::get_profile,
                crate::skill_profile_store::read_profile,
                crate::skill_profile_store::update_profile,
                crate::skill_profile_store::delete_profile,
                crate::hardware_pebble::commands::sync_pebble_session_from_file,
                crate::hardware_pebble::commands::list_pebble_sessions,
                crate::hardware_pebble::commands::read_pebble_timeline,
            ])
            .setup(|app| {
                log::info!("[SETUP] Starting setup block");
                APP_HANDLE.set(app.handle().clone()).ok();
                log::info!("[SETUP] App handle set");
                log::info!("Cozmio starting...");

                match app.path().resource_dir() {
                    Ok(resource_dir) => {
                        let ocr_runtime_dir = resource_dir.join("ocr-runtime");
                        if ocr_runtime_dir.exists() {
                            std::env::set_var("COZMIO_BUNDLED_OCR_RUNTIME_DIR", &ocr_runtime_dir);
                            log::info!(
                                "[SETUP] Bundled OCR runtime detected at {}",
                                ocr_runtime_dir.display()
                            );
                        } else {
                            log::info!(
                                "[SETUP] No bundled OCR runtime at {}; OCR will use app-data/dev fallbacks",
                                ocr_runtime_dir.display()
                            );
                        }
                    }
                    Err(e) => {
                        log::warn!("[SETUP] Could not resolve Tauri resource dir for OCR: {}", e);
                    }
                }

                // Initialize runtime state file
                crate::runtime_state::write_state(&crate::runtime_state::RuntimeState::default());
                // Setup system tray - store the tray handle for dynamic icon updates
                match TrayManager::setup_tray(app.handle()) {
                    Ok(tray_icon) => {
                        log::info!("[SETUP] Tray icon created with handle");
                        // Store the tray handle in AppState for dynamic icon updates
                        let state = app.state::<crate::commands::AppState>();
                        state.tray_handle.write().unwrap().replace(tray_icon);
                    }
                    Err(e) => {
                        log::error!("Failed to setup tray: {}", e);
                    }
                }

                if let Err(e) = mini_window::create_mini_window(app.handle()) {
                    log::error!("Failed to create mini window: {}", e);
                } else {
                    log::info!("[SETUP] Mini window created");
                }

                // Register protocol handler for cozmio:// URLs
                #[cfg(desktop)]
                {
                    log::info!("[SETUP] Desktop block entered");
                    let handle = app.handle().clone();
                    log::info!("[SETUP] Handle cloned");

                    if let Err(e) = handle.deep_link().register("cozmio") {
                        log::warn!("Failed to register cozmio:// protocol: {}", e);
                    } else {
                        log::info!("Registered cozmio:// protocol handler");
                    }

                    // Listen for deep link events (protocol activation)
                    let event_handle = handle.clone();
                    handle.clone().deep_link().on_open_url(move |event| {
                        let urls = event.urls();
                        log::info!("Deep link event received: {:?}", urls);
                        for url in urls {
                            let url_str: String = url.to_string();
                            log::info!("Processing deep link URL: {}", url_str);

                            // Parse the protocol URL
                            if let Some(action) = crate::protocol_handler::PendingProtocolAction::from_url(&url_str) {
                                log::info!("Parsed action={} trace_id={} token_present={}",
                                    action.action,
                                    action.trace_id,
                                    action.token.is_some()
                                );
                                process_protocol_action(event_handle.clone(), action);
                            } else {
                                log::warn!("Failed to parse deep link URL: {}", url_str);
                            }
                        }
                    });

                    // Check if app was launched with a deep link URL (cold start case)
                    if let Ok(Some(urls)) = handle.deep_link().get_current() {
                        log::info!("App launched with deep link URLs: {:?}", urls);
                        for url in urls {
                            let url_str: String = url.to_string();
                            if let Some(action) = crate::protocol_handler::PendingProtocolAction::from_url(&url_str) {
                                log::info!(
                                    "Cold start protocol action {} for trace_id={} token_present={}",
                                    action.action,
                                    action.trace_id,
                                    action.token.is_some()
                                );
                                process_protocol_action(handle.clone(), action);
                            }
                        }
                    }
                }

                let data_dir = dirs::data_local_dir()
                    .unwrap_or_else(std::env::temp_dir)
                    .join("cozmio");
                let api_data_dir = data_dir.clone();
                tauri::async_runtime::spawn(async move {
                    let storage = crate::fact_stream::storage::FactStreamStorage::new(&api_data_dir);
                    let reader = crate::fact_stream::reader::FactStreamReader::new(storage);
                    let server = crate::agent_query_api::server::QueryApiServer::new(
                        reader,
                        api_data_dir.clone(),
                    );
                    if let Err(error) = server.serve().await {
                        log::error!("Fact stream query API stopped: {}", error);
                    }
                });

                // Initialize screen memory capture
                let sm_data_dir = data_dir.clone();
                std::thread::spawn(move || {
                    let sm_paths = crate::screen_memory::paths::ScreenMemoryPaths::from_data_dir(&sm_data_dir);
                    if let Err(e) = sm_paths.ensure_dirs() {
                        log::error!("Failed to create screen_memory directories: {}", e);
                        return;
                    }
                    // Ensure schema (may already exist from server startup, but idempotent)
                    if let Err(e) = crate::screen_memory::storage::schema::ensure_schema(&sm_paths.db_path) {
                        log::error!("Failed to ensure screen_memory schema: {}", e);
                        return;
                    }
                    // WIRE-05: backfill historical frames.window_event_id rows
                    // (~33 k NULL on production audit, 5/26). The migration
                    // is idempotent (tag in import_state) so subsequent
                    // startups are no-ops. Run before the writer + supervisor
                    // come up so write-time `lookup_window_event_id_at` can
                    // assume the schema invariant is consistent.
                    crate::screen_memory::storage::migrations::run_migrations(&sm_paths.db_path);

                    // Phase 1 diagnostic: surface db / WAL size + key table
                    // row counts at startup so the user's reboot-and-test
                    // cycle produces a baseline for Phase 2 root-cause
                    // analysis on §2 (99.66% Frame segments lacking OCR).
                    log_screen_memory_startup_stats(&sm_paths.db_path);

                    let (tx, rx) = crate::screen_memory::storage::writer::create_writer_channel();

                    // Spawn writer flush loop in a dedicated thread
                    let writer_db = sm_paths.db_path.clone();
                    std::thread::spawn(move || {
                        match crate::screen_memory::storage::writer::ScreenMemoryWriter::new(&writer_db, rx) {
                            Ok(mut writer) => {
                                loop {
                                    if let Err(e) = writer.flush_pending() {
                                        log::warn!("ScreenMemoryWriter flush error: {}", e);
                                    }
                                    std::thread::sleep(std::time::Duration::from_secs(1));
                                }
                            }
                            Err(e) => log::error!("ScreenMemoryWriter init failed: {}", e),
                        }
                    });

                    // Start capture supervisor.
                    // The supervisor wires together VideoRecorder + SegmentBuilder
                    // + OcrRunner + WindowMetaLinker. It builds its own
                    // FactStreamReader internally from `sm_data_dir`, the same
                    // path passed to the agent_query_api server above (line ~474).
                    let mut supervisor = crate::screen_memory::capture::supervisor::CaptureSupervisor::new(
                        sm_paths.videos_dir.clone(),
                        tx,
                        sm_data_dir.clone(),
                        sm_paths.db_path.clone(),
                    );
                    supervisor.start();
                    let health = supervisor.health();
                    log::info!(
                        "Screen memory capture started (mode={} ocr_runner={})",
                        health.capture_mode,
                        health.ocr_runner_status
                    );
                    loop {
                        supervisor.tick();
                        std::thread::sleep(std::time::Duration::from_secs(1));
                    }
                });

                // Bootstrap and start memory runtime independently of the
                // curator daemon. World digestion is a default runtime layer,
                // so it must not depend on curator route validation.
                let memory_runtime_data_dir = data_dir.clone();
                if let Err(e) = crate::memory_runtime::bootstrap(&memory_runtime_data_dir) {
                    log::warn!("[memory_runtime] bootstrap failed: {}", e);
                }
                crate::memory_runtime::scheduler::start_world_digestion_runtime(
                    app.handle().clone(),
                    memory_runtime_data_dir,
                );
                log::info!("[memory_runtime] world digestion runtime started");

                // Spawn memory_curator trigger loop (Layer C).
                // Wakes every 60s, fires reactor when any of:
                //   - pending trace tokens > 5000
                //   - unprocessed user thumbs_down / follow_up
                //   - any md file > 8000 tokens
                // Failures are logged only; Curator is a background daemon
                // and never blocks the main app.
                let curator_data_dir = data_dir.clone();
                tauri::async_runtime::spawn(async move {
                    use std::sync::Arc;
                    use tokio::sync::RwLock;

                    let cfg = crate::config::Config::load().unwrap_or_default();
                    let curator_paths = crate::memory_curator::paths::CuratorPaths::from_data_dir(&curator_data_dir);
                    if let Err(e) = curator_paths.ensure_dirs() {
                        log::error!("[memory_curator] ensure_dirs failed: {}", e);
                        return;
                    }
                    let recall_paths = crate::recall_agent::paths::RecallAgentPaths::from_data_dir(&curator_data_dir);
                    if let Err(e) = recall_paths.ensure_dirs() {
                        log::warn!("[memory_curator] recall ensure_dirs failed: {}", e);
                        // Continue — recall may not have written any trace yet.
                    }

                    let effective_model = cfg.curator_model_name.clone().unwrap_or_else(|| cfg.model_name.clone());
                    // Build the router from config.  If explicit routing config
                    // has validation errors, log and skip — never silently fall
                    // back (mainline-wiring-fixes-design §4.2).
                    let router = match crate::agent_model_router::AgentModelRouter::new(&cfg) {
                        Ok(r) => r,
                        Err(e) => {
                            log::error!(
                                "[memory_curator] model route validation failed: {} — \
                                 curator will not start",
                                e
                            );
                            return;
                        }
                    };
                    let snapshot = match router.resolve("memory_curator") {
                        Some(s) => s.clone(),
                        None => {
                            log::error!(
                                "[memory_curator] no route found — curator will not start"
                            );
                            return;
                        }
                    };
                    router.log_route("memory_curator");

                    let provider: Arc<dyn crate::recall_agent::provider::ChatProvider> =
                        match crate::recall_agent::provider::create_provider_from_snapshot(
                            &snapshot,
                            "memory_curator",
                        ) {
                            Ok(p) => Arc::from(p),
                            Err(e) => {
                                log::error!(
                                    "[memory_curator] create_provider_from_snapshot failed: {} — \
                                     curator will not start",
                                    e
                                );
                                return;
                            }
                        };
                    let effective_model_arc = Arc::new(RwLock::new(snapshot.model.clone()));
                    let cozmio_version = env!("CARGO_PKG_VERSION").to_string();

                    log::info!(
                        "[memory_curator] starting trigger loop (model={}, route={}, source={:?})",
                        snapshot.model, snapshot.route_name, snapshot.source
                    );
                    let handle = crate::memory_curator::trigger_monitor::spawn_trigger_loop(
                        curator_paths,
                        recall_paths,
                        provider,
                        effective_model_arc,
                        cozmio_version,
                    );
                    // We never await this JoinHandle — it's a daemon. Detach.
                    std::mem::forget(handle);
                });

                // Warmup ollama: fire-and-forget chat request to pre-load the model +
                // KV cache onto the GPU so the user's first real chat doesn't pay the
                // first-reload cost. RP-X (2026-05-25 plan): real-runtime test system.
                {
                    let cfg = Config::load().unwrap_or_default();
                    tauri::async_runtime::spawn(async move {
                        crate::recall_agent::session::warmup_ollama(cfg).await;
                    });
                    log::info!("[MAIN] Recall agent ollama warmup spawned");

                    // Single-GPU resource arbitration: log a one-shot GPU
                    // snapshot now (before warmup completes) so cozmio.log
                    // shows who held VRAM at startup. The post-warmup
                    // counterpart is logged inside `warmup_ollama` itself.
                    crate::resource_probe::log_gpu_snapshot("startup");
                }

                // Spawn fact_stream standalone runner (Layer A — information
                // acquisition). WIRE-01 + WIRE-10 (mainline-wiring-anchor §3.1 / §3.4):
                // before this commit, fact_stream's Sampler was pinned inside
                // `main_loop::start_main_loop` which only runs under the
                // `legacy_popup_loop` feature (default OFF) — so default
                // builds wrote zero rows for ~35 h at a time. The runner
                // here decouples the sampler from the popup loop and runs
                // it under all build configurations.
                let fact_stream_data_dir = data_dir.clone();
                let _fact_stream_handle =
                    crate::fact_stream::runner::spawn_sampler_loop(&fact_stream_data_dir);
                log::info!("[MAIN] fact_stream standalone runner spawned");

                // Spawn world_projector standalone loop (Materialized Views layer).
                // Reads fact_stream + screen_memory and projects 1 Hz:
                //   <data_dir>/world/current.md (sliding 30-min window)
                //   <data_dir>/world/days/<YYYY-MM-DD>.md (natural day bucket)
                // Runs unconditionally (no feature flag) per
                // mainline-wiring-anchor §3 M2 + spec
                // 2026-05-27-event-projection-and-curated-notes-spec.md §6.
                //
                // Anchors:
                // - 2026-05-27-event-projection-and-curated-notes-spec.md
                // - 2026-05-26-mainline-wiring-anchor.md §3 (M1/M2/M3)
                // - 2026-05-25-bronze-silver-gold-anchor.md (Silver layer)
                let projector_data_dir = data_dir.clone();
                let _world_projector_handle =
                    crate::world_projector::spawn_world_projector_loop(&projector_data_dir);
                log::info!("[MAIN] world_projector standalone runner spawned");

                // Load config and start main loop.
                //
                // Gated behind `legacy_popup_loop` feature: the v0 main_loop runs the
                // "1Hz screenshot -> model_client /api/generate -> popup dispatch"
                // flow which competes with recall_agent /api/chat for the single
                // local ollama instance and causes GGML_ASSERT OOM on a single
                // 6GB GPU. fact_stream + screen_memory + window_monitor (the
                // pure information-acquisition layer) keep running independently
                // because they are spawned elsewhere.
                #[cfg(feature = "legacy_popup_loop")]
                {
                    let config = Config::load().unwrap_or_default();
                    let logger = ActionLogger::new();

                    log::info!(
                        "Main loop starting with poll_interval={}s, model={}",
                        config.poll_interval_secs,
                        config.model_name
                    );

                    // Spawn main loop in background thread
                    let app_handle = app.handle().clone();
                    let _loop_handle = std::thread::spawn(move || {
                        main_loop::start_main_loop(app_handle, config, logger);
                    });
                    // Thread handle is dropped immediately - we don't join
                    // Panic catching is done INSIDE start_main_loop via catch_unwind
                    log::info!("[MAIN] Main loop thread spawned (legacy_popup_loop)");
                }
                #[cfg(not(feature = "legacy_popup_loop"))]
                {
                    log::info!(
                        "[MAIN] Legacy popup main_loop disabled (feature off). \
                         fact_stream + screen_memory + recall_agent each spawned independently above."
                    );
                }

                Ok(())
            })
            .on_window_event(|window, event| {
                if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                    // Hide window instead of closing (close button -> hide to tray)
                    let _ = window.hide();
                    api.prevent_close();
                }
            })
            .run(tauri::generate_context!())
            .expect("error while running tauri application");
    }

    fn process_protocol_action(
        app_handle: tauri::AppHandle,
        action: crate::protocol_handler::PendingProtocolAction,
    ) {
        match action.action.as_str() {
            "confirm" => {
                let Some(token) = action.token.clone() else {
                    log::warn!(
                        "PROTOCOL: Confirm action missing token trace_id={}",
                        action.trace_id
                    );
                    return;
                };
                let trace_id = action.trace_id.clone();
                tauri::async_runtime::spawn(async move {
                    match crate::commands::confirm_pending_task_by_token(
                        app_handle,
                        trace_id.clone(),
                        token,
                    ) {
                        Ok(session_id) => log::info!(
                            "PROTOCOL: Confirm processed trace_id={} session_id={}",
                            trace_id,
                            session_id
                        ),
                        Err(error) => log::warn!(
                            "PROTOCOL: Confirm rejected trace_id={} error={}",
                            trace_id,
                            error
                        ),
                    }
                });
            }
            "cancel" => {
                let Some(token) = action.token.clone() else {
                    log::warn!(
                        "PROTOCOL: Cancel action missing token trace_id={}",
                        action.trace_id
                    );
                    return;
                };
                let trace_id = action.trace_id.clone();
                tauri::async_runtime::spawn(async move {
                    match crate::commands::cancel_pending_task_by_token(
                        app_handle,
                        trace_id.clone(),
                        token,
                    ) {
                        Ok(()) => log::info!("PROTOCOL: Cancel processed trace_id={}", trace_id),
                        Err(error) => log::warn!(
                            "PROTOCOL: Cancel rejected trace_id={} error={}",
                            trace_id,
                            error
                        ),
                    }
                });
            }
            "action" => {
                log::info!(
                    "PROTOCOL: Toast body clicked trace_id={} token_present={}",
                    action.trace_id,
                    action.token.is_some()
                );
            }
            other => {
                log::warn!("PROTOCOL: Unknown action {}", other);
            }
        }
    }
}
