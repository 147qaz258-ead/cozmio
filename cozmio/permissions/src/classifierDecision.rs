//! ML classifier decision types and the auto-mode allowlist.
//!
//! Defines which tools are safe to auto-allow in auto/yolo mode (no
//! classifier call needed) and provides the `is_auto_mode_allowlisted_tool`
//! predicate used by the permission system.

use std::collections::HashSet;
use std::sync::LazyLock;

// ---------------------------------------------------------------------------
// Tool name constants
// ---------------------------------------------------------------------------

const FILE_READ_TOOL_NAME: &str = "Read";
const GREP_TOOL_NAME: &str = "Grep";
const GLOB_TOOL_NAME: &str = "Glob";
const LSP_TOOL_NAME: &str = "LSP";
const TOOL_SEARCH_TOOL_NAME: &str = "ToolSearch";
const LIST_MCP_RESOURCES_TOOL_NAME: &str = "ListMcpResources";
const READ_MCP_RESOURCE_TOOL_NAME: &str = "ReadMcpResourceTool";
const TODO_WRITE_TOOL_NAME: &str = "TodoWrite";
const TASK_CREATE_TOOL_NAME: &str = "TaskCreate";
const TASK_GET_TOOL_NAME: &str = "TaskGet";
const TASK_UPDATE_TOOL_NAME: &str = "TaskUpdate";
const TASK_LIST_TOOL_NAME: &str = "TaskList";
const TASK_STOP_TOOL_NAME: &str = "TaskStop";
const TASK_OUTPUT_TOOL_NAME: &str = "TaskOutput";
const ASK_USER_QUESTION_TOOL_NAME: &str = "AskUserQuestion";
const ENTER_PLAN_MODE_TOOL_NAME: &str = "EnterPlanMode";
const EXIT_PLAN_MODE_TOOL_NAME: &str = "ExitPlanMode";
const TEAM_CREATE_TOOL_NAME: &str = "TeamCreate";
const TEAM_DELETE_TOOL_NAME: &str = "TeamDelete";
const SEND_MESSAGE_TOOL_NAME: &str = "SendMessage";
const SLEEP_TOOL_NAME: &str = "Sleep";
const YOLO_CLASSIFIER_TOOL_NAME: &str = "classify_result";

// Ant-only tools — included when the `ant` feature is enabled.
#[cfg(feature = "ant")]
const TERMINAL_CAPTURE_TOOL_NAME: &str = "TerminalCapture";
#[cfg(feature = "ant")]
const OVERFLOW_TEST_TOOL_NAME: &str = "OverflowTest";
#[cfg(feature = "ant")]
const VERIFY_PLAN_EXECUTION_TOOL_NAME: &str = "VerifyPlanExecution";
#[cfg(feature = "ant")]
const WORKFLOW_TOOL_NAME: &str = "Workflow";

// ---------------------------------------------------------------------------
// Safe allowlist
// ---------------------------------------------------------------------------

