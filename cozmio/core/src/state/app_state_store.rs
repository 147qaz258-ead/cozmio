//! Application-level state container.
//!
//! Holds the core UI/runtime flags and selections that drive the Cozmio
//! desktop experience. Inspired by the TS `AppStateStore` but drastically
//! simplified for the Rust port.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Which expanded panel is currently shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExpandedView {
    None,
    Tasks,
    Teammates,
}

impl Default for ExpandedView {
    fn default() -> Self {
        Self::None
    }
}

/// Current mode of the view-selection overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewSelectionMode {
    None,
    SelectingAgent,
    ViewingAgent,
}

impl Default for ViewSelectionMode {
    fn default() -> Self {
        Self::None
    }
}

/// Which footer item is highlighted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FooterItem {
    Tasks,
    Teammates,
    Model,
    Settings,
}

/// Status of the remote (relay) connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RemoteConnectionStatus {
    Connecting,
    Connected,
    Reconnecting,
    Disconnected,
}

impl Default for RemoteConnectionStatus {
    fn default() -> Self {
        Self::Disconnected
    }
}

/// Core application state, owned by the main loop and observed by the UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub verbose: bool,
    pub main_loop_model: Option<String>,
    pub status_line_text: Option<String>,
    pub expanded_view: ExpandedView,
    pub is_brief_only: bool,
    pub selected_ip_agent_index: i32,
    pub coordinator_task_index: i32,
    pub view_selection_mode: ViewSelectionMode,
    pub footer_selection: Option<FooterItem>,
    pub spinner_tip: Option<String>,
    pub agent: Option<String>,
    pub kairos_enabled: bool,
    pub remote_session_url: Option<String>,
    pub remote_connection_status: RemoteConnectionStatus,
    pub remote_background_task_count: u32,
    pub repl_bridge_enabled: bool,
    pub repl_bridge_connected: bool,
    pub repl_bridge_session_active: bool,
    pub repl_bridge_reconnecting: bool,
    pub thinking_enabled: Option<bool>,
    pub prompt_suggestion_enabled: bool,
    pub auth_version: u32,
    pub active_overlays: HashSet<String>,
    pub fast_mode: Option<bool>,
    pub effort_value: Option<String>,
    /// ID of the task currently being viewed in teammate mode.
    pub viewing_agent_task_id: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            verbose: false,
            main_loop_model: None,
            status_line_text: None,
            expanded_view: ExpandedView::None,
            is_brief_only: false,
            selected_ip_agent_index: -1,
            coordinator_task_index: -1,
            view_selection_mode: ViewSelectionMode::None,
            footer_selection: None,
            spinner_tip: None,
            agent: None,
            kairos_enabled: false,
            remote_session_url: None,
            remote_connection_status: RemoteConnectionStatus::Disconnected,
            remote_background_task_count: 0,
            repl_bridge_enabled: false,
            repl_bridge_connected: false,
            repl_bridge_session_active: false,
            repl_bridge_reconnecting: false,
            thinking_enabled: None,
            prompt_suggestion_enabled: false,
            auth_version: 0,
            active_overlays: HashSet::new(),
            fast_mode: None,
            effort_value: None,
            viewing_agent_task_id: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_state_has_sensible_values() {
        let state = AppState::default();
        assert!(!state.verbose);
        assert!(state.main_loop_model.is_none());
        assert_eq!(state.expanded_view, ExpandedView::None);
        assert_eq!(state.view_selection_mode, ViewSelectionMode::None);
        assert!(state.viewing_agent_task_id.is_none());
        assert!(state.active_overlays.is_empty());
    }

    #[test]
    fn roundtrip_serde() {
        let state = AppState::default();
        let json = serde_json::to_string(&state).expect("serialize");
        let back: AppState = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(back.verbose, state.verbose);
        assert_eq!(back.expanded_view, state.expanded_view);
    }
}
