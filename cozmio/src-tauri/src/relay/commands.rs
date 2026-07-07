use crate::commands::{
    emit_state_update, log_task_action, mark_relay_interrupting, store_current_task,
    store_current_task_state, store_last_judgment, store_pending_confirmation,
    store_relay_execution, AppState,
};
use crate::logging::ActionRecord;
use crate::relay::bridge::{send_inference_request_with_context, RelayDispatchRequest};
use crate::runtime::ui_state::{CurrentTaskInfo, JudgmentInfo};
use tauri::Manager;
#[path = "commands_confirm.rs"]
pub mod commands_confirm;
#[path = "commands_decision.rs"]
pub mod commands_decision;
#[path = "commands_demo.rs"]
pub mod commands_demo;
#[path = "commands_jobs.rs"]
pub mod commands_jobs;
#[path = "commands_token.rs"]
pub mod commands_token;

pub use commands_confirm::confirm_pending_task;
pub use commands_decision::{cancel_pending_task, dismiss_pending_task};
pub use commands_demo::{interrupt_current_task, run_relay_demo};
pub use commands_jobs::{get_relay_job, list_relay_jobs};
pub use commands_token::{cancel_pending_task_by_token, confirm_pending_task_by_token};
