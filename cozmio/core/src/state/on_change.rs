//! Side-effect handler for `AppState` transitions.
//!
//! Logs meaningful changes (verbose toggle, model switch, expanded view)
//! and provides a hook point for future Rust-native side effects.
//! Skips JS-specific concerns (CCR/SDK notifications, bridge permissions, auth cache).

use crate::state::app_state_store::{AppState, ExpandedView};

/// Inspect the diff between `old_state` and `new_state` and react accordingly.
///
/// This is the Rust equivalent of the TS `onChangeAppState` function, stripped
/// of browser/JS-specific side effects.
pub fn on_change_app_state(old_state: &AppState, new_state: &AppState) {
    if old_state.verbose != new_state.verbose {
        log::info!(
            "verbose flag changed: {} -> {}",
            old_state.verbose,
            new_state.verbose
        );
    }

    if old_state.expanded_view != new_state.expanded_view {
        let label = |v: ExpandedView| match v {
            ExpandedView::None => "None",
            ExpandedView::Tasks => "Tasks",
            ExpandedView::Teammates => "Teammates",
        };
        log::info!(
            "expanded_view changed: {} -> {}",
            label(old_state.expanded_view),
            label(new_state.expanded_view)
        );
    }

    if old_state.main_loop_model != new_state.main_loop_model {
        log::info!(
            "main_loop_model changed: {:?} -> {:?}",
            old_state.main_loop_model,
            new_state.main_loop_model
        );
    }

    if old_state.remote_connection_status != new_state.remote_connection_status {
        log::info!(
            "remote_connection_status changed: {:?} -> {:?}",
            old_state.remote_connection_status,
            new_state.remote_connection_status
        );
    }

    if old_state.repl_bridge_connected != new_state.repl_bridge_connected {
        log::info!(
            "repl_bridge_connected changed: {} -> {}",
            old_state.repl_bridge_connected,
            new_state.repl_bridge_connected
        );
    }

    if old_state.fast_mode != new_state.fast_mode {
        log::info!(
            "fast_mode changed: {:?} -> {:?}",
            old_state.fast_mode,
            new_state.fast_mode
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::app_state_store::RemoteConnectionStatus;

    #[test]
    fn detects_model_change() {
        let mut old = AppState::default();
        old.main_loop_model = Some("claude-sonnet".into());
        let mut new = old.clone();
        new.main_loop_model = Some("claude-opus".into());
        // Should not panic; just logs.
        on_change_app_state(&old, &new);
    }

    #[test]
    fn detects_verbose_toggle() {
        let old = AppState::default();
        let mut new = old.clone();
        new.verbose = true;
        on_change_app_state(&old, &new);
    }

    #[test]
    fn detects_remote_status_change() {
        let old = AppState::default();
        let mut new = old.clone();
        new.remote_connection_status = RemoteConnectionStatus::Connected;
        on_change_app_state(&old, &new);
    }
}
