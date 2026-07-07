//! Bootstrap state — session-level metadata available from startup.
//!
//! Holds the global singleton that records the original CWD, project root,
//! cost tracking, session identity, and timing. Inspired by the TS
//! `bootstrap.ts` but stripped of JS-specific concerns (OTel providers,
//! GrowthBook, SDK hooks, etc.).

use once_cell::sync::Lazy;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Instant;

/// Session-level bootstrap metadata.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapState {
    /// Working directory when the session was created.
    pub original_cwd: PathBuf,
    /// Detected project root (directory containing `.git` or manifest).
    pub project_root: Option<PathBuf>,
    /// Accumulated API cost in USD.
    pub total_cost_usd: f64,
    /// Session start instant (not serializable; used for elapsed calculations).
    #[serde(skip)]
    pub start_instant: Option<Instant>,
    /// Wall-clock timestamp when the session started (milliseconds since epoch).
    pub start_time_ms: i64,
    /// Wall-clock timestamp of the last user interaction.
    pub last_interaction_time_ms: i64,
    /// Unique session identifier.
    pub session_id: String,
    /// Whether the session is running in interactive (REPL) mode.
    pub is_interactive: bool,
    /// Current working directory (may differ from `original_cwd` after `cd`).
    pub cwd: PathBuf,
}

impl BootstrapState {
    /// Create a new bootstrap state with sensible defaults.
    ///
    /// `start_time_ms` and `last_interaction_time_ms` are set to the current
    /// epoch time. Callers should override fields as needed.
    pub fn new(session_id: String, cwd: PathBuf) -> Self {
        let now_ms = chrono::Utc::now().timestamp_millis();
        Self {
            original_cwd: cwd.clone(),
            project_root: None,
            total_cost_usd: 0.0,
            start_instant: Some(Instant::now()),
            start_time_ms: now_ms,
            last_interaction_time_ms: now_ms,
            session_id,
            is_interactive: true,
            cwd,
        }
    }

    /// Record that a user interaction just occurred.
    pub fn touch_interaction(&mut self) {
        self.last_interaction_time_ms = chrono::Utc::now().timestamp_millis();
    }

    /// Add to the accumulated cost.
    pub fn add_cost(&mut self, cost_usd: f64) {
        self.total_cost_usd += cost_usd;
    }
}

// ---------------------------------------------------------------------------
// Global singleton access
// ---------------------------------------------------------------------------

static BOOTSTRAP: Lazy<RwLock<Option<BootstrapState>>> = Lazy::new(|| RwLock::new(None));

/// Obtain a clone of the current bootstrap state, if initialized.
pub fn get_bootstrap_state() -> Option<BootstrapState> {
    let guard = BOOTSTRAP.read();
    guard.clone()
}

/// Replace the global bootstrap state.
///
/// Typically called once during application startup.
pub fn set_bootstrap_state(state: BootstrapState) {
    let mut guard = BOOTSTRAP.write();
    *guard = Some(state);
}

/// Update the global bootstrap state in-place via a closure.
///
/// Returns `false` if the state has not been initialized yet.
pub fn update_bootstrap_state(f: impl FnOnce(&mut BootstrapState)) -> bool {
    let mut guard = BOOTSTRAP.write();
    if let Some(ref mut state) = *guard {
        f(state);
        true
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_state_sets_defaults() {
        let state = BootstrapState::new("sess-1".into(), PathBuf::from("/tmp"));
        assert_eq!(state.session_id, "sess-1");
        assert_eq!(state.cwd, PathBuf::from("/tmp"));
        assert_eq!(state.original_cwd, PathBuf::from("/tmp"));
        assert!(state.start_time_ms > 0);
        assert!(state.total_cost_usd.abs() < f64::EPSILON);
    }

    #[test]
    fn add_cost_accumulates() {
        let mut state = BootstrapState::new("s".into(), PathBuf::from("/"));
        state.add_cost(0.05);
        state.add_cost(0.03);
        assert!((state.total_cost_usd - 0.08).abs() < f64::EPSILON);
    }

    #[test]
    fn global_set_and_get() {
        let state = BootstrapState::new("g-test".into(), PathBuf::from("/home"));
        set_bootstrap_state(state);
        let retrieved = get_bootstrap_state().expect("should be set");
        assert_eq!(retrieved.session_id, "g-test");
        // Clean up for other tests.
        *BOOTSTRAP.write() = None;
    }

    #[test]
    fn update_returns_false_when_unset() {
        *BOOTSTRAP.write() = None;
        assert!(!update_bootstrap_state(|_| {}));
    }

    #[test]
    fn update_mutates_when_set() {
        set_bootstrap_state(BootstrapState::new("u-test".into(), PathBuf::from("/")));
        let ok = update_bootstrap_state(|s| {
            s.total_cost_usd = 1.23;
        });
        assert!(ok);
        let retrieved = get_bootstrap_state().expect("should be set");
        assert!((retrieved.total_cost_usd - 1.23).abs() < f64::EPSILON);
        *BOOTSTRAP.write() = None;
    }
}
