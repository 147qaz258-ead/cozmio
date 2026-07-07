//! Coordinator mode: orchestration layer for multi-agent workflows.
//!
//! When coordinator mode is enabled, the agent acts as a dispatcher that
//! spawns workers via the `Agent` tool and synthesizes their results.
//! This module provides the mode check, session-mode matching, user-context
//! construction, and the system prompt for the coordinator persona.
//!
//! Translated from `coordinator/coordinatorMode.ts`.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Tool name constants
// ---------------------------------------------------------------------------

/// The Agent tool name (spawns workers).
pub const AGENT_TOOL_NAME: &str = "Agent";

/// The SendMessage tool name (continues an existing worker).
pub const SEND_MESSAGE_TOOL_NAME: &str = "SendMessage";

/// The TaskStop tool name (stops a running worker).
pub const TASK_STOP_TOOL_NAME: &str = "TaskStop";

/// Bash tool name.
pub const BASH_TOOL_NAME: &str = "Bash";

/// File read tool name.
pub const FILE_READ_TOOL_NAME: &str = "Read";

/// File edit tool name.
pub const FILE_EDIT_TOOL_NAME: &str = "Edit";

/// Synthetic output tool name.
pub const SYNTHETIC_OUTPUT_TOOL_NAME: &str = "SyntheticOutput";

/// Team create tool name.
pub const TEAM_CREATE_TOOL_NAME: &str = "TeamCreate";

/// Team delete tool name.
pub const TEAM_DELETE_TOOL_NAME: &str = "TeamDelete";

// ---------------------------------------------------------------------------
// Internal worker tools (excluded from user-facing context)
// ---------------------------------------------------------------------------

/// Tools that are internal to the worker infrastructure and should not be
/// shown in the user-facing "Workers have access to these tools" context.
const INTERNAL_WORKER_TOOLS: &[&str] = &[
    TEAM_CREATE_TOOL_NAME,
    TEAM_DELETE_TOOL_NAME,
    SEND_MESSAGE_TOOL_NAME,
    SYNTHETIC_OUTPUT_TOOL_NAME,
];

// ---------------------------------------------------------------------------
// Async agent allowed tools (placeholder)
// ---------------------------------------------------------------------------

/// The set of tools that async agents (workers) are allowed to use.
///
/// In the full implementation this is read from a constants module.
/// Currently we list the standard set.
const ASYNC_AGENT_ALLOWED_TOOLS: &[&str] = &[
    BASH_TOOL_NAME,
    FILE_READ_TOOL_NAME,
    FILE_EDIT_TOOL_NAME,
    AGENT_TOOL_NAME,
    SEND_MESSAGE_TOOL_NAME,
    TASK_STOP_TOOL_NAME,
    TEAM_CREATE_TOOL_NAME,
    TEAM_DELETE_TOOL_NAME,
    SYNTHETIC_OUTPUT_TOOL_NAME,
    "Grep",
    "Glob",
    "WebFetch",
    "WebSearch",
    "Skill",
];

// ---------------------------------------------------------------------------
// Feature gates
// ---------------------------------------------------------------------------

/// Check whether the scratchpad feature gate is enabled.
///
/// Checks the same gate as `is_scratchpad_enabled()` in the filesystem
/// module. Duplicated here because importing filesystem creates a circular
/// dependency. The actual scratchpad path is passed in via
/// `get_coordinator_user_context`'s `scratchpad_dir` parameter (dependency
/// injection from the query engine, which lives higher in the dep graph).
fn is_scratchpad_gate_enabled() -> bool {
    // Feature flag 'tengu_scratch' is not yet available in Rust.
    // When the feature-flag system is ported, replace this with:
    //   crate::services::analytics::growthbook::check_statsig_feature_gate_cached("tengu_scratch")
    false
}

// ---------------------------------------------------------------------------
// Mode check
// ---------------------------------------------------------------------------

