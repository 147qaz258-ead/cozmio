//! Desktop pet window runtime.
//!
//! The pet window is a tiny transparent Tauri window backed by runtime state.
//! It deliberately consumes mechanical app state only; it does not infer user
//! intent, priority, or workflow meaning.

use crate::commands::AppState;
use crate::runtime::config::{DesktopPetConfig, DesktopPetPositionConfig};
use crate::runtime::state_commands::build_state_update;
use crate::runtime::state_commands::state_mini::compute_mini_state;
use crate::runtime::ui_state::StateUpdate;
use serde::Serialize;
use tauri::{
    AppHandle, LogicalSize, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

const PET_WINDOW_LABEL: &str = "pet";
const PET_WINDOW_URL: &str = "index.html?cozmioWindow=pet";
const BASE_PET_SIZE: f64 = 220.0;
const DEFAULT_MARGIN_PX: u32 = 36;

#[derive(Debug, Clone, Serialize)]
pub struct DesktopPetRuntimeConfigSnapshot {
    pub opacity: f64,
    pub bubble_enabled: bool,
    pub bubble_duration_ms: u64,
    pub dock_enabled: bool,
    pub dock_threshold_px: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DesktopPetStateSnapshot {
    pub state: String,
    pub label: String,
    pub detail: Option<String>,
    pub bubble: Option<String>,
    pub updated_at_ms: i64,
    pub config: DesktopPetRuntimeConfigSnapshot,
}

/// Create the desktop pet at startup when the user config allows it.
pub fn create_pet_window(app: &AppHandle) -> Result<(), String> {
    let config = super::pet_window_config::load()?;
    if !config.enabled || !config.launch_on_startup {
        return Ok(());
    }
    ensure_pet_window(app, &config)
}

#[tauri::command]
pub fn desktop_pet_sync_from_config(app: AppHandle) -> Result<(), String> {
    let config = super::pet_window_config::load()?;
    if !config.enabled {
        if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
            window.hide().map_err(|error| error.to_string())?;
        }
        return Ok(());
    }
    ensure_pet_window(&app, &config)?;
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        window.show().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn desktop_pet_show(app: AppHandle) -> Result<(), String> {
    let mut root = crate::runtime::config::load_root_config()?;
    root.desktop_pet.enabled = true;
    super::pet_window_config::save_and_cache(&root)?;
    ensure_pet_window(&app, &root.desktop_pet)?;
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        window.show().map_err(|error| error.to_string())?;
        window.set_focus().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn desktop_pet_hide(app: AppHandle) -> Result<(), String> {
    let mut root = crate::runtime::config::load_root_config()?;
    root.desktop_pet.enabled = false;
    super::pet_window_config::save_and_cache(&root)?;
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        window.hide().map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn desktop_pet_persist_position(x: i32, y: i32, dock: Option<String>) -> Result<(), String> {
    let mut root = crate::runtime::config::load_root_config()?;
    root.desktop_pet.position = Some(DesktopPetPositionConfig {
        x,
        y,
        dock,
        extra: Default::default(),
    });
    super::pet_window_config::save_and_cache(&root)
}

#[tauri::command]
pub fn desktop_pet_reset_position(app: AppHandle) -> Result<(), String> {
    let mut root = crate::runtime::config::load_root_config()?;
    root.desktop_pet.position = None;
    super::pet_window_config::save_and_cache(&root)?;

    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        place_pet_window(&window, &root.desktop_pet)?;
    }
    Ok(())
}

#[tauri::command]
pub fn desktop_pet_snap_position(app: AppHandle) -> Result<(), String> {
    let mut root = crate::runtime::config::load_root_config()?;
    let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) else {
        return Ok(());
    };

    let position = window.outer_position().map_err(|error| error.to_string())?;
    let mut next_x = position.x;
    let mut next_y = position.y;
    let mut dock = None;

    if root.desktop_pet.dock_enabled {
        let size = window.outer_size().map_err(|error| error.to_string())?;
        if let Ok(Some(monitor)) = window.primary_monitor() {
            let monitor_size = monitor.size();
            let threshold = root.desktop_pet.dock_threshold_px as i32;
            let right = monitor_size.width.saturating_sub(size.width) as i32;
            let bottom = monitor_size.height.saturating_sub(size.height) as i32;

            if position.x <= threshold {
                next_x = 0;
                dock = Some("left".to_string());
            } else if right.saturating_sub(position.x) <= threshold {
                next_x = right;
                dock = Some("right".to_string());
            }

            if bottom.saturating_sub(position.y) <= threshold {
                next_y = bottom;
                dock = Some("bottom".to_string());
            }
        }
    }

    window
        .set_position(PhysicalPosition {
            x: next_x,
            y: next_y,
        })
        .map_err(|error| error.to_string())?;

    root.desktop_pet.position = Some(DesktopPetPositionConfig {
        x: next_x,
        y: next_y,
        dock,
        extra: Default::default(),
    });
    super::pet_window_config::save_and_cache(&root)
}

#[tauri::command]
pub fn desktop_pet_get_state(state: State<AppState>) -> Result<DesktopPetStateSnapshot, String> {
    let update = build_state_update(state.inner());
    let config = super::pet_window_config::get();
    Ok(snapshot_from_update(&update, &config))
}

fn ensure_pet_window(app: &AppHandle, config: &DesktopPetConfig) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(PET_WINDOW_LABEL) {
        apply_pet_window_size(&window, config)?;
        if let Some(position) = &config.position {
            let _ = window.set_position(PhysicalPosition {
                x: position.x,
                y: position.y,
            });
        }
        return Ok(());
    }

    let size = pet_window_size(config);
    let window = WebviewWindowBuilder::new(
        app,
        PET_WINDOW_LABEL,
        WebviewUrl::App(PET_WINDOW_URL.into()),
    )
    .title("Cozmio 桌宠")
    .inner_size(size, size)
    .decorations(false)
    .transparent(true)
    .always_on_top(config.always_on_top)
    .resizable(false)
    .visible(true)
    .skip_taskbar(true)
    .shadow(false)
    .build()
    .map_err(|error| format!("Failed to create desktop pet window: {error}"))?;

    place_pet_window(&window, config)?;
    Ok(())
}

fn apply_pet_window_size(window: &WebviewWindow, config: &DesktopPetConfig) -> Result<(), String> {
    let size = pet_window_size(config);
    window
        .set_size(LogicalSize::new(size, size))
        .map_err(|error| error.to_string())
}

fn place_pet_window(window: &WebviewWindow, config: &DesktopPetConfig) -> Result<(), String> {
    if let Some(position) = &config.position {
        window
            .set_position(PhysicalPosition {
                x: position.x,
                y: position.y,
            })
            .map_err(|error| error.to_string())?;
        return Ok(());
    }

    if let Ok(Some(monitor)) = window.primary_monitor() {
        let monitor_size = monitor.size();
        let pet_size = pet_window_size(config).round() as u32;
        let x = monitor_size
            .width
            .saturating_sub(pet_size + DEFAULT_MARGIN_PX) as i32;
        let y = monitor_size
            .height
            .saturating_sub(pet_size + DEFAULT_MARGIN_PX) as i32;
        window
            .set_position(PhysicalPosition { x, y })
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

fn pet_window_size(config: &DesktopPetConfig) -> f64 {
    let scale = if config.scale.is_finite() {
        config.scale.clamp(0.72, 1.4)
    } else {
        1.0
    };
    (BASE_PET_SIZE * scale).round()
}

fn snapshot_from_update(
    update: &StateUpdate,
    config: &DesktopPetConfig,
) -> DesktopPetStateSnapshot {
    let mini_state = compute_mini_state(update);
    let (state, label, bubble) = match mini_state.as_str() {
        "error" => ("error", "异常", Some("运行遇到错误")),
        "confirm" => ("attention", "需要确认", Some("需要你确认")),
        "executing" | "analyzing" | "monitoring" => ("running", "运行中", Some("Cozmio 正在工作")),
        "done" => ("idle", "已完成", Some("任务完成")),
        _ => ("idle", "待机", None),
    };

    DesktopPetStateSnapshot {
        state: state.to_string(),
        label: label.to_string(),
        detail: build_pet_detail(update),
        bubble: bubble.map(str::to_string),
        updated_at_ms: chrono::Utc::now().timestamp_millis(),
        config: DesktopPetRuntimeConfigSnapshot {
            opacity: config.opacity.clamp(0.6, 1.0),
            bubble_enabled: config.bubble_enabled,
            bubble_duration_ms: config.bubble_duration_ms.clamp(1200, 8000),
            dock_enabled: config.dock_enabled,
            dock_threshold_px: config.dock_threshold_px.clamp(8, 64),
        },
    }
}

fn build_pet_detail(update: &StateUpdate) -> Option<String> {
    if let Some(relay) = &update.relay_execution {
        return Some(format!("relay: {}", relay.relay_status));
    }
    if update.pending_confirmation.is_some() {
        return Some("pending confirmation".to_string());
    }
    Some(format!("runtime: {}", update.running_state))
}
