//! In-process teammate task module.
//!
//! A teammate is a sub-agent that runs inside the same process as its parent
//! session. This module provides the types and helpers for the teammate task
//! lifecycle.

pub mod types;

pub use types::{
    is_in_process_teammate_task, append_capped_message, AgentDefinition, AgentProgress,
    AgentToolResult, BuiltInAgentDefinition, CustomAgentDefinition, InProcessTeammateTaskState,
    Message, PluginAgentDefinition, TaskStateBase, TeammateIdentity, ToolActivity,
    TEAMMATE_MESSAGES_UI_CAP,
};
