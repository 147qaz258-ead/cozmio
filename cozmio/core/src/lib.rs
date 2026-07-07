use serde::Serialize;

// Constants migrated from Claude Code
pub mod constants;

// Original cozmio_core modules
pub mod error;
pub mod monitor;
pub mod screenshot;
pub mod types;
pub mod window;

// Modules migrated from src-tauri
pub mod bootstrap;
pub mod commands;
pub mod context_types;
pub mod errors;
pub mod external_task;
pub mod journal;
pub mod logging;
pub mod paths;
pub mod schemas;
pub mod secure_storage;
pub mod state;
pub mod traces;

pub use error::CaptureError;
pub use monitor::{get_monitor_by_index, get_monitors};
pub use screenshot::Screenshot;
pub use types::{MonitorInfo, Rect, WindowInfo};
pub use window::{
    get_all_windows, get_foreground_window_info, get_window_by_hwnd, work_area_for_rect,
};

#[derive(Debug, Clone, Serialize)]
pub struct CaptureAllResult {
    pub screenshot: Option<Screenshot>,
    pub foreground_window: Option<WindowInfo>,
    pub all_windows: WindowListResult,
    pub timestamp: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct WindowListResult {
    pub count: usize,
    pub windows: Vec<WindowInfo>,
    pub timestamp: i64,
}

pub fn capture_all(monitor_index: u32) -> Result<CaptureAllResult, CaptureError> {
    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;

    let screenshot = match Screenshot::capture(monitor_index) {
        Ok(s) => s,
        Err(e) => {
            eprintln!(
                "[capture_all] screenshot failed for monitor {}: {:?}",
                monitor_index, e
            );
            None
        }
    };
    let foreground_window = match get_foreground_window_info() {
        Ok(w) => Some(w),
        Err(e) => {
            eprintln!("[capture_all] foreground_window failed: {:?}", e);
            None
        }
    };
    let all_windows = get_all_windows()?;

    Ok(CaptureAllResult {
        screenshot,
        foreground_window,
        all_windows: WindowListResult {
            count: all_windows.len(),
            windows: all_windows,
            timestamp,
        },
        timestamp,
    })
}
