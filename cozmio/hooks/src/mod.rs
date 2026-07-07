//! Hook execution engine for the agent lifecycle.
//!
//! Hooks are user-defined shell commands that run at specific lifecycle points
//! (PreToolUse, PostToolUse, SessionStart, etc.). They can approve, deny, or
//! modify tool calls and outputs.

pub mod hook_events;
pub mod hook_helpers;
pub mod hooks_config_snapshot;
pub mod exec_prompt_hook;

// Modules still containing TypeScript (to be translated):
// pub mod api_query_hook_helper;
// pub mod async_hook_registry;
// pub mod exec_agent_hook;
// pub mod exec_http_hook;
// pub mod file_changed_watcher;
// pub mod hooks_config_manager;
// pub mod hooks_settings;
// pub mod post_sampling_hooks;
// pub mod register_frontmatter_hooks;
// pub mod register_skill_hooks;
// pub mod session_hooks;
// pub mod skill_improvement;
// pub mod ssrf_guard;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Hook lifecycle points
// ---------------------------------------------------------------------------

/// All lifecycle points where hooks can be attached.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum HookPoint {
    PreToolUse,
    PostToolUse,
    PostToolUseFailure,
    PreCompact,
    PostCompact,
    SessionStart,
    SessionEnd,
    Stop,
    StopFailure,
    SubagentStart,
    SubagentStop,
    PermissionRequest,
    PermissionDenied,
    Notification,
    FileChanged,
    ConfigChange,
    CwdChanged,
    InstructionsLoaded,
    TaskCreated,
    TaskCompleted,
    TeammateIdle,
}

/// A single hook definition from settings.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookDefinition {
    /// The shell command to run.
    pub command: String,
    /// Optional timeout in milliseconds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout_ms: Option<u64>,
}

/// Hook configuration: maps lifecycle points to their hooks.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HookConfig {
    #[serde(flatten)]
    pub hooks: HashMap<HookPoint, Vec<HookDefinition>>,
}

// ---------------------------------------------------------------------------
// Hook execution result
// ---------------------------------------------------------------------------

/// Result from a pre-tool hook execution.
#[derive(Debug, Clone)]
pub enum HookDecision {
    /// Allow the tool call to proceed.
    Approve,
    /// Block the tool call with a reason.
    Block { reason: String },
    /// Modify the tool input.
    Modify { modified_input: serde_json::Value },
}

/// Result from a post-tool hook execution.
#[derive(Debug, Clone)]
pub struct PostHookResult {
    /// Optionally modified output.
    pub modified_output: Option<String>,
}

// ---------------------------------------------------------------------------
// Hook executor
// ---------------------------------------------------------------------------

/// Execute all hooks for a given lifecycle point.
pub async fn execute_hooks(
    _point: &HookPoint,
    _input: &serde_json::Value,
    _config: &HookConfig,
) -> Vec<HookDecision> {
    // TODO: spawn shell commands, parse JSON output
    vec![]
}

/// Execute pre-tool hooks and return the aggregate decision.
pub async fn execute_pre_tool_hooks(
    tool_name: &str,
    tool_input: &serde_json::Value,
    config: &HookConfig,
) -> HookDecision {
    let input = serde_json::json!({
        "tool_name": tool_name,
        "tool_input": tool_input,
    });
    let decisions = execute_hooks(&HookPoint::PreToolUse, &input, config).await;
    for decision in decisions {
        match decision {
            HookDecision::Block { reason } => return HookDecision::Block { reason },
            HookDecision::Modify { modified_input } => return HookDecision::Modify { modified_input },
            HookDecision::Approve => continue,
        }
    }
    HookDecision::Approve
}

/// Execute post-tool hooks and return optional modified output.
pub async fn execute_post_tool_hooks(
    tool_name: &str,
    tool_output: &str,
    config: &HookConfig,
) -> PostHookResult {
    let input = serde_json::json!({
        "tool_name": tool_name,
        "tool_output": tool_output,
    });
    let decisions = execute_hooks(&HookPoint::PostToolUse, &input, config).await;
    let mut modified = None;
    for decision in decisions {
        if let HookDecision::Modify { modified_input } = decision {
            if let Some(s) = modified_input.as_str() {
                modified = Some(s.to_string());
            }
        }
    }
    PostHookResult { modified_output: modified }
}