/// Tools that are safe and don't need any classifier checking.
/// Used by the auto mode classifier to skip unnecessary API calls.
/// Does NOT include write/edit tools — those are handled by the
/// acceptEdits fast path (allowed in CWD, classified outside CWD).
static SAFE_YOLO_ALLOWLISTED_TOOLS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    let mut set = HashSet::new();

    // Read-only file operations
    set.insert(FILE_READ_TOOL_NAME);
    // Search / read-only
    set.insert(GREP_TOOL_NAME);
    set.insert(GLOB_TOOL_NAME);
    set.insert(LSP_TOOL_NAME);
    set.insert(TOOL_SEARCH_TOOL_NAME);
    set.insert(LIST_MCP_RESOURCES_TOOL_NAME);
    set.insert(READ_MCP_RESOURCE_TOOL_NAME);
    // Task management (metadata only)
    set.insert(TODO_WRITE_TOOL_NAME);
    set.insert(TASK_CREATE_TOOL_NAME);
    set.insert(TASK_GET_TOOL_NAME);
    set.insert(TASK_UPDATE_TOOL_NAME);
    set.insert(TASK_LIST_TOOL_NAME);
    set.insert(TASK_STOP_TOOL_NAME);
    set.insert(TASK_OUTPUT_TOOL_NAME);
    // Plan mode / UI
    set.insert(ASK_USER_QUESTION_TOOL_NAME);
    set.insert(ENTER_PLAN_MODE_TOOL_NAME);
    set.insert(EXIT_PLAN_MODE_TOOL_NAME);
    // Swarm coordination (internal mailbox/team state only — teammates have
    // their own permission checks, so no actual security bypass).
    set.insert(TEAM_CREATE_TOOL_NAME);
    // Agent cleanup
    set.insert(TEAM_DELETE_TOOL_NAME);
    set.insert(SEND_MESSAGE_TOOL_NAME);
    // Misc safe
    set.insert(SLEEP_TOOL_NAME);
    // Internal classifier tool
    set.insert(YOLO_CLASSIFIER_TOOL_NAME);

    // Ant-only safe tools
    #[cfg(feature = "ant")]
    {
        set.insert(TERMINAL_CAPTURE_TOOL_NAME);
        set.insert(OVERFLOW_TEST_TOOL_NAME);
        set.insert(VERIFY_PLAN_EXECUTION_TOOL_NAME);
        set.insert(WORKFLOW_TOOL_NAME);
    }

    set
});

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Returns true if the tool is on the auto-mode safe allowlist and does not
/// need classifier checking.
pub fn is_auto_mode_allowlisted_tool(tool_name: &str) -> bool {
    SAFE_YOLO_ALLOWLISTED_TOOLS.contains(tool_name)
}

// ---------------------------------------------------------------------------
// Classifier decision type
// ---------------------------------------------------------------------------

/// Result from the ML classifier for a single tool action.
#[derive(Debug, Clone)]
pub struct ClassifierDecision {
    /// Whether the classifier recommends blocking the action.
    pub should_block: bool,
    /// Human-readable reason for the decision.
    pub reason: String,
    /// The model used for classification.
    pub model: String,
    /// Whether the classifier was unavailable (error/timeout).
    pub unavailable: bool,
    /// Whether the transcript was too long for the context window.
    pub transcript_too_long: bool,
}

impl Default for ClassifierDecision {
    fn default() -> Self {
        Self {
            should_block: false,
            reason: String::new(),
            model: String::new(),
            unavailable: false,
            transcript_too_long: false,
        }
    }
}

/// Usage statistics from the classifier API call.
#[derive(Debug, Clone, Default)]
pub struct ClassifierUsage {
    pub input_tokens: u32,
    pub output_tokens: u32,
    pub cache_read_input_tokens: u32,
    pub cache_creation_input_tokens: u32,
}

/// Full result from the YOLO classifier including usage and timing.
#[derive(Debug, Clone, Default)]
pub struct YoloClassifierResult {
    /// Whether the action should be blocked.
    pub should_block: bool,
    /// Reason for the decision.
    pub reason: String,
    /// Model used.
    pub model: String,
    /// Whether the classifier was unavailable.
    pub unavailable: bool,
    /// Whether the transcript was too long.
    pub transcript_too_long: bool,
    /// Usage stats.
    pub usage: Option<ClassifierUsage>,
    /// Duration in milliseconds.
    pub duration_ms: Option<u64>,
    /// Prompt lengths breakdown.
    pub prompt_lengths: Option<PromptLengths>,
    /// Which stage produced this result.
    pub stage: Option<ClassifierStage>,
    /// Stage 1 usage (when 2-stage classifier is used).
    pub stage1_usage: Option<ClassifierUsage>,
    /// Stage 1 duration in ms.
    pub stage1_duration_ms: Option<u64>,
    /// Stage 1 request ID.
    pub stage1_request_id: Option<String>,
    /// Stage 1 message ID.
    pub stage1_msg_id: Option<String>,
    /// Stage 2 usage (when 2-stage classifier is used).
    pub stage2_usage: Option<ClassifierUsage>,
    /// Stage 2 duration in ms.
    pub stage2_duration_ms: Option<u64>,
    /// Stage 2 request ID.
    pub stage2_request_id: Option<String>,
    /// Stage 2 message ID.
    pub stage2_msg_id: Option<String>,
    /// Classifier thinking content.
    pub thinking: Option<String>,
    /// Path to error dump file (if written).
    pub error_dump_path: Option<String>,
}

