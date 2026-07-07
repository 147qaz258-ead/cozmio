//! Tool name constants and agent tool access sets.
//!
//! Adapted from Claude Code's tools.ts. Defines tool name string constants
//! and sets that control which tools are available to different agent types.
//!
//! In Cozmio, feature-flag-gated and `USER_TYPE=ant` conditional branches
//! are resolved unconditionally: `AGENT_TOOL_NAME` is always in the
//! disallowed set, and `WORKFLOW_TOOL_NAME` / `CRON_*` names are always
//! included.

use once_cell::sync::Lazy;
use std::collections::HashSet;

// =============================================================================
// Individual tool name constants
// =============================================================================

/// Task output tool name.
pub const TASK_OUTPUT_TOOL_NAME: &str = "TaskOutput";

/// Exit plan mode v2 tool name.
pub const EXIT_PLAN_MODE_V2_TOOL_NAME: &str = "ExitPlanModeV2";

/// Enter plan mode tool name.
pub const ENTER_PLAN_MODE_TOOL_NAME: &str = "EnterPlanMode";

/// Agent (subagent) tool name.
pub const AGENT_TOOL_NAME: &str = "Agent";

/// Ask user question tool name.
pub const ASK_USER_QUESTION_TOOL_NAME: &str = "AskUserQuestion";

/// Task stop tool name.
pub const TASK_STOP_TOOL_NAME: &str = "TaskStop";

/// File read tool name.
pub const FILE_READ_TOOL_NAME: &str = "FileRead";

/// Web search tool name.
pub const WEB_SEARCH_TOOL_NAME: &str = "WebSearch";

/// Todo write tool name.
pub const TODO_WRITE_TOOL_NAME: &str = "TodoWrite";

/// Grep tool name.
pub const GREP_TOOL_NAME: &str = "Grep";

/// Web fetch tool name.
pub const WEB_FETCH_TOOL_NAME: &str = "WebFetch";

/// Glob tool name.
pub const GLOB_TOOL_NAME: &str = "Glob";

/// Bash tool name.
pub const BASH_TOOL_NAME: &str = "Bash";

/// File edit tool name.
pub const FILE_EDIT_TOOL_NAME: &str = "FileEdit";

/// File write tool name.
pub const FILE_WRITE_TOOL_NAME: &str = "FileWrite";

/// Notebook edit tool name.
pub const NOTEBOOK_EDIT_TOOL_NAME: &str = "NotebookEdit";

/// Skill tool name.
pub const SKILL_TOOL_NAME: &str = "Skill";

/// Send message tool name.
pub const SEND_MESSAGE_TOOL_NAME: &str = "SendMessage";

/// Task create tool name.
pub const TASK_CREATE_TOOL_NAME: &str = "TaskCreate";

/// Task get tool name.
pub const TASK_GET_TOOL_NAME: &str = "TaskGet";

/// Task list tool name.
pub const TASK_LIST_TOOL_NAME: &str = "TaskList";

/// Task update tool name.
pub const TASK_UPDATE_TOOL_NAME: &str = "TaskUpdate";

/// Tool search tool name.
pub const TOOL_SEARCH_TOOL_NAME: &str = "ToolSearch";

/// Synthetic output tool name.
pub const SYNTHETIC_OUTPUT_TOOL_NAME: &str = "SyntheticOutput";

/// Enter worktree tool name.
pub const ENTER_WORKTREE_TOOL_NAME: &str = "EnterWorktree";

/// Exit worktree tool name.
pub const EXIT_WORKTREE_TOOL_NAME: &str = "ExitWorktree";

/// Workflow tool name.
pub const WORKFLOW_TOOL_NAME: &str = "Workflow";

/// Cron create tool name.
pub const CRON_CREATE_TOOL_NAME: &str = "CronCreate";

/// Cron delete tool name.
pub const CRON_DELETE_TOOL_NAME: &str = "CronDelete";

/// Cron list tool name.
pub const CRON_LIST_TOOL_NAME: &str = "CronList";

/// PowerShell tool name.
pub const POWERSHELL_TOOL_NAME: &str = "PowerShell";

/// Monitor tool name.
pub const MONITOR_TOOL_NAME: &str = "Monitor";

/// Design sync tool name.
pub const DESIGN_SYNC_TOOL_NAME: &str = "DesignSync";

/// Push notification tool name.
pub const PUSH_NOTIFICATION_TOOL_NAME: &str = "PushNotification";

/// Schedule wakeup tool name.
pub const SCHEDULE_WAKEUP_TOOL_NAME: &str = "ScheduleWakeup";

/// Report findings tool name.
pub const REPORT_FINDINGS_TOOL_NAME: &str = "ReportFindings";

/// Exit plan mode tool name (v1).
pub const EXIT_PLAN_MODE_TOOL_NAME: &str = "ExitPlanMode";

/// Config tool name.
pub const CONFIG_TOOL_NAME: &str = "Config";

