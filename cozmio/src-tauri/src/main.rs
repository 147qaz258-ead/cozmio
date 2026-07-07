#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod agent_contract;
mod commands;
mod config;
mod hardware_pebble;
mod injective;
mod injective_adapter;
mod integration_commands;
mod integration_registry;
mod integration_types;
mod maintenance;
mod projects;
mod relay;
mod runtime;
mod utils;

use cozmio_consolidation as consolidation;
use cozmio_context as context;
use cozmio_coordinator as coordinator;
use cozmio_core::errors;
use cozmio_core::logging;
use cozmio_core::traces;
use cozmio_curator as curator;
use cozmio_eval as evaluation;
use cozmio_executors as executors;
use cozmio_fact_stream as fact_stream;
use cozmio_hooks as hooks;
use cozmio_mcp as mcp;
use cozmio_memory as memory;
use cozmio_observer as observer;
use cozmio_perception as perception;
use cozmio_query as query;
use cozmio_recall as recall;
use cozmio_skills as skills;
use cozmio_sources as sources;
use cozmio_subagent as subagent;
use cozmio_tools as tools;
use cozmio_world as world;

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

static APP_HANDLE: OnceLock<tauri::AppHandle> = OnceLock::new();

pub fn get_app_handle() -> Option<&'static tauri::AppHandle> {
    APP_HANDLE.get()
}

fn get_log_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("cozmio.log")
}

fn get_jsonl_log_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("output")
        .join("logs")
        .join("cozmio.jsonl")
}

fn setup_file_logging() {
    // 创建日志目录
    if let Some(log_dir) = get_log_path().parent() {
        let _ = std::fs::create_dir_all(log_dir);
    }
    // 创建 JSONL 日志目录
    if let Some(jsonl_dir) = get_jsonl_log_path().parent() {
        let _ = std::fs::create_dir_all(jsonl_dir);
    }

    // 使用 Mutex 包装文件句柄，确保线程安全
    static LOG_FILE: OnceLock<Mutex<File>> = OnceLock::new();
    // JSONL 日志文件句柄
    static JSONL_FILE: OnceLock<Mutex<File>> = OnceLock::new();

    // 打开文件用于写入（截断模式，每次启动清空）
    if let Ok(file) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&get_log_path())
    {
        LOG_FILE.set(Mutex::new(file)).ok();
    }

    // 打开 JSONL 日志文件（追加模式，保留历史）
    if let Ok(file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&get_jsonl_log_path())
    {
        JSONL_FILE.set(Mutex::new(file)).ok();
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

            // 同时写入 JSONL 文件（如果文件可用）
            if let Some(jsonl_file) = JSONL_FILE.get() {
                if let Ok(mut f) = jsonl_file.lock() {
                    crate::errors::jsonl::write_record_as_jsonl_with_file(&mut f, record);
                    let _ = f.flush();
                }
            }

            // 同时输出到 stderr（开发时可见）
            writeln!(buf, "{}", msg.trim())
        })
        .init();

    log::info!("File logging initialized at {:?}", get_log_path());
    log::info!("JSONL logging initialized at {:?}", get_jsonl_log_path());
}

use commands::AppState;

fn get_panic_log_path() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
        .join("panic.log")
}

