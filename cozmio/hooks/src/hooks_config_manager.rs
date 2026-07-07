//! Hooks configuration manager.
//!
//! Groups hooks by event and matcher, provides metadata for each hook event,
//! and supports sorting matchers by priority.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::hooks::hook_events::HOOK_EVENTS;
use crate::hooks::hooks_settings::{
    get_all_hooks, sort_matchers_by_priority, HookSource, IndividualHookConfig,
};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Metadata about a matcher field for a hook event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatcherMetadata {
    pub field_to_match: String,
    pub values: Vec<String>,
}

/// Metadata about a hook event.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookEventMetadata {
    pub summary: String,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matcher_metadata: Option<MatcherMetadata>,
}

// ---------------------------------------------------------------------------
// Hook event metadata
// ---------------------------------------------------------------------------

/// Get metadata for all hook events.
///
/// The `tool_names` parameter populates matcher values for tool-related events.
pub fn get_hook_event_metadata(
    tool_names: &[String],
) -> HashMap<String, HookEventMetadata> {
    let mut metadata = HashMap::new();

    metadata.insert("PreToolUse".into(), HookEventMetadata {
        summary: "Before tool execution".into(),
        description: "Input to command is JSON of tool call arguments.\nExit code 0 - stdout/stderr not shown\nExit code 2 - show stderr to model and block tool call\nOther exit codes - show stderr to user only but continue with tool call".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "tool_name".into(),
            values: tool_names.to_vec(),
        }),
    });

    metadata.insert("PostToolUse".into(), HookEventMetadata {
        summary: "After tool execution".into(),
        description: "Input to command is JSON with fields \"inputs\" (tool call arguments) and \"response\" (tool call response).\nExit code 0 - stdout shown in transcript mode\nExit code 2 - show stderr to model immediately\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "tool_name".into(),
            values: tool_names.to_vec(),
        }),
    });

    metadata.insert("PostToolUseFailure".into(), HookEventMetadata {
        summary: "After tool execution fails".into(),
        description: "Input to command is JSON with tool_name, tool_input, tool_use_id, error, error_type, is_interrupt, and is_timeout.\nExit code 0 - stdout shown in transcript mode\nExit code 2 - show stderr to model immediately\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "tool_name".into(),
            values: tool_names.to_vec(),
        }),
    });

    metadata.insert("PermissionDenied".into(), HookEventMetadata {
        summary: "After auto mode classifier denies a tool call".into(),
        description: "Input to command is JSON with tool_name, tool_input, tool_use_id, and reason.\nReturn {\"hookSpecificOutput\":{\"hookEventName\":\"PermissionDenied\",\"retry\":true}} to tell the model it may retry.\nExit code 0 - stdout shown in transcript mode\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "tool_name".into(),
            values: tool_names.to_vec(),
        }),
    });

    metadata.insert("Notification".into(), HookEventMetadata {
        summary: "When notifications are sent".into(),
        description: "Input to command is JSON with notification message and type.\nExit code 0 - stdout/stderr not shown\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "notification_type".into(),
            values: vec![
                "permission_prompt".into(),
                "idle_prompt".into(),
                "auth_success".into(),
                "elicitation_dialog".into(),
                "elicitation_complete".into(),
                "elicitation_response".into(),
            ],
        }),
    });

    metadata.insert("UserPromptSubmit".into(), HookEventMetadata {
        summary: "When the user submits a prompt".into(),
        description: "Input to command is JSON with original user prompt text.\nExit code 0 - stdout shown to Claude\nExit code 2 - block processing, erase original prompt, and show stderr to user only\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("SessionStart".into(), HookEventMetadata {
        summary: "When a new session is started".into(),
        description: "Input to command is JSON with session start source.\nExit code 0 - stdout shown to Claude\nBlocking errors are ignored\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "source".into(),
            values: vec!["startup".into(), "resume".into(), "clear".into(), "compact".into()],
        }),
    });

    metadata.insert("Stop".into(), HookEventMetadata {
        summary: "Right before Claude concludes its response".into(),
        description: "Exit code 0 - stdout/stderr not shown\nExit code 2 - show stderr to model and continue conversation\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("StopFailure".into(), HookEventMetadata {
        summary: "When the turn ends due to an API error".into(),
        description: "Fires instead of Stop when an API error ended the turn. Fire-and-forget -- hook output and exit codes are ignored.".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "error".into(),
            values: vec![
                "rate_limit".into(),
                "authentication_failed".into(),
                "billing_error".into(),
                "invalid_request".into(),
                "server_error".into(),
                "max_output_tokens".into(),
                "unknown".into(),
            ],
        }),
    });

    metadata.insert("SubagentStart".into(), HookEventMetadata {
        summary: "When a subagent is started".into(),
        description: "Input to command is JSON with agent_id and agent_type.\nExit code 0 - stdout shown to subagent\nBlocking errors are ignored\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "agent_type".into(),
            values: vec![],
        }),
    });

    metadata.insert("SubagentStop".into(), HookEventMetadata {
        summary: "Right before a subagent concludes its response".into(),
        description: "Input to command is JSON with agent_id, agent_type, and agent_transcript_path.\nExit code 0 - stdout/stderr not shown\nExit code 2 - show stderr to subagent and continue\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "agent_type".into(),
            values: vec![],
        }),
    });

    metadata.insert("PreCompact".into(), HookEventMetadata {
        summary: "Before conversation compaction".into(),
        description: "Input to command is JSON with compaction details.\nExit code 0 - stdout appended as custom compact instructions\nExit code 2 - block compaction\nOther exit codes - show stderr to user only but continue with compaction".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "trigger".into(),
            values: vec!["manual".into(), "auto".into()],
        }),
    });

    metadata.insert("PostCompact".into(), HookEventMetadata {
        summary: "After conversation compaction".into(),
        description: "Input to command is JSON with compaction details and the summary.\nExit code 0 - stdout shown to user\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "trigger".into(),
            values: vec!["manual".into(), "auto".into()],
        }),
    });

    metadata.insert("SessionEnd".into(), HookEventMetadata {
        summary: "When a session is ending".into(),
        description: "Input to command is JSON with session end reason.\nExit code 0 - command completes successfully\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "reason".into(),
            values: vec!["clear".into(), "logout".into(), "prompt_input_exit".into(), "other".into()],
        }),
    });

    metadata.insert("PermissionRequest".into(), HookEventMetadata {
        summary: "When a permission dialog is displayed".into(),
        description: "Input to command is JSON with tool_name, tool_input, and tool_use_id.\nOutput JSON with hookSpecificOutput containing decision to allow or deny.\nExit code 0 - use hook decision if provided\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "tool_name".into(),
            values: tool_names.to_vec(),
        }),
    });

    metadata.insert("Setup".into(), HookEventMetadata {
        summary: "Repo setup hooks for init and maintenance".into(),
        description: "Input to command is JSON with trigger (init or maintenance).\nExit code 0 - stdout shown to Claude\nBlocking errors are ignored\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "trigger".into(),
            values: vec!["init".into(), "maintenance".into()],
        }),
    });

    metadata.insert("TeammateIdle".into(), HookEventMetadata {
        summary: "When a teammate is about to go idle".into(),
        description: "Input to command is JSON with teammate_name and team_name.\nExit code 0 - stdout/stderr not shown\nExit code 2 - show stderr to teammate and prevent idle\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("TaskCreated".into(), HookEventMetadata {
        summary: "When a task is being created".into(),
        description: "Input to command is JSON with task_id, task_subject, task_description, teammate_name, and team_name.\nExit code 0 - stdout/stderr not shown\nExit code 2 - show stderr to model and prevent task creation\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("TaskCompleted".into(), HookEventMetadata {
        summary: "When a task is being marked as completed".into(),
        description: "Input to command is JSON with task_id, task_subject, task_description, teammate_name, and team_name.\nExit code 0 - stdout/stderr not shown\nExit code 2 - show stderr to model and prevent task completion\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("Elicitation".into(), HookEventMetadata {
        summary: "When an MCP server requests user input".into(),
        description: "Input to command is JSON with mcp_server_name, message, and requested_schema.\nOutput JSON with hookSpecificOutput containing action (accept/decline/cancel) and optional content.\nExit code 0 - use hook response if provided\nExit code 2 - deny the elicitation\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "mcp_server_name".into(),
            values: vec![],
        }),
    });

    metadata.insert("ElicitationResult".into(), HookEventMetadata {
        summary: "After a user responds to an MCP elicitation".into(),
        description: "Input to command is JSON with mcp_server_name, action, content, mode, and elicitation_id.\nOutput JSON with hookSpecificOutput containing optional action and content to override.\nExit code 0 - use hook response if provided\nExit code 2 - block the response\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "mcp_server_name".into(),
            values: vec![],
        }),
    });

    metadata.insert("ConfigChange".into(), HookEventMetadata {
        summary: "When configuration files change during a session".into(),
        description: "Input to command is JSON with source and file_path.\nExit code 0 - allow the change\nExit code 2 - block the change\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "source".into(),
            values: vec![
                "user_settings".into(),
                "project_settings".into(),
                "local_settings".into(),
                "policy_settings".into(),
                "skills".into(),
            ],
        }),
    });

    metadata.insert("InstructionsLoaded".into(), HookEventMetadata {
        summary: "When an instruction file is loaded".into(),
        description: "Input to command is JSON with file_path, memory_type, load_reason, globs, trigger_file_path, and parent_file_path.\nExit code 0 - command completes successfully\nOther exit codes - show stderr to user only\nThis hook is observability-only and does not support blocking.".into(),
        matcher_metadata: Some(MatcherMetadata {
            field_to_match: "load_reason".into(),
            values: vec![
                "session_start".into(),
                "nested_traversal".into(),
                "path_glob_match".into(),
                "include".into(),
                "compact".into(),
            ],
        }),
    });

    metadata.insert("WorktreeCreate".into(), HookEventMetadata {
        summary: "Create an isolated worktree".into(),
        description: "Input to command is JSON with name.\nStdout should contain the absolute path to the created worktree directory.\nExit code 0 - worktree created successfully\nOther exit codes - worktree creation failed".into(),
        matcher_metadata: None,
    });

    metadata.insert("WorktreeRemove".into(), HookEventMetadata {
        summary: "Remove a previously created worktree".into(),
        description: "Input to command is JSON with worktree_path.\nExit code 0 - worktree removed successfully\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("CwdChanged".into(), HookEventMetadata {
        summary: "After the working directory changes".into(),
        description: "Input to command is JSON with old_cwd and new_cwd.\nCLAUDE_ENV_FILE is set -- write bash exports there to apply env to subsequent BashTool commands.\nHook output can include hookSpecificOutput.watchPaths to register with the FileChanged watcher.\nExit code 0 - command completes successfully\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata.insert("FileChanged".into(), HookEventMetadata {
        summary: "When a watched file changes".into(),
        description: "Input to command is JSON with file_path and event.\nCLAUDE_ENV_FILE is set -- write bash exports there to apply env to subsequent BashTool commands.\nThe matcher field specifies filenames to watch.\nHook output can include hookSpecificOutput.watchPaths to dynamically update the watch list.\nExit code 0 - command completes successfully\nOther exit codes - show stderr to user only".into(),
        matcher_metadata: None,
    });

    metadata
}