/// Team create tool name.
pub const TEAM_CREATE_TOOL_NAME: &str = "TeamCreate";

/// Team delete tool name.
pub const TEAM_DELETE_TOOL_NAME: &str = "TeamDelete";

/// REPL tool name.
pub const REPL_TOOL_NAME: &str = "REPL";

/// Remote trigger tool name.
pub const REMOTE_TRIGGER_TOOL_NAME: &str = "RemoteTrigger";

/// List MCP resources tool name.
pub const LIST_MCP_RESOURCES_TOOL_NAME: &str = "ListMcpResourcesTool";

/// Read MCP resource tool name.
pub const READ_MCP_RESOURCE_TOOL_NAME: &str = "ReadMcpResourceTool";

/// Send user message (brief) tool name.
pub const SEND_USER_MESSAGE_TOOL_NAME: &str = "SendUserMessage";

/// LSP tool name.
pub const LSP_TOOL_NAME: &str = "LSP";

/// MCP tool name.
pub const MCP_TOOL_NAME: &str = "mcp";

/// Memory search tool name.
pub const MEMORY_SEARCH_TOOL_NAME: &str = "memory_search";

/// Get screenshot tool name.
pub const GET_SCREENSHOT_TOOL_NAME: &str = "get_screenshot";

/// Sleep tool name.
pub const SLEEP_TOOL_NAME: &str = "Sleep";

/// Agent tool name (lowercase variant used in registry).
pub const AGENT_TOOL_NAME_LC: &str = "agent";

// =============================================================================
// Registry-variant tool names (lowercase, as used in the Cozmio tool registry)
// =============================================================================

/// Read tool name (lowercase registry variant).
pub const READ_TOOL_NAME_LC: &str = "read";

/// Write tool name (lowercase registry variant).
pub const WRITE_TOOL_NAME_LC: &str = "write";

/// Edit tool name (lowercase registry variant).
pub const EDIT_TOOL_NAME_LC: &str = "edit";

/// Bash tool name (lowercase registry variant).
pub const BASH_TOOL_NAME_LC: &str = "bash";

/// Grep tool name (lowercase registry variant).
pub const GREP_TOOL_NAME_LC: &str = "grep";

/// Glob tool name (lowercase registry variant).
pub const GLOB_TOOL_NAME_LC: &str = "glob";

/// Web fetch tool name (lowercase registry variant).
pub const WEB_FETCH_TOOL_NAME_LC: &str = "web_fetch";

// =============================================================================
// Pascal-case API tool names (as used in coordinator/telemetry contexts)
// =============================================================================

/// Read tool name (PascalCase API variant, matching Anthropic tool_use name).
pub const READ_TOOL_NAME: &str = "Read";

/// Write tool name (PascalCase API variant).
pub const WRITE_TOOL_NAME: &str = "Write";

/// Edit tool name (PascalCase API variant).
pub const EDIT_TOOL_NAME: &str = "Edit";

/// All shell tool names (bash and equivalents).
pub static SHELL_TOOL_NAMES: &[&str] = &[BASH_TOOL_NAME, POWERSHELL_TOOL_NAME];

// =============================================================================
// Agent tool access sets
// =============================================================================

/// Tools blocked for all subagents.
///
/// These tools are main-thread-only and must not be used inside
/// subagent contexts:
/// - `TaskOutput` / `ExitPlanModeV2` / `EnterPlanMode` — recursion risk.
/// - `Agent` — prevents nested subagents (always blocked in Cozmio).
/// - `AskUserQuestion` — no user interaction in subagent context.
/// - `TaskStop` — requires main thread task state.
/// - `Workflow` — prevents recursive workflow execution inside subagents.
pub static ALL_AGENT_DISALLOWED_TOOLS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let disallowed: &[&str] = &[
        TASK_OUTPUT_TOOL_NAME,
        EXIT_PLAN_MODE_V2_TOOL_NAME,
        ENTER_PLAN_MODE_TOOL_NAME,
        AGENT_TOOL_NAME,
        ASK_USER_QUESTION_TOOL_NAME,
        TASK_STOP_TOOL_NAME,
        WORKFLOW_TOOL_NAME,
    ];
    disallowed.iter().copied().collect()
});

/// Tools blocked for custom agents (same as all-agent disallowed in Cozmio).
pub static CUSTOM_AGENT_DISALLOWED_TOOLS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let disallowed: &[&str] = &[
        TASK_OUTPUT_TOOL_NAME,
        EXIT_PLAN_MODE_V2_TOOL_NAME,
        ENTER_PLAN_MODE_TOOL_NAME,
        AGENT_TOOL_NAME,
        ASK_USER_QUESTION_TOOL_NAME,
        TASK_STOP_TOOL_NAME,
        WORKFLOW_TOOL_NAME,
    ];
    disallowed.iter().copied().collect()
});

