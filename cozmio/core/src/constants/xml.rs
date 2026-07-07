//! XML tag constants for structured model output.
//!
//! Adapted from Claude Code's xml.ts. Defines tag names used throughout
//! the system for marking up messages, terminal I/O, task notifications,
//! inter-agent communication, and fork directives.

// =============================================================================
// Command metadata tags
// =============================================================================

/// Tag for command name in structured messages.
pub const COMMAND_NAME_TAG: &str = "command-name";

/// Tag for command message body.
pub const COMMAND_MESSAGE_TAG: &str = "command-message";

/// Tag for command arguments.
pub const COMMAND_ARGS_TAG: &str = "command-args";

// =============================================================================
// Terminal I/O tags
// =============================================================================

/// Tag wrapping bash command input.
pub const BASH_INPUT_TAG: &str = "bash-input";

/// Tag wrapping bash standard output.
pub const BASH_STDOUT_TAG: &str = "bash-stdout";

/// Tag wrapping bash standard error.
pub const BASH_STDERR_TAG: &str = "bash-stderr";

/// Tag wrapping local command standard output.
pub const LOCAL_COMMAND_STDOUT_TAG: &str = "local-command-stdout";

/// Tag wrapping local command standard error.
pub const LOCAL_COMMAND_STDERR_TAG: &str = "local-command-stderr";

/// Tag wrapping local command caveat notice.
pub const LOCAL_COMMAND_CAVEAT_TAG: &str = "local-command-caveat";

/// All terminal-related tags that indicate a message is terminal output,
/// not a user prompt.
pub static TERMINAL_OUTPUT_TAGS: &[&str] = &[
    BASH_INPUT_TAG,
    BASH_STDOUT_TAG,
    BASH_STDERR_TAG,
    LOCAL_COMMAND_STDOUT_TAG,
    LOCAL_COMMAND_STDERR_TAG,
    LOCAL_COMMAND_CAVEAT_TAG,
];

// =============================================================================
// Tick tag
// =============================================================================

/// Tick marker tag.
pub const TICK_TAG: &str = "tick";

// =============================================================================
// Task notification tags
// =============================================================================

/// Tag wrapping a task notification block.
pub const TASK_NOTIFICATION_TAG: &str = "task-notification";

/// Tag for task identifier within a notification.
pub const TASK_ID_TAG: &str = "task-id";

/// Tag for tool-use identifier within a notification.
pub const TOOL_USE_ID_TAG: &str = "tool-use-id";

/// Tag for task type within a notification.
pub const TASK_TYPE_TAG: &str = "task-type";

/// Tag for output file path within a notification.
pub const OUTPUT_FILE_TAG: &str = "output-file";

/// Tag for task status within a notification.
pub const STATUS_TAG: &str = "status";

/// Tag for task summary within a notification.
pub const SUMMARY_TAG: &str = "summary";

/// Tag for task reason within a notification.
pub const REASON_TAG: &str = "reason";

/// Tag for worktree indicator within a notification.
pub const WORKTREE_TAG: &str = "worktree";

/// Tag for worktree path within a notification.
pub const WORKTREE_PATH_TAG: &str = "worktreePath";

/// Tag for worktree branch within a notification.
pub const WORKTREE_BRANCH_TAG: &str = "worktreeBranch";

// =============================================================================
// Ultraplan tag
// =============================================================================

/// Tag for ultraplan mode (remote parallel planning sessions).
pub const ULTRAPLAN_TAG: &str = "ultraplan";

// =============================================================================
// Remote review tags
// =============================================================================

/// Tag for remote review results (teleported review session output).
pub const REMOTE_REVIEW_TAG: &str = "remote-review";

/// Tag for remote review progress heartbeat.
pub const REMOTE_REVIEW_PROGRESS_TAG: &str = "remote-review-progress";

// =============================================================================
// Inter-agent messaging tags
// =============================================================================

/// Tag for teammate messages (swarm inter-agent communication).
pub const TEAMMATE_MESSAGE_TAG: &str = "teammate-message";

/// Tag for external channel messages.
pub const CHANNEL_MESSAGE_TAG: &str = "channel-message";

/// Tag for channel identifier.
pub const CHANNEL_TAG: &str = "channel";

/// Tag for cross-session UDS messages (another session's inbox).
pub const CROSS_SESSION_MESSAGE_TAG: &str = "cross-session-message";

// =============================================================================
// Fork tags
// =============================================================================

/// Tag wrapping the boilerplate in a fork child's first message.
/// Lets the transcript renderer collapse the boilerplate and show only
/// the directive.
pub const FORK_BOILERPLATE_TAG: &str = "fork-boilerplate";

/// Prefix before the directive text, stripped by the renderer.
/// Keep in sync across build_child_message (generates) and
/// UserForkBoilerplateMessage (parses).
pub const FORK_DIRECTIVE_PREFIX: &str = "Your directive: ";

// =============================================================================
// Protocol-level tags (finish reasons, chunk kinds, event kinds)
// =============================================================================

