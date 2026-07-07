//! Floating mini window module
//! Creates a small always-on-top panel that shows the current agent state

use crate::commands::{emit_state_update, AppState};
use crate::runtime::app_running::{is_running, set_running};
use crate::runtime::tray::TrayState;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
};

/// Creates the floating mini window as a borderless always-on-top panel.
/// Fails silently if the window already exists.
pub fn create_mini_window(app: &AppHandle) -> Result<(), String> {
    // Check if mini window already exists
    if app.get_webview_window("mini").is_some() {
        log::info!("[MINI_WINDOW] Already exists, skipping");
        return Ok(());
    }

    log::info!("[MINI_WINDOW] Creating floating mini window");

    let window = WebviewWindowBuilder::new(app, "mini", WebviewUrl::App("mini.html".into()))
        .title("Cozmio 工位")
        .inner_size(186.0, 112.0)
        .decorations(false)
        .always_on_top(true)
        .resizable(false)
        .visible(true)
        .skip_taskbar(true)
        .shadow(false)
        .build()
        .map_err(|e| format!("Failed to create mini window: {}", e))?;

    // Position window at bottom-right of the primary monitor
    if let Ok(Some(monitor)) = window.primary_monitor() {
        let monitor_size = monitor.size();
        let x = monitor_size.width.saturating_sub(206) as i32;
        let y = monitor_size.height.saturating_sub(144) as i32;
        let _ = window.set_position(PhysicalPosition { x, y });
        let _ = window.set_size(LogicalSize::new(186.0, 112.0));
    }

    log::info!("[MINI_WINDOW] Created successfully");
    Ok(())
}

/// Handle floating mini window quick actions.
#[tauri::command]
pub fn mini_action(app: tauri::AppHandle, action: String) -> Result<(), String> {
    match action.as_str() {
        "confirm" => {
            crate::relay::commands::confirm_pending_task(app)?;
            Ok(())
        }
        "interrupt" => {
            crate::relay::commands::interrupt_current_task(app)?;
            Ok(())
        }
        "toggle" => {
            if is_running() {
                set_running(false);
                {
                    let state = app.state::<AppState>();
                    *state.tray_state.write().unwrap() = TrayState::Idle;
                }
                crate::runtime::state::record_running_state();
                let _ = app.emit("running-state-changed", "Stopped");
            } else {
                set_running(true);
                crate::runtime::state::record_running_state();
                let _ = app.emit("running-state-changed", "Running");
            }
            emit_state_update(&app);
            Ok(())
        }
        _ => Err(format!("unknown action: {}", action)),
    }
}