/// Tools allowed for async agents.
///
/// These are read-only and file-operation tools that are safe to run
/// in an asynchronous subagent context.
pub static ASYNC_AGENT_ALLOWED_TOOLS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let allowed: &[&str] = &[
        FILE_READ_TOOL_NAME,
        WEB_SEARCH_TOOL_NAME,
        TODO_WRITE_TOOL_NAME,
        GREP_TOOL_NAME,
        WEB_FETCH_TOOL_NAME,
        GLOB_TOOL_NAME,
        BASH_TOOL_NAME,
        FILE_EDIT_TOOL_NAME,
        FILE_WRITE_TOOL_NAME,
        NOTEBOOK_EDIT_TOOL_NAME,
        SKILL_TOOL_NAME,
        SYNTHETIC_OUTPUT_TOOL_NAME,
        TOOL_SEARCH_TOOL_NAME,
        ENTER_WORKTREE_TOOL_NAME,
        EXIT_WORKTREE_TOOL_NAME,
    ];
    allowed.iter().copied().collect()
});

/// Tools allowed only for in-process teammates (not general async agents).
///
/// These are injected by the in-process runner and allowed through
/// the tool filter via an in-process teammate check.
pub static IN_PROCESS_TEAMMATE_ALLOWED_TOOLS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let allowed: &[&str] = &[
        TASK_CREATE_TOOL_NAME,
        TASK_GET_TOOL_NAME,
        TASK_LIST_TOOL_NAME,
        TASK_UPDATE_TOOL_NAME,
        SEND_MESSAGE_TOOL_NAME,
        CRON_CREATE_TOOL_NAME,
        CRON_DELETE_TOOL_NAME,
        CRON_LIST_TOOL_NAME,
    ];
    allowed.iter().copied().collect()
});

/// Tools allowed in coordinator mode — output and agent management only.
pub static COORDINATOR_MODE_ALLOWED_TOOLS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    let allowed: &[&str] = &[
        AGENT_TOOL_NAME,
        TASK_STOP_TOOL_NAME,
        SEND_MESSAGE_TOOL_NAME,
        SYNTHETIC_OUTPUT_TOOL_NAME,
    ];
    allowed.iter().copied().collect()
});

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_tool_is_disallowed() {
        assert!(ALL_AGENT_DISALLOWED_TOOLS.contains(AGENT_TOOL_NAME));
    }

    #[test]
    fn workflow_is_disallowed() {
        assert!(ALL_AGENT_DISALLOWED_TOOLS.contains(WORKFLOW_TOOL_NAME));
    }

    #[test]
    fn async_agent_has_read_tools() {
        assert!(ASYNC_AGENT_ALLOWED_TOOLS.contains(FILE_READ_TOOL_NAME));
        assert!(ASYNC_AGENT_ALLOWED_TOOLS.contains(GREP_TOOL_NAME));
        assert!(ASYNC_AGENT_ALLOWED_TOOLS.contains(GLOB_TOOL_NAME));
    }

    #[test]
    fn async_agent_lacks_agent_tool() {
        assert!(!ASYNC_AGENT_ALLOWED_TOOLS.contains(AGENT_TOOL_NAME));
    }

    #[test]
    fn in_process_teammate_has_task_tools() {
        assert!(IN_PROCESS_TEAMMATE_ALLOWED_TOOLS.contains(TASK_CREATE_TOOL_NAME));
        assert!(IN_PROCESS_TEAMMATE_ALLOWED_TOOLS.contains(SEND_MESSAGE_TOOL_NAME));
    }

    #[test]
    fn in_process_teammate_has_cron_tools() {
        assert!(IN_PROCESS_TEAMMATE_ALLOWED_TOOLS.contains(CRON_CREATE_TOOL_NAME));
        assert!(IN_PROCESS_TEAMMATE_ALLOWED_TOOLS.contains(CRON_DELETE_TOOL_NAME));
        assert!(IN_PROCESS_TEAMMATE_ALLOWED_TOOLS.contains(CRON_LIST_TOOL_NAME));
    }

    #[test]
    fn coordinator_has_agent_tool() {
        assert!(COORDINATOR_MODE_ALLOWED_TOOLS.contains(AGENT_TOOL_NAME));
    }

    #[test]
    fn coordinator_lacks_file_tools() {
        assert!(!COORDINATOR_MODE_ALLOWED_TOOLS.contains(FILE_READ_TOOL_NAME));
        assert!(!COORDINATOR_MODE_ALLOWED_TOOLS.contains(FILE_WRITE_TOOL_NAME));
    }

    #[test]
    fn disallowed_and_custom_disallowed_match() {
        assert_eq!(
            ALL_AGENT_DISALLOWED_TOOLS.len(),
            CUSTOM_AGENT_DISALLOWED_TOOLS.len()
        );
        for tool in ALL_AGENT_DISALLOWED_TOOLS.iter() {
            assert!(CUSTOM_AGENT_DISALLOWED_TOOLS.contains(tool));
        }
    }
}
