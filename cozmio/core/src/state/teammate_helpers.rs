//! Teammate view transition helpers.
//!
//! Manages entering/exiting teammate view mode and agent dismiss/stop
//! actions. Simplified from the TS `teammateViewHelpers.ts` — the
//! LocalAgentTask retain/evict logic is deferred to a future module.

use crate::state::app_state_store::{AppState, ViewSelectionMode};

/// Enter teammate view for the given task.
///
/// Sets `viewing_agent_task_id` and switches `view_selection_mode` to
/// `ViewingAgent`.
pub fn enter_teammate_view(task_id: &str, state: &mut AppState) {
    log::debug!("entering teammate view for task {}", task_id);
    state.viewing_agent_task_id = Some(task_id.to_string());
    state.view_selection_mode = ViewSelectionMode::ViewingAgent;
}

/// Exit teammate view, returning to the default leader context.
///
/// Clears `viewing_agent_task_id` and resets `view_selection_mode` to `None`.
pub fn exit_teammate_view(state: &mut AppState) {
    if state.viewing_agent_task_id.is_some() {
        log::debug!(
            "exiting teammate view (was task {:?})",
            state.viewing_agent_task_id
        );
    }
    state.viewing_agent_task_id = None;
    state.view_selection_mode = ViewSelectionMode::None;
}

/// Stop or dismiss the agent associated with `task_id`.
///
/// If the dismissed agent is the one currently being viewed, also exits
/// teammate view. The actual agent lifecycle stop is handled by the
/// coordinator; this function only updates the UI-facing state.
pub fn stop_or_dismiss_agent(task_id: &str, state: &mut AppState) {
    log::info!("stop_or_dismiss_agent called for task {}", task_id);

    let was_viewing = state
        .viewing_agent_task_id
        .as_ref()
        .map_or(false, |id| id == task_id);

    if was_viewing {
        exit_teammate_view(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enter_sets_viewing_mode() {
        let mut state = AppState::default();
        enter_teammate_view("task-1", &mut state);
        assert_eq!(state.viewing_agent_task_id.as_deref(), Some("task-1"));
        assert_eq!(state.view_selection_mode, ViewSelectionMode::ViewingAgent);
    }

    #[test]
    fn exit_clears_viewing() {
        let mut state = AppState::default();
        enter_teammate_view("task-1", &mut state);
        exit_teammate_view(&mut state);
        assert!(state.viewing_agent_task_id.is_none());
        assert_eq!(state.view_selection_mode, ViewSelectionMode::None);
    }

    #[test]
    fn dismiss_viewed_agent_exits_view() {
        let mut state = AppState::default();
        enter_teammate_view("task-99", &mut state);
        stop_or_dismiss_agent("task-99", &mut state);
        assert!(state.viewing_agent_task_id.is_none());
        assert_eq!(state.view_selection_mode, ViewSelectionMode::None);
    }

    #[test]
    fn dismiss_other_agent_keeps_view() {
        let mut state = AppState::default();
        enter_teammate_view("task-1", &mut state);
        stop_or_dismiss_agent("task-2", &mut state);
        assert_eq!(state.viewing_agent_task_id.as_deref(), Some("task-1"));
        assert_eq!(state.view_selection_mode, ViewSelectionMode::ViewingAgent);
    }
}
