//! Stop hooks: executed when the agent turn ends.
//!
//! Stop hooks run after each agent turn completes (either normally or due
//! to an error). They handle background bookkeeping (prompt suggestion,
//! memory extraction, auto-dream), execute user-defined stop hooks from
//! settings, and run TeammateIdle / TaskCompleted hooks for teammate
//! agents.
//!
//! Translated from `query/stopHooks.ts`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// CancellationToken (cooperative async cancellation)
// ---------------------------------------------------------------------------

/// Cooperative cancellation token using `Arc<AtomicBool>`.
///
/// Shared between the caller (who can cancel) and the async operation
/// (which polls `is_cancelled()`). Cheaper than tokio's CancellationToken
/// and works without the `tokio-util` dependency.
#[derive(Clone, Default)]
pub struct CancellationToken {
    cancelled: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Create a new, un-cancelled token.
    pub fn new() -> Self {
        Self {
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Signal cancellation.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Check whether cancellation has been requested.
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

impl std::fmt::Debug for CancellationToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CancellationToken")
            .field("cancelled", &self.is_cancelled())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Query source
// ---------------------------------------------------------------------------

/// Identifies the origin of a query for hook routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuerySource {
    ReplMainThread,
    Sdk,
    Subagent,
    SideQuestion,
    PromptSuggestion,
    AutoDream,
    ExtractMemories,
}

impl QuerySource {
    /// Whether this query source represents the main interactive session.
    pub fn is_main_thread(&self) -> bool {
        matches!(self, Self::ReplMainThread | Self::Sdk)
    }
}

impl std::fmt::Display for QuerySource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ReplMainThread => write!(f, "repl_main_thread"),
            Self::Sdk => write!(f, "sdk"),
            Self::Subagent => write!(f, "subagent"),
            Self::SideQuestion => write!(f, "side_question"),
            Self::PromptSuggestion => write!(f, "prompt_suggestion"),
            Self::AutoDream => write!(f, "auto_dream"),
            Self::ExtractMemories => write!(f, "extract_memories"),
        }
    }
}

// ---------------------------------------------------------------------------
// Permission mode (local copy — the permissions module is not yet declared
// in lib.rs, so we duplicate the enum here for self-contained compilation)
// ---------------------------------------------------------------------------

/// Permission modes controlling tool access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Ask for dangerous operations.
    Default,
    /// Plan mode: read-only + plan approval.
    Plan,
    /// Auto-accept file edits, still ask for shell.
    AcceptEdits,
    /// No prompts (requires --dangerously-skip-permissions).
    BypassPermissions,
    /// Auto-accept everything.
    DontAsk,
    /// ML classifier decides.
    Auto,
    /// Sub-agents bubble permission prompts up to parent.
    Bubble,
}

// ---------------------------------------------------------------------------
// ReplHookContext (local copy — the hooks module is not yet declared
// in lib.rs, so we duplicate here for self-contained compilation)
// ---------------------------------------------------------------------------

/// Generic context for REPL hooks (both post-sampling and stop hooks).
#[derive(Debug, Clone)]
pub struct ReplHookContext {
    /// Full message history including assistant responses.
    pub messages: Vec<serde_json::Value>,
    /// System prompt text.
    pub system_prompt: String,
    /// User-provided context key-value pairs.
    pub user_context: std::collections::HashMap<String, String>,
    /// System-provided context key-value pairs.
    pub system_context: std::collections::HashMap<String, String>,
    /// Query source identifier (e.g. "repl_main_thread").
    pub query_source: Option<String>,
}

// ---------------------------------------------------------------------------
// Tool-use context
// ---------------------------------------------------------------------------

/// Context provided to tool execution and hook resolution.
///
/// Carries the agent identity, permission state, cancellation, and
/// notification channel. Runtime fields (abort flag, callbacks) are
/// `Option`-wrapped because they are not serialized.
#[derive(Clone)]
pub struct ToolUseContext {
    /// Agent ID if this is a subagent, `None` for the main session.
    pub agent_id: Option<String>,
    /// Agent type (e.g. "worker", "general").
    pub agent_type: Option<String>,
    /// Cancellation token for the current query.
    pub cancel_token: CancellationToken,
    /// Current permission mode.
    pub permission_mode: PermissionMode,
    /// Query tracking info (chain ID + depth).
    pub query_tracking: Option<QueryTracking>,
    /// Optional notification callback.
    pub add_notification: Option<Arc<dyn Fn(NotificationRequest) + Send + Sync>>,
    /// Callback to append a system message.
    pub append_system_message: Option<Arc<dyn Fn(String) + Send + Sync>>,
    /// Callback to retrieve app state.
    pub get_app_state: Option<Arc<dyn Fn() -> AppStateSnapshot + Send + Sync>>,
}

/// Snapshot of the app state relevant to hook execution.
#[derive(Debug, Clone)]
pub struct AppStateSnapshot {
    /// Current tool-permission context mode.
    pub permission_mode: PermissionMode,
}