/// Prompt length breakdown for telemetry.
#[derive(Debug, Clone, Default)]
pub struct PromptLengths {
    pub system_prompt: usize,
    pub tool_calls: usize,
    pub user_prompts: usize,
}

/// Which classifier stage produced the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClassifierStage {
    /// Fast stage (stage 1).
    Fast,
    /// Thinking stage (stage 2).
    Thinking,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_read_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("Read"));
    }

    #[test]
    fn test_grep_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("Grep"));
    }

    #[test]
    fn test_glob_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("Glob"));
    }

    #[test]
    fn test_lsp_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("LSP"));
    }

    #[test]
    fn test_tool_search_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("ToolSearch"));
    }

    #[test]
    fn test_list_mcp_resources_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("ListMcpResources"));
    }

    #[test]
    fn test_read_mcp_resource_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("ReadMcpResourceTool"));
    }

    #[test]
    fn test_todo_write_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("TodoWrite"));
    }

    #[test]
    fn test_task_tools_are_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("TaskCreate"));
        assert!(is_auto_mode_allowlisted_tool("TaskGet"));
        assert!(is_auto_mode_allowlisted_tool("TaskUpdate"));
        assert!(is_auto_mode_allowlisted_tool("TaskList"));
        assert!(is_auto_mode_allowlisted_tool("TaskStop"));
        assert!(is_auto_mode_allowlisted_tool("TaskOutput"));
    }

    #[test]
    fn test_plan_mode_tools_are_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("AskUserQuestion"));
        assert!(is_auto_mode_allowlisted_tool("EnterPlanMode"));
        assert!(is_auto_mode_allowlisted_tool("ExitPlanMode"));
    }

    #[test]
    fn test_team_tools_are_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("TeamCreate"));
        assert!(is_auto_mode_allowlisted_tool("TeamDelete"));
    }

    #[test]
    fn test_send_message_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("SendMessage"));
    }

    #[test]
    fn test_sleep_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("Sleep"));
    }

    #[test]
    fn test_classifier_tool_is_allowlisted() {
        assert!(is_auto_mode_allowlisted_tool("classify_result"));
    }

    #[test]
    fn test_write_tools_not_allowlisted() {
        assert!(!is_auto_mode_allowlisted_tool("Write"));
        assert!(!is_auto_mode_allowlisted_tool("Edit"));
        assert!(!is_auto_mode_allowlisted_tool("MultiEdit"));
    }

    #[test]
    fn test_bash_not_allowlisted() {
        assert!(!is_auto_mode_allowlisted_tool("Bash"));
    }

    #[test]
    fn test_unknown_tool_not_allowlisted() {
        assert!(!is_auto_mode_allowlisted_tool("SomeRandomTool"));
    }

    #[test]
    fn test_classifier_decision_default() {
        let decision = ClassifierDecision::default();
        assert!(!decision.should_block);
        assert!(decision.reason.is_empty());
        assert!(decision.model.is_empty());
        assert!(!decision.unavailable);
        assert!(!decision.transcript_too_long);
    }

    #[test]
    fn test_yolo_classifier_result_default() {
        let result = YoloClassifierResult::default();
        assert!(!result.should_block);
        assert!(result.reason.is_empty());
        assert!(!result.unavailable);
        assert!(!result.transcript_too_long);
        assert!(result.usage.is_none());
        assert!(result.duration_ms.is_none());
    }
}
