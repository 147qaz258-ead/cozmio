//! Application running state flag.
//!
//! Stub: always returns true. The real implementation checks a global
//! atomic flag set by the Tauri lifecycle layer.

/// Returns whether the application is currently running.
pub fn is_running() -> bool {
    true
}