/// Query tracking metadata.
#[derive(Debug, Clone)]
pub struct QueryTracking {
    /// Chain ID for correlating related queries.
    pub chain_id: String,
    /// Depth in the query chain (0 = root).
    pub depth: u32,
}

/// A notification request from a hook.
#[derive(Debug, Clone)]
pub struct NotificationRequest {
    /// Unique key for deduplication.
    pub key: String,
    /// Notification text.
    pub text: String,
    /// Priority level.
    pub priority: NotificationPriority,
}

/// Priority for notifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationPriority {
    Low,
    Normal,
    Immediate,
}

// ---------------------------------------------------------------------------
// Hook progress and result types
// ---------------------------------------------------------------------------

/// Progress data emitted during hook execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookProgress {
    /// The shell command being executed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Prompt text fed to the hook.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prompt_text: Option<String>,
}

/// Information about a single executed hook, collected for the summary.
#[derive(Debug, Clone, Default)]
pub struct StopHookInfo {
    /// Shell command that was run.
    pub command: String,
    /// Prompt text, if any.
    pub prompt_text: Option<String>,
    /// Duration of the hook execution in milliseconds.
    pub duration_ms: Option<u64>,
}

/// A blocking error from a stop hook.
#[derive(Debug, Clone)]
pub struct BlockingError {
    /// The raw error string from the hook.
    pub blocking_error: String,
}

/// Result yielded by the stop-hook generator at each step.
#[derive(Debug)]
pub struct HookStepResult {
    /// A message to emit into the stream, if any.
    pub message: Option<HookStreamMessage>,
    /// A blocking error, if the hook denies the turn.
    pub blocking_error: Option<BlockingError>,
    /// Whether the hook requested that continuation be prevented.
    pub prevent_continuation: bool,
    /// Human-readable reason for preventing continuation.
    pub stop_reason: Option<String>,
}

/// Messages yielded by the stop-hook pipeline.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HookStreamMessage {
    /// Progress indicator for a running hook.
    Progress {
        tool_use_id: String,
        #[serde(flatten)]
        data: HookProgress,
    },
    /// An attachment carrying hook output.
    Attachment(HookAttachment),
    /// A user-visible message.
    UserMessage { content: String, is_meta: bool },
    /// A system message (not model-visible).
    SystemMessage { content: String, level: String },
}

/// Attachment produced by a hook (error output, success, stopped-continuation).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum HookAttachment {
    /// Hook succeeded and produced output.
    HookSuccess {
        #[serde(skip_serializing_if = "Option::is_none")]
        stdout: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        stderr: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        command: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        duration_ms: Option<u64>,
        hook_event: String,
    },
    /// Hook exited with a non-zero code but was non-blocking.
    HookNonBlockingError {
        #[serde(skip_serializing_if = "Option::is_none")]
        stderr: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        exit_code: Option<i32>,
        hook_event: String,
    },
    /// Hook errored during execution (timeout, signal, etc.).
    HookErrorDuringExecution { content: String, hook_event: String },
    /// A hook prevented continuation of the agent turn.
    HookStoppedContinuation {
        message: String,
        hook_name: String,
        tool_use_id: String,
        hook_event: String,
    },
}

// ---------------------------------------------------------------------------
// Aggregate result
// ---------------------------------------------------------------------------

/// Final result from the stop-hook pipeline.
#[derive(Debug)]
pub struct StopHookResult {
    /// Blocking errors from hooks (prevents the model from continuing).
    pub blocking_errors: Vec<HookStreamMessage>,
    /// Whether a hook requested that continuation be prevented.
    pub prevent_continuation: bool,
}

// ---------------------------------------------------------------------------
// Stop hook config
// ---------------------------------------------------------------------------

/// Stop hook configuration read from settings.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StopHookConfig {
    /// Commands to run on normal stop.
    #[serde(default)]
    pub on_stop: Vec<String>,
    /// Commands to run on error stop.
    #[serde(default)]
    pub on_stop_failure: Vec<String>,
}

// ---------------------------------------------------------------------------
// Hook executor (simplified)
// ---------------------------------------------------------------------------

/// Execute all configured stop hooks and return their results as a stream.
///
/// In the full implementation this spawns shell commands from
/// `settings.hooks.Stop` and collects their output. The simplified version
/// iterates through configured hooks and returns placeholder results.
pub async fn execute_stop_hooks_from_config(
    _config: &StopHookConfig,
    _cancel_token: &CancellationToken,
    _tool_use_context: &ToolUseContext,
    _messages: &[serde_json::Value],
) -> Vec<HookStepResult> {
    // TODO: spawn shell commands from settings.hooks.Stop, parse output,
    // produce HookStepResult entries. Currently returns empty because
    // the shell-execution layer is not yet ported.
    Vec::new()
}