/// Whether coordinator mode is enabled.
///
/// Coordinator mode is controlled by the `CLAUDE_CODE_COORDINATOR_MODE`
/// environment variable. When enabled, the agent acts as a dispatcher
/// that spawns workers and synthesizes results, rather than doing the
/// work directly.
pub fn is_coordinator_mode() -> bool {
    std::env::var("CLAUDE_CODE_COORDINATOR_MODE")
        .map(|v| !v.is_empty() && v != "0" && v != "false")
        .unwrap_or(false)
}

/// Check whether the process is running in simple (reduced) mode.
pub fn is_simple_mode() -> bool {
    std::env::var("CLAUDE_CODE_SIMPLE")
        .map(|v| !v.is_empty() && v != "0" && v != "false")
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Session mode matching
// ---------------------------------------------------------------------------

/// Stored session mode for resume compatibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionMode {
    Coordinator,
    Normal,
}

/// Check if the current coordinator mode matches the session's stored mode.
///
/// If mismatched, flips the environment variable so `is_coordinator_mode()`
/// returns the correct value for the resumed session. Returns a warning
/// message if the mode was switched, or `None` if no switch was needed.
pub fn match_session_mode(session_mode: Option<&SessionMode>) -> Option<String> {
    // No stored mode (old session before mode tracking) -- do nothing
    let session_mode = session_mode?;

    let current_is_coordinator = is_coordinator_mode();
    let session_is_coordinator = *session_mode == SessionMode::Coordinator;

    if current_is_coordinator == session_is_coordinator {
        return None;
    }

    // Flip the env var -- is_coordinator_mode() reads it live, no caching
    if session_is_coordinator {
        std::env::set_var("CLAUDE_CODE_COORDINATOR_MODE", "1");
    } else {
        std::env::remove_var("CLAUDE_CODE_COORDINATOR_MODE");
    }

    log_event(
        "tengu_coordinator_mode_switched",
        &serde_json::json!({
            "to": if session_is_coordinator { "coordinator" } else { "normal" }
        }),
    );

    if session_is_coordinator {
        Some("Entered coordinator mode to match resumed session.".to_string())
    } else {
        Some("Exited coordinator mode to match resumed session.".to_string())
    }
}

// ---------------------------------------------------------------------------
// Logging stub
// ---------------------------------------------------------------------------

/// Log an analytics event (stub until the analytics service is ported).
fn log_event(_event_name: &str, _metadata: &serde_json::Value) {
    // TODO: wire to the analytics service when ported
}

// ---------------------------------------------------------------------------
// User context
// ---------------------------------------------------------------------------

/// MCP client metadata (name only, for prompt construction).
#[derive(Debug, Clone)]
pub struct McpClientInfo {
    pub name: String,
}

/// Build the user-context map for coordinator mode.
///
/// When coordinator mode is active, this injects a `workerToolsContext`
/// entry describing which tools workers have access to. When inactive,
/// returns an empty map.
pub fn get_coordinator_user_context(
    mcp_clients: &[McpClientInfo],
    scratchpad_dir: Option<&str>,
) -> HashMap<String, String> {
    if !is_coordinator_mode() {
        return HashMap::new();
    }

    let worker_tools = if is_simple_mode() {
        let mut tools = vec![BASH_TOOL_NAME, FILE_READ_TOOL_NAME, FILE_EDIT_TOOL_NAME];
        tools.sort();
        tools.join(", ")
    } else {
        let mut tools: Vec<&str> = ASYNC_AGENT_ALLOWED_TOOLS
            .iter()
            .filter(|name| !INTERNAL_WORKER_TOOLS.contains(name))
            .copied()
            .collect();
        tools.sort();
        tools.join(", ")
    };

    let mut content = format!(
        "Workers spawned via the {} tool have access to these tools: {}",
        AGENT_TOOL_NAME, worker_tools
    );

    if !mcp_clients.is_empty() {
        let server_names = mcp_clients
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<&str>>()
            .join(", ");
        content.push_str(&format!(
            "\n\nWorkers also have access to MCP tools from connected MCP servers: {}",
            server_names
        ));
    }

    if let Some(dir) = scratchpad_dir {
        if is_scratchpad_gate_enabled() {
            content.push_str(&format!(
                "\n\nScratchpad directory: {}\nWorkers can read and write here without permission prompts. Use this for durable cross-worker knowledge \u{2014} structure files however fits the work.",
                dir
            ));
        }
    }

    let mut map = HashMap::new();
    map.insert("workerToolsContext".to_string(), content);
    map
}

