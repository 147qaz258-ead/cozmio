#[allow(unused_imports)]
pub use crate::context::commands::*;
#[allow(unused_imports)]
pub use crate::evaluation::commands::*;
#[allow(unused_imports)]
pub use crate::executors::commands::*;
#[allow(unused_imports)]
pub use crate::maintenance::commands::*;
#[allow(unused_imports)]
pub use crate::memory::chat_commands::*;
#[allow(unused_imports)]
pub use crate::memory::commands::*;
#[allow(unused_imports)]
pub use crate::memory::competition_commands::*;
#[allow(unused_imports)]
pub use crate::memory::feedback_commands::*;
#[allow(unused_imports)]
pub use crate::memory::run_guide::*;
#[allow(unused_imports)]
pub use crate::observer::commands::*;
#[allow(unused_imports)]
pub use crate::relay::commands::*;
#[allow(unused_imports)]
pub use crate::runtime::commands::*;
#[allow(unused_imports)]
pub use crate::runtime::mini_window::*;
#[allow(unused_imports)]
pub use crate::runtime::pet_window::*;
#[allow(unused_imports)]
pub use crate::runtime::state_commands::*;
#[allow(unused_imports)]
pub use crate::runtime::wake_monitor::*;
#[allow(unused_imports)]
// TODO: traces::commands moved to cozmio_core
#[allow(unused_imports)]
pub use crate::world::bench_commands::*;

// Re-export trace commands from cozmio_core
#[allow(unused_imports)]
pub use cozmio_core::commands::*;

pub use crate::executors::{
    supported_actions_for_adapter, ClaudeRuntimeFacts, ExecutorAdapterInfo,
    ExecutorAdapterSnapshot, ExecutorCapability, ExecutorConnectionStatus, ExecutorControlResult,
    ExecutorRegistry, ExecutorRuntimeFacts, RelayRuntimeFacts,
};

#[allow(unused_imports)]
pub use crate::projects::*;

use crate::config::Config;
use crate::logging::ActionLogger;
use crate::runtime::tray::{TrayIcon, TrayState};
use crate::runtime::ui_state::{
    CurrentTaskInfo, JudgmentInfo, MemoryDebugInfo, PendingConfirmationInfo, PromptDebugInfo,
    RelayExecutionInfo, RuntimeSignalInfo, WindowInfo,
};
use std::sync::RwLock;

/// Application global state managed by Tauri.
///
/// This facade keeps the public `commands::AppState` API stable while command
/// implementations live in their owning feature modules.
pub struct AppState {
    pub config: RwLock<Config>,
    pub logger: ActionLogger,
    pub tray_state: RwLock<TrayState>,
    pub tray_handle: RwLock<Option<TrayIcon>>,
    pub current_window: RwLock<Option<WindowInfo>>,
    pub last_judgment: RwLock<Option<JudgmentInfo>>,
    pub runtime_signal: RwLock<Option<RuntimeSignalInfo>>,
    pub prompt_debug: RwLock<Option<PromptDebugInfo>>,
    pub memory_debug: RwLock<Option<MemoryDebugInfo>>,
    pub pending_confirmation: RwLock<Option<PendingConfirmationInfo>>,
    pub current_task: RwLock<Option<CurrentTaskInfo>>,
    pub relay_execution: RwLock<Option<RelayExecutionInfo>>,
    /// Source label for last inference result: "Local Agent Box" or "Local Mock".
    pub inference_source: RwLock<Option<String>>,
    pub update_state: RwLock<crate::maintenance::updater::UpdateState>,
}

unsafe impl Send for AppState {}
unsafe impl Sync for AppState {}