fn main() {
    // Set up panic hook to log panics to a SEPARATE append-only file
    // (cozmio.log is truncated on each startup, so panic info would be lost)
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
        eprintln!("{}", log_msg);
        // Write to panic.log (append-only, survives restarts)
        if let Some(log_path) = dirs::data_local_dir() {
            let _ = std::fs::create_dir_all(log_path.join("cozmio"));
            let panic_file = log_path.join("cozmio").join("panic.log");
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&panic_file)
            {
                use std::io::Write;
                let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S%.3f");
                let _ = writeln!(
                    file,
                    "{} {} (pid={})",
                    timestamp,
                    log_msg,
                    std::process::id()
                );
                // Also write thread name if available
                if let Some(thread) = std::thread::current().name() {
                    let _ = writeln!(file, "{}   thread: {}", timestamp, thread);
                }
                // Write backtrace using stable Display trait
                let bt = std::backtrace::Backtrace::capture();
                let _ = writeln!(file, "{}   backtrace:\n{}", timestamp, bt);
            }
            // ALSO write to cozmio.log (best-effort, may be truncated on next start)
            let cozmio_log = log_path.join("cozmio").join("cozmio.log");
            if let Ok(mut file) = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&cozmio_log)
            {
                use std::io::Write;
                let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S");
                let _ = writeln!(file, "{} [PANIC] {} at {}", timestamp, msg, location);
            }
        }
    }));

    setup_file_logging(); // 初始化文件日志
    if std::env::args().any(|arg| arg == "cozmio-hook") {
        match crate::observer::read_and_ingest_hook_from_stdin() {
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
            let current_md = crate::utils::paths::AppPaths::new(&data_dir)
                .state
                .current_md_path();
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

use crate::runtime::tray::TrayManager;

mod cozmio {
    use super::*;
    use commands::{
        cancel_pending_task, cancel_pending_task_by_token, check_for_updates, clear_history,
        confirm_pending_task, confirm_pending_task_by_token, desktop_pet_get_state,
        desktop_pet_hide, desktop_pet_persist_position, desktop_pet_reset_position,
        desktop_pet_show, desktop_pet_snap_position, desktop_pet_sync_from_config,
        dismiss_pending_task, dismiss_update_reminder, get_app_version, get_config, get_history,
        get_running_state, get_runtime_config, get_runtime_config_path, get_runtime_state,
        get_tray_state, get_ui_state, get_update_state, health_check_chat, hide_main_window,
        mini_action, restart_application, run_relay_demo, runtime_get_manifest,
        runtime_get_session, runtime_invoke_action, runtime_list_artifacts, runtime_list_events,
        runtime_list_sessions, runtime_read_artifact, save_config, save_runtime_config,
        set_tray_state, show_main_window, start_running, stop_running, wake_monitor_detail,
        wake_monitor_metrics, wake_monitor_recent,
    };
    use tauri::Manager;
    use tauri_plugin_deep_link::DeepLinkExt;

    pub fn run() {
        log::info!("[RUN] Starting tauri builder");
        let builder = tauri::Builder::default()
            .plugin(tauri_plugin_single_instance::init(
                |app: &tauri::AppHandle, args: Vec<String>, _cwd: String| {
                // Focus existing window when another instance launches
                if let Some(url) = args.iter().find(|arg| arg.starts_with("cozmio://")) {
                    log::info!(
                        "Single-instance deep-link activation received without forcing main window: {}",
                        url
                    );
                    if let Some(action) =
        crate::runtime::protocol_handler::PendingProtocolAction::from_url(url)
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
                },
            ))
            .plugin(tauri_plugin_shell::init())
            .plugin(tauri_plugin_dialog::init())
            .plugin(tauri_plugin_notification::init())
            .plugin(tauri_plugin_deep_link::init())
            .manage(AppState::new());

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
                runtime_get_manifest,
                crate::runtime::startup_report::runtime_get_startup_report,
                runtime_list_sessions,
                runtime_get_session,
                runtime_list_artifacts,
                runtime_read_artifact,
                runtime_list_events,
                wake_monitor_recent,
                wake_monitor_detail,
                wake_monitor_metrics,
                runtime_invoke_action,
                health_check_chat,
                crate::context::commands::list_models,
                crate::context::commands::list_cloud_models,
                crate::relay::commands::commands_demo::run_relay_demo,
                crate::relay::commands::commands_confirm::confirm_pending_task,
                crate::relay::commands::commands_decision::cancel_pending_task,
                crate::relay::commands::commands_decision::dismiss_pending_task,
                crate::relay::commands::commands_demo::interrupt_current_task,
                crate::executors::commands::control_executor_adapter,
                crate::executors::commands::summon_executor_adapter,
                crate::executors::commands::install_executor_adapter,
                crate::executors::commands::read_executor_install_job,
                crate::executors::commands::confirm_executor_install_job,
                crate::executors::commands::cancel_executor_install_job,
                crate::executors::commands::read_executor_events,
                crate::executors::commands::capture_uia_snapshot,
                crate::executors::commands::read_uia_snapshot,
                crate::executors::commands::get_execution_sessions,
                crate::executors::commands::get_session_progress,
                crate::executors::commands::list_executor_adapters,
                crate::executors::commands::refresh_executor_adapters,
                crate::executors::commands::record_session_feedback,
                cozmio_core::commands::list_trace_events,
                crate::observer::commands::ingest_claude_code_hook_event,
                crate::observer::commands::get_claude_code_observer_status,
                crate::observer::commands::preview_claude_code_local_hooks,
                crate::observer::commands::install_claude_code_local_hooks,
                crate::observer::commands::remove_claude_code_local_hooks,
                crate::relay::commands::commands_token::confirm_pending_task_by_token,
                crate::relay::commands::commands_token::cancel_pending_task_by_token,
                crate::memory::commands::commands_context::get_memory_stats,
                crate::memory::commands::commands_backfill::embed_pending_agent_memories,
                crate::memory::commands::commands_backfill::embed_pending_memory_events,
                crate::memory::commands::commands_context::import_existing_logs,
                crate::sources::built_in_adapter::import_app_log_to_memory,
                crate::sources::built_in_adapter::import_file_path_to_memory,
                crate::sources::built_in_adapter::import_agent_transcript_file_to_memory,
                crate::sources::built_in_adapter::record_link_to_memory,
                crate::sources::built_in_adapter::record_command_output_to_memory,
                crate::memory::commands::commands_context::search_memory,
                crate::memory::commands::commands_context::build_activity_context,
                crate::memory::commands::commands_records::run_suggestion_replay,
                crate::memory::commands::commands_records::get_task_threads,
                crate::memory::commands::commands_records::update_task_thread,
                crate::memory::commands::commands_records::get_decision_memory,
                crate::memory::commands::commands_records::add_decision,
                crate::memory::commands::commands_records::get_skill_memory,
                crate::memory::commands::commands_records::reject_memory,
                crate::memory::commands::commands_records::archive_memory,
                mini_action,
                get_update_state,
                get_app_version,
                check_for_updates,
                restart_application,
                dismiss_update_reminder,
                crate::evaluation::commands::commands_cases::create_eval_case,
                crate::evaluation::commands::commands_cases::list_eval_cases,
                crate::evaluation::commands::commands_cases::get_eval_case,
                crate::evaluation::commands::commands_cases::delete_eval_case,
                crate::evaluation::commands::save_evaluation_sample,
                crate::evaluation::commands::evaluate_sample,
                crate::evaluation::commands::get_evaluation_samples,
                crate::evaluation::commands::get_evaluation_results,
                crate::evaluation::commands::get_evaluation_feedback,
                crate::evaluation::commands::mark_evaluation_feedback_reviewed,
                crate::evaluation::commands::commands_cases::import_eval_case_fixtures,
                crate::evaluation::commands::commands_cases::score_eval_case_run,
                crate::memory::run_guide::get_run_guide,
                crate::memory::run_guide::set_run_guide_goal,
                crate::memory::run_guide::clear_run_guide_goal,
                crate::memory::run_guide::set_interruption_preference,
                crate::memory::run_guide::clear_interruption_preference,
                crate::memory::chat_commands::chat_with_memory,
                crate::recall::commands::recall_start_session,
                crate::recall::commands::recall_send_message,
                crate::recall::commands::recall_stop_generation,
                crate::recall::commands::recall_close_session,
                crate::recall::commands::recall_read_agent_artifact,
                crate::hardware_pebble::commands::sync_pebble_session_from_file,
                crate::hardware_pebble::commands::sync_pebble_session_from_device,
                crate::hardware_pebble::commands::import_pebble_audio,
                crate::hardware_pebble::commands::list_pebble_audio,
                crate::hardware_pebble::commands::get_device_status,
                crate::hardware_pebble::commands::connect_device,
                crate::hardware_pebble::commands::get_device_connection_state,
                crate::hardware_pebble::commands::disconnect_device,
                crate::hardware_pebble::commands::list_pebble_sessions,
                crate::hardware_pebble::commands::read_pebble_timeline,
                crate::context::commands::get_agent_route_snapshot,
                get_runtime_config,
                get_runtime_config_path,
                save_runtime_config,
                crate::world::bench_commands::worldbench_status,
                crate::world::bench_commands::open_worldbench_lab,
                crate::world::bench_commands::worldbench_latest_artifact_root,
                crate::relay::commands::commands_jobs::list_relay_jobs,
                crate::relay::commands::commands_jobs::get_relay_job,
                crate::executors::commands::list_team_profiles,
                crate::executors::commands::get_team_diagnostics,
                crate::integration_commands::integration_list,
                crate::integration_commands::integration_get_status,
                crate::integration_commands::integration_activate,
                crate::integration_commands::integration_deactivate,
                crate::integration_commands::integration_configure,
                crate::projects::list_projects,
                crate::projects::create_project,
                crate::projects::delete_project,
                crate::projects::set_active_project,
                crate::projects::get_active_project,
                desktop_pet_get_state,
                desktop_pet_hide,
                desktop_pet_persist_position,
                desktop_pet_reset_position,
                desktop_pet_show,
                desktop_pet_snap_position,
                desktop_pet_sync_from_config,
                crate::runtime::commands::respond_to_intervention,
            ])
            .setup(|app: &mut tauri::App| {
                log::info!("[SETUP] Starting setup block");
                APP_HANDLE.set(app.handle().clone()).ok();
                log::info!("[SETUP] App handle set");
                log::info!("Cozmio starting...");

                // Ensure root runtime config exists at startup so retention and
                // other runtime knobs are not left as in-memory defaults only.
                match crate::runtime::config::ensure_root_config() {
                    Ok(root_cfg) => {
                        log::info!(
                            "[RUNTIME_CONFIG] cozmio.json ready (schema_version={})",
                            root_cfg.schema_version
                        );
                    }
                    Err(e) => {
                        log::warn!("[RUNTIME_CONFIG] failed to ensure cozmio.json: {}", e);
                    }
                }

                // One-shot migration from legacy config.json -> cozmio.json
                if let Err(e) = crate::runtime::config::migrate_default_paths() {
                    log::warn!("[SETUP] legacy config migration failed (non-fatal): {}", e);
                }

                // Initialize runtime state file
                crate::runtime::state::write_state(&crate::runtime::state::RuntimeState::default());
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

                if let Err(e) = crate::runtime::pet_window::create_pet_window(app.handle()) {
                    log::error!("Failed to create desktop pet window: {}", e);
                } else {
                    log::info!("[SETUP] Desktop pet window ready");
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
            if let Some(action) = crate::runtime::protocol_handler::PendingProtocolAction::from_url(&url_str) {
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
            if let Some(action) = crate::runtime::protocol_handler::PendingProtocolAction::from_url(&url_str) {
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
                crate::runtime::skill_lookup::install_recall_skill_lookup(&data_dir);
                crate::runtime::skill_usage::install_recall_skill_usage_recorder(&data_dir);
                // Clean up empty deprecated directories and orphan temp files (RP-0-4)
                if let Err(e) = crate::maintenance::cleanup::cleanup_empty_dirs(&data_dir) {
                    log::warn!("[MAIN] cleanup_empty_dirs failed (non-fatal): {}", e);
                }

                // Phase 4: Migrate legacy flat paths to agent-native directory
                // layout (perception/, state/, output/). Must run BEFORE
                // ensure_all_dirs so that migrated data is in place when the
                // new directory structure is created.
                match crate::maintenance::path_migrator::migrate_phase4(&data_dir) {
                    Ok(report) => {
                        log::info!(
                            "[MAIN] path migration complete: moved={} skipped={} rolled_back={}",
                            report.moved,
                            report.skipped,
                            report.rolled_back
                        );
                    }
                    Err(e) => {
                        log::warn!("[MAIN] path migration failed (non-fatal): {}", e);
                    }
                }

                // RP-4-4: Clean up expired .migrating/ entries (>7 days old),
                // then rename old directories to .migrating/ for rollback.
                if let Err(e) = crate::maintenance::path_deletion::cleanup_expired_migrations(&data_dir) {
                    log::warn!("[MAIN] cleanup_expired_migrations failed (non-fatal): {}", e);
                }
                match crate::maintenance::path_deletion::delete_old_paths(&data_dir) {
                    Ok(report) => {
                        log::info!(
                            "[MAIN] old path deletion: renamed={} skipped={} failed={}",
                            report.renamed,
                            report.skipped,
                            report.failed
                        );
                    }
                    Err(e) => {
                        log::warn!("[MAIN] delete_old_paths failed (non-fatal): {}", e);
                    }
                }

                let app_paths = crate::utils::paths::AppPaths::new(&data_dir);
                if let Err(error) = app_paths.ensure_all_dirs() {
                    log::error!("[MAIN] failed to initialize app paths: {}", error);
                    return Err(Box::new(error) as Box<dyn std::error::Error>);
                }

                let mut service_manager = crate::runtime::lifecycle::ServiceManager::new();
                service_manager.register_all(crate::runtime::startup::register_all_with_app(
                    app.handle().clone(),
                    &app_paths.base,
                ));
                if let Err(error) = service_manager.start_all() {
                    log::error!("[MAIN] critical service startup failed: {}", error);
                    return Err(Box::new(error) as Box<dyn std::error::Error>);
                }
                app.manage(Mutex::new(service_manager));
                app.manage(app_paths);
                log::info!("[MAIN] ServiceManager started and registered");

                // Initialize integration registry and register adapters.
                let mut registry = crate::integration_registry::IntegrationRegistry::new(app.handle().clone());
                registry.register(std::sync::Arc::new(crate::injective_adapter::InjectiveAdapter));
                tauri::async_runtime::block_on(registry.init_all());
                app.manage(std::sync::Arc::new(registry));
                log::info!("[MAIN] IntegrationRegistry initialized with InjectiveAdapter");

                Ok(())
            })
            .on_window_event(|window: &tauri::Window, event: &tauri::WindowEvent| {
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
        action: crate::runtime::protocol_handler::PendingProtocolAction,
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
