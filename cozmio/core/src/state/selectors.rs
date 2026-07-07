//! Pure selector functions over `AppState`.
//!
//! Stateless helpers that derive view-layer values from the current app state,
//! mirroring the TS `selectors.ts` module.

use crate::state::app_state_store::{AppState, ViewSelectionMode};

/// Which agent context is active for user input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveAgentForInput {
    Leader,
    Viewed,
    NamedAgent,
}

/// Stub representing a minimal task record for selector return values.
/// Will be replaced with the real `TaskState` type once available.
#[derive(Debug, Clone)]
pub struct TaskStub {
    pub task_id: String,
    pub agent_name: Option<String>,
}

/// Return the task currently being viewed in teammate mode, if any.
pub fn get_viewed_teammate_task(state: &AppState) -> Option<TaskStub> {
    state.viewing_agent_task_id.as_ref().map(|id| TaskStub {
        task_id: id.clone(),
        agent_name: state.agent.clone(),
    })
}

/// Determine which agent context should receive user input.
pub fn get_active_agent_for_input(state: &AppState) -> ActiveAgentForInput {
    if state.view_selection_mode == ViewSelectionMode::ViewingAgent
        && state.viewing_agent_task_id.is_some()
    {
        ActiveAgentForInput::Viewed
    } else if state.agent.is_some() {
        ActiveAgentForInput::NamedAgent
    } else {
        ActiveAgentForInput::Leader
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leader_when_no_agent() {
        let state = AppState::default();
        assert_eq!(
            get_active_agent_for_input(&state),
            ActiveAgentForInput::Leader
        );
    }

    #[test]
    fn named_agent_when_set() {
        let mut state = AppState::default();
        state.agent = Some("researcher".into());
        assert_eq!(
            get_active_agent_for_input(&state),
            ActiveAgentForInput::NamedAgent
        );
    }

    #[test]
    fn viewed_when_in_viewing_mode() {
        let mut state = AppState::default();
        state.view_selection_mode = ViewSelectionMode::ViewingAgent;
        state.viewing_agent_task_id = Some("task-42".into());
        assert_eq!(
            get_active_agent_for_input(&state),
            ActiveAgentForInput::Viewed
        );
    }

    #[test]
    fn viewed_teammate_task_returns_none_by_default() {
        let state = AppState::default();
        assert!(get_viewed_teammate_task(&state).is_none());
    }

    #[test]
    fn viewed_teammate_task_returns_stub() {
        let mut state = AppState::default();
        state.viewing_agent_task_id = Some("task-7".into());
        let stub = get_viewed_teammate_task(&state).expect("should exist");
        assert_eq!(stub.task_id, "task-7");
    }
}
