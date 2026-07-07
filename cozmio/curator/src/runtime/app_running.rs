//! Minimal app running state for standalone curator mode.

use std::sync::atomic::{AtomicBool, Ordering};

static RUNNING_STATE: AtomicBool = AtomicBool::new(false);

pub fn is_running() -> bool {
    RUNNING_STATE.load(Ordering::SeqCst)
}

pub fn set_running(running: bool) {
    RUNNING_STATE.store(running, Ordering::SeqCst);
}