/// Finish reason: model wants to call a tool.
pub const TAG_TOOL_USE: &str = "tool_use";

/// Finish reason: model completed its turn.
pub const TAG_END_TURN: &str = "end_turn";

/// Finish reason: model stopped (standard completion).
pub const TAG_STOP: &str = "stop";

/// Chunk kind: thinking/reasoning content.
pub const TAG_THINKING: &str = "thinking";

/// Chunk kind: regular content.
pub const TAG_CONTENT: &str = "content";

/// Progress event kind: tool result delivered.
pub const TAG_TOOL_RESULT: &str = "tool_result";

/// Progress event kind: tool call started.
pub const TAG_TOOL_CALL: &str = "tool_call";

/// Progress event kind: model step started.
pub const TAG_STEP_START: &str = "step_start";

/// Progress event kind: model step ended.
pub const TAG_MODEL_STEP_END: &str = "model_step_end";

/// Progress event kind: model chunk.
pub const TAG_MODEL_CHUNK: &str = "model_chunk";

/// Progress event kind: raw chunks batch.
pub const TAG_RAW_CHUNKS: &str = "raw_chunks";

/// Progress event kind: error.
pub const TAG_ERROR: &str = "error";

// =============================================================================
// Chat message role strings
// =============================================================================

/// Chat message role: system.
pub const ROLE_SYSTEM: &str = "system";

/// Chat message role: user.
pub const ROLE_USER: &str = "user";

/// Chat message role: assistant.
pub const ROLE_ASSISTANT: &str = "assistant";

// =============================================================================
// Common argument patterns
// =============================================================================

/// Common argument patterns for slash commands that request help.
pub static COMMON_HELP_ARGS: &[&str] = &["help", "-h", "--help"];

/// Common argument patterns for slash commands that request current state/info.
pub static COMMON_INFO_ARGS: &[&str] = &[
    "list", "show", "display", "current", "view", "get", "check", "describe", "print", "version",
    "about", "status", "?",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_output_tags_are_comprehensive() {
        assert_eq!(TERMINAL_OUTPUT_TAGS.len(), 6);
        assert!(TERMINAL_OUTPUT_TAGS.contains(&BASH_INPUT_TAG));
        assert!(TERMINAL_OUTPUT_TAGS.contains(&BASH_STDOUT_TAG));
        assert!(TERMINAL_OUTPUT_TAGS.contains(&BASH_STDERR_TAG));
        assert!(TERMINAL_OUTPUT_TAGS.contains(&LOCAL_COMMAND_STDOUT_TAG));
        assert!(TERMINAL_OUTPUT_TAGS.contains(&LOCAL_COMMAND_STDERR_TAG));
        assert!(TERMINAL_OUTPUT_TAGS.contains(&LOCAL_COMMAND_CAVEAT_TAG));
    }

    #[test]
    fn fork_directive_prefix_is_documented() {
        assert!(!FORK_DIRECTIVE_PREFIX.is_empty());
        assert!(FORK_DIRECTIVE_PREFIX.ends_with(": "));
    }

    #[test]
    fn common_help_args_includes_standard_flags() {
        assert!(COMMON_HELP_ARGS.contains(&"-h"));
        assert!(COMMON_HELP_ARGS.contains(&"--help"));
    }

    #[test]
    fn common_info_args_includes_query_verbs() {
        assert!(COMMON_INFO_ARGS.contains(&"list"));
        assert!(COMMON_INFO_ARGS.contains(&"get"));
        assert!(COMMON_INFO_ARGS.contains(&"status"));
    }

    #[test]
    fn all_tag_constants_are_non_empty() {
        macro_rules! assert_non_empty {
            ($($name:expr),* $(,)?) => {
                $(
                    assert!(!$name.is_empty(), "tag constant should not be empty");
                )*
            };
        }
        assert_non_empty!(
            COMMAND_NAME_TAG,
            COMMAND_MESSAGE_TAG,
            COMMAND_ARGS_TAG,
            BASH_INPUT_TAG,
            BASH_STDOUT_TAG,
            BASH_STDERR_TAG,
            LOCAL_COMMAND_STDOUT_TAG,
            LOCAL_COMMAND_STDERR_TAG,
            LOCAL_COMMAND_CAVEAT_TAG,
            TICK_TAG,
            TASK_NOTIFICATION_TAG,
            TASK_ID_TAG,
            TOOL_USE_ID_TAG,
            TASK_TYPE_TAG,
            OUTPUT_FILE_TAG,
            STATUS_TAG,
            SUMMARY_TAG,
            REASON_TAG,
            WORKTREE_TAG,
            WORKTREE_PATH_TAG,
            WORKTREE_BRANCH_TAG,
            ULTRAPLAN_TAG,
            REMOTE_REVIEW_TAG,
            REMOTE_REVIEW_PROGRESS_TAG,
            TEAMMATE_MESSAGE_TAG,
            CHANNEL_MESSAGE_TAG,
            CHANNEL_TAG,
            CROSS_SESSION_MESSAGE_TAG,
            FORK_BOILERPLATE_TAG,
        );
    }
}