// System prompt is in coordinator_prompt.rs
pub use super::coordinator_prompt::get_coordinator_system_prompt;

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_coordinator_mode_default_false() {
        // CLAUDE_CODE_COORDINATOR_MODE is typically not set in test
        assert!(!is_coordinator_mode());
    }

    #[test]
    fn match_session_mode_none_returns_none() {
        assert!(match_session_mode(None).is_none());
    }

    #[test]
    fn match_session_mode_matching_returns_none() {
        // In test env, coordinator mode is off; Normal session matches
        assert!(match_session_mode(Some(&SessionMode::Normal)).is_none());
    }

    #[test]
    fn get_coordinator_user_context_empty_when_not_coordinator() {
        let clients = vec![McpClientInfo {
            name: "test-server".to_string(),
        }];
        let ctx = get_coordinator_user_context(&clients, Some("/tmp/scratch"));
        assert!(ctx.is_empty());
    }

    #[test]
    fn worker_tools_excludes_internal() {
        let tools: Vec<&str> = ASYNC_AGENT_ALLOWED_TOOLS
            .iter()
            .filter(|name| !INTERNAL_WORKER_TOOLS.contains(name))
            .copied()
            .collect();
        // Internal tools should not appear in the user-facing list
        assert!(!tools.contains(&TEAM_CREATE_TOOL_NAME));
        assert!(!tools.contains(&TEAM_DELETE_TOOL_NAME));
        assert!(!tools.contains(&SEND_MESSAGE_TOOL_NAME));
        assert!(!tools.contains(&SYNTHETIC_OUTPUT_TOOL_NAME));
    }

    #[test]
    fn system_prompt_contains_tool_names() {
        let prompt = get_coordinator_system_prompt();
        assert!(prompt.contains(AGENT_TOOL_NAME));
        assert!(prompt.contains(SEND_MESSAGE_TOOL_NAME));
        assert!(prompt.contains(TASK_STOP_TOOL_NAME));
    }

    #[test]
    fn system_prompt_contains_worker_capabilities() {
        let prompt = get_coordinator_system_prompt();
        // Default (non-simple) mode
        assert!(prompt.contains("standard tools"));
    }

    #[test]
    fn system_prompt_contains_section_headers() {
        let prompt = get_coordinator_system_prompt();
        assert!(prompt.contains("## 1. Your Role"));
        assert!(prompt.contains("## 2. Your Tools"));
        assert!(prompt.contains("## 3. Workers"));
        assert!(prompt.contains("## 4. Task Workflow"));
        assert!(prompt.contains("## 5. Writing Worker Prompts"));
        assert!(prompt.contains("## 6. Example Session"));
    }

    #[test]
    fn internal_worker_tools_are_defined() {
        assert_eq!(INTERNAL_WORKER_TOOLS.len(), 4);
    }

    #[test]
    fn async_agent_allowed_tools_are_defined() {
        assert!(!ASYNC_AGENT_ALLOWED_TOOLS.is_empty());
    }

    #[test]
    fn tool_name_constants() {
        assert_eq!(AGENT_TOOL_NAME, "Agent");
        assert_eq!(SEND_MESSAGE_TOOL_NAME, "SendMessage");
        assert_eq!(TASK_STOP_TOOL_NAME, "TaskStop");
        assert_eq!(BASH_TOOL_NAME, "Bash");
        assert_eq!(FILE_READ_TOOL_NAME, "Read");
        assert_eq!(FILE_EDIT_TOOL_NAME, "Edit");
    }
}