// ---------------------------------------------------------------------------
// Grouping and sorting
// ---------------------------------------------------------------------------

/// Group hooks by event and matcher.
pub fn group_hooks_by_event_and_matcher(
    all_hooks: &[IndividualHookConfig],
    tool_names: &[String],
) -> HashMap<String, HashMap<String, Vec<IndividualHookConfig>>> {
    let mut grouped: HashMap<String, HashMap<String, Vec<IndividualHookConfig>>> = HashMap::new();

    // Initialize all events with empty maps.
    for event in HOOK_EVENTS {
        grouped.insert(event.to_owned(), HashMap::new());
    }

    let metadata = get_hook_event_metadata(tool_names);

    for hook in all_hooks {
        if let Some(event_group) = grouped.get_mut(&hook.event) {
            let matcher_key = metadata
                .get(&hook.event)
                .and_then(|m| m.matcher_metadata.as_ref())
                .map(|_| hook.matcher.as_deref().unwrap_or(""))
                .unwrap_or("");

            event_group
                .entry(matcher_key.to_owned())
                .or_insert_with(Vec::new)
                .push(hook.clone());
        }
    }

    grouped
}

/// Get sorted matchers for a specific event.
pub fn get_sorted_matchers_for_event(
    hooks_by_event_and_matcher: &HashMap<String, HashMap<String, Vec<IndividualHookConfig>>>,
    event: &str,
) -> Vec<String> {
    let matchers: Vec<String> = hooks_by_event_and_matcher
        .get(event)
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    sort_matchers_by_priority(&matchers, hooks_by_event_and_matcher, event)
}

/// Get hooks for a specific event and matcher.
pub fn get_hooks_for_matcher(
    hooks_by_event_and_matcher: &HashMap<String, HashMap<String, Vec<IndividualHookConfig>>>,
    event: &str,
    matcher: Option<&str>,
) -> Vec<IndividualHookConfig> {
    let matcher_key = matcher.unwrap_or("");
    hooks_by_event_and_matcher
        .get(event)
        .and_then(|m| m.get(matcher_key))
        .cloned()
        .unwrap_or_default()
}

/// Get metadata for a specific event's matcher.
pub fn get_matcher_metadata(
    event: &str,
    tool_names: &[String],
) -> Option<MatcherMetadata> {
    get_hook_event_metadata(tool_names)
        .get(event)
        .and_then(|m| m.matcher_metadata.clone())
}