impl AppState {
    pub fn new() -> Self {
        let initial_config = match crate::runtime::config::load_effective_config()
            .map(|e| e.to_legacy_config())
        {
            Ok(config) => config,
            Err(error) => {
                log::error!(
                    "[CONFIG] Failed to load persisted config for AppState, falling back to defaults: {}",
                    error
                );
                Config::default()
            }
        };
        Self {
            config: RwLock::new(initial_config),
            logger: ActionLogger::new(),
            tray_state: RwLock::new(TrayState::default()),
            tray_handle: RwLock::new(None),
            current_window: RwLock::new(None),
            last_judgment: RwLock::new(None),
            runtime_signal: RwLock::new(None),
            prompt_debug: RwLock::new(None),
            memory_debug: RwLock::new(None),
            pending_confirmation: RwLock::new(None),
            current_task: RwLock::new(None),
            relay_execution: RwLock::new(None),
            inference_source: RwLock::new(None),
            update_state: RwLock::new(crate::maintenance::updater::UpdateState::None),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// RP-8: Session persistence commands (not yet registered to Tauri)
// ---------------------------------------------------------------------------

use cozmio_recall::session_store::SessionStore;

/// Resolve the Cozmio data directory for session storage.
fn session_data_dir() -> Result<std::path::PathBuf, String> {
    dirs::data_local_dir()
        .map(|p| p.join("cozmio"))
        .ok_or_else(|| "cannot resolve local data directory".to_string())
}

/// Resume a previously saved session by loading its state from disk.
/// Returns the serialized SessionState as JSON.
pub fn recall_resume_session(session_id: String) -> Result<String, String> {
    let data_dir = session_data_dir()?;
    let store = SessionStore::new(&data_dir);
    let state = store.load_session(&session_id)?;
    serde_json::to_string_pretty(&state).map_err(|e| format!("serialize session: {}", e))
}

/// List all persisted sessions. Returns a JSON array of SessionMeta objects.
pub fn recall_list_sessions() -> Result<String, String> {
    let data_dir = session_data_dir()?;
    let store = SessionStore::new(&data_dir);
    let metas = store.list_sessions()?;
    serde_json::to_string_pretty(&metas).map_err(|e| format!("serialize session list: {}", e))
}

/// Delete a persisted session by session_id.
pub fn recall_delete_session(session_id: String) -> Result<(), String> {
    let data_dir = session_data_dir()?;
    let store = SessionStore::new(&data_dir);
    store.delete_session(&session_id)
}

/// Get metadata for a single session without loading the full message history.
/// Returns the serialized SessionMeta as JSON.
pub fn recall_get_session_meta(session_id: String) -> Result<String, String> {
    let data_dir = session_data_dir()?;
    let store = SessionStore::new(&data_dir);
    let state = store.load_session(&session_id)?;
    let meta = cozmio_recall::session_store::SessionMeta {
        session_id: state.session_id,
        created_at: state.created_at,
        updated_at: state.updated_at,
        message_count: state.metadata.message_count,
        model: state.metadata.model,
        project_path: state.metadata.project_path,
    };
    serde_json::to_string_pretty(&meta).map_err(|e| format!("serialize session meta: {}", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_app_state_new() {
        let state = AppState::new();
        assert!(
            state
                .config
                .read()
                .unwrap()
                .ollama_url
                .starts_with("http://"),
            "ollama_url should be a valid HTTP URL"
        );
        assert_eq!(*state.tray_state.read().unwrap(), TrayState::Idle);
    }

    #[test]
    fn test_app_state_with_rwlock() {
        let state = AppState::new();
        *state.tray_state.write().unwrap() = TrayState::Processing;
        assert_eq!(*state.tray_state.read().unwrap(), TrayState::Processing);
    }

    #[test]
    fn test_tray_state_serialize() {
        let state = TrayState::Idle;
        let json = serde_json::to_string(&state).unwrap();
        let parsed: TrayState = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, TrayState::Idle);
    }

    // RP-8: Session persistence command tests

    #[test]
    fn recall_resume_session_returns_error_for_missing() {
        let result = recall_resume_session("nonexistent-session".to_string());
        assert!(result.is_err(), "should fail for nonexistent session");
    }

    #[test]
    fn recall_delete_session_returns_error_for_missing() {
        let result = recall_delete_session("nonexistent-session".to_string());
        assert!(result.is_err(), "should fail for nonexistent session");
    }

    #[test]
    fn recall_get_session_meta_returns_error_for_missing() {
        let result = recall_get_session_meta("nonexistent-session".to_string());
        assert!(result.is_err(), "should fail for nonexistent session");
    }
}
