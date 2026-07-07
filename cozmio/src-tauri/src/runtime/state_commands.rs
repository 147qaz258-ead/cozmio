use crate::logging::ActionRecord;
use crate::runtime::app_running::is_running;
use crate::runtime::tray::update_tray_icon;
use crate::runtime::tray::TrayState;
use crate::runtime::ui_state::{
    CurrentTaskInfo, JudgmentInfo, MemoryContentItem, MemoryDebugInfo, MemoryRetrievalHealthInfo,
    PendingConfirmationInfo, PromptDebugInfo, RecallEventItem, RecallFeedbackItem,
    RecallMemoryItem, RelayExecutionInfo, RuntimeSignalInfo, StateUpdate, TaskProposalSummary,
    WindowInfo,
};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::commands::AppState;
use tauri::{Emitter, Manager};

#[path = "state_emit.rs"]
pub mod state_emit;
#[path = "state_health.rs"]
pub mod state_health;
#[path = "state_memory_health.rs"]
pub mod state_memory_health;
#[path = "state_mini.rs"]
pub mod state_mini;
#[path = "state_session.rs"]
pub mod state_session;
#[path = "state_snapshot.rs"]
pub mod state_snapshot;
#[path = "state_store.rs"]
pub mod state_store;

pub use state_emit::emit_state_update;
pub use state_health::health_check_chat;
pub(crate) use state_memory_health::build_state_update;
pub use state_session::notify_executor_session_ended;
pub use state_snapshot::current_config_snapshot;
pub(crate) use state_store::mark_relay_interrupting;
pub use state_store::{
    has_active_task, has_pending_confirmation, log_task_action, store_current_task,
    store_current_task_safe, store_current_task_state, store_current_window, store_last_judgment,
    store_memory_debug, store_pending_confirmation, store_pending_confirmation_safe,
    store_prompt_debug, store_relay_execution, store_relay_execution_safe, store_runtime_signal,
};
