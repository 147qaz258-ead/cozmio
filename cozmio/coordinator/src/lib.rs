//! Coordinator mode: multi-agent orchestration.
//!
//! When enabled, the coordinator acts as a dispatcher that spawns workers
//! and synthesizes their results. This module provides the mode check,
//! session-mode matching, user-context construction, and the system prompt
//! for the coordinator persona.

pub mod coordinator_mode;
pub mod coordinator_prompt;

pub use coordinator_mode::{
    get_coordinator_user_context, is_coordinator_mode, match_session_mode, McpClientInfo,
    SessionMode, AGENT_TOOL_NAME, BASH_TOOL_NAME, FILE_EDIT_TOOL_NAME, FILE_READ_TOOL_NAME,
    SEND_MESSAGE_TOOL_NAME, TASK_STOP_TOOL_NAME,
};
pub use coordinator_prompt::get_coordinator_system_prompt;
