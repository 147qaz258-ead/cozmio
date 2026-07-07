//! Minimal app running state for world background loops.
//!
//! The Tauri runtime mirrors its app state here so independent world loops
//! do not perform capture/projection work while the desktop app is Stopped.

use std::sync::atomic::{AtomicBool, Ordering};

static RUNNING_STATE: AtomicBool = AtomicBool::new(false);

/// Returns whether the application is currently running.
pub fn is_running() -> bool {
    RUNNING_STATE.load(Ordering::SeqCst)
}

pub fn set_running(running: bool) {
    RUNNING_STATE.store(running, Ordering::SeqCst);
}
