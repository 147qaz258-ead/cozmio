//! Types for in-process teammate tasks.
//!
//! A teammate is a sub-agent that runs inside the same process as its parent
//! session. This module defines the identity, state, and helper functions used
//! by the teammate task lifecycle.

use std::any::Any;
use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::permissions::PermissionMode;
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// Placeholder types — replace with real definitions when available
// ---------------------------------------------------------------------------

/// Placeholder for `AgentToolResult`.
/// TODO: Replace with `crate::tools::agent_tool::agent_tool_utils::AgentToolResult`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(untagged)]
pub enum AgentToolResult {
    /// Agent completed successfully with a text result.
    Success(String),
    /// Agent failed with an error message.
    Error(String),
}
/// Placeholder for `AgentDefinition`.
/// TODO: Replace with `crate::tools::agent_tool::load_agents_dir::AgentDefinition`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentDefinition {
    BuiltIn(BuiltInAgentDefinition),
    Custom(CustomAgentDefinition),
    Plugin(PluginAgentDefinition),
}

/// Built-in agent definition placeholder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BuiltInAgentDefinition {
    pub name: String,
    pub description: String,
    pub prompt: String,
}

/// Custom agent definition placeholder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomAgentDefinition {
    pub name: String,
    pub description: String,
    pub prompt: String,
    pub file_path: String,
}

/// Plugin agent definition placeholder.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginAgentDefinition {
    pub name: String,
    pub description: String,
    pub prompt: String,
    pub plugin_id: String,
}

/// Placeholder for `Message`.
/// TODO: Replace with `crate::types::message::Message`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Message {
    pub role: String,
    pub content: serde_json::Value,
}

/// Placeholder for `AgentProgress`.
/// TODO: Replace with `crate::tasks::local_agent_task::AgentProgress`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentProgress {
    pub tool_use_count: u32,
    pub token_count: u64,
    pub last_activity: Option<ToolActivity>,
    pub recent_activities: Option<Vec<ToolActivity>>,
    pub summary: Option<String>,
}

/// Placeholder for `ToolActivity` used inside `AgentProgress`.
/// TODO: Replace with the real type when `AgentProgress` is migrated.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolActivity {
    pub tool_name: String,
    pub timestamp: i64,
}

// ---------------------------------------------------------------------------
// TaskStateBase
// ---------------------------------------------------------------------------

/// Base fields shared by all task states.
///
/// Mirrors the TypeScript `TaskStateBase` from `task_root.js`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskStateBase {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_use_id: Option<String>,
    pub start_time: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_time: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_paused_ms: Option<i64>,
    pub output_file: String,
    pub output_offset: u64,
    pub notified: bool,
}

// ---------------------------------------------------------------------------
// TeammateIdentity
// ---------------------------------------------------------------------------

/// Teammate identity stored in task state.
///
/// Same shape as `TeammateContext` (runtime) but stored as plain data.
/// `TeammateContext` is for async-local storage; this is for app-state
/// persistence.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TeammateIdentity {
    /// e.g. "researcher@my-team"
    pub agent_id: String,
    /// e.g. "researcher"
    pub agent_name: String,
    pub team_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub plan_mode_required: bool,
    /// Leader's session ID
    pub parent_session_id: String,
}

// ---------------------------------------------------------------------------
// InProcessTeammateTaskState
// ---------------------------------------------------------------------------

/// State for an in-process teammate task.
///
/// Extends `TaskStateBase` with teammate-specific fields. Runtime-only fields
/// (abort flags, callbacks) use `Arc<AtomicBool>` and boxed closures instead
/// of JavaScript's `AbortController` and inline functions.
#[derive(Debug, Clone)]
pub struct InProcessTeammateTaskState {
    // --- TaskStateBase fields (flattened) ---
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub tool_use_id: Option<String>,
    pub start_time: i64,
    pub end_time: Option<i64>,
    pub total_paused_ms: Option<i64>,
    pub output_file: String,
    pub output_offset: u64,
    pub notified: bool,

    // --- InProcessTeammate-specific fields ---

    /// Identity as sub-object (matches `TeammateContext` shape for consistency).
    /// Stored as plain data in app state, NOT a reference to async-local storage.
    pub identity: TeammateIdentity,

    /// The prompt that launched this teammate.
    pub prompt: String,

    /// Optional model override for this teammate.
    pub model: Option<String>,

    /// Only set if teammate uses a specific agent definition.
    /// Many teammates run as general-purpose agents without a predefined definition.
    pub selected_agent: Option<AgentDefinition>,

    /// Runtime only — kills the WHOLE teammate.
    /// Replaces `AbortController` from TypeScript; signal via `Arc<AtomicBool>`.
    pub abort_flag: Option<Arc<AtomicBool>>,

    /// Runtime only — aborts current turn without killing teammate.
    pub current_work_abort_flag: Option<Arc<AtomicBool>>,

    /// Runtime only — cleanup callback when teammate is unregistered.
    pub unregister_cleanup: Option<Arc<dyn Fn() + Send + Sync>>,

    /// Whether plan-mode approval is pending (plan_mode_required is in identity).
    pub awaiting_plan_approval: bool,

    /// Permission mode for this teammate (cycled independently via Shift+Tab).
    pub permission_mode: PermissionMode,

    /// Error message, if the teammate failed.
    pub error: Option<String>,

    /// Result — reuses existing type since teammates run via `run_agent()`.
    pub result: Option<AgentToolResult>,

    /// Progress tracking.
    pub progress: Option<AgentProgress>,

    /// Conversation history for zoomed view (NOT mailbox messages).
    /// Mailbox messages are stored separately in `team_context.in_process_mailboxes`.
    pub messages: Option<Vec<Message>>,

    /// Tool-use IDs currently being executed (for animation in transcript view).
    pub in_progress_tool_use_ids: Option<HashSet<String>>,

    /// Queue of user messages to deliver when viewing teammate transcript.
    pub pending_user_messages: Vec<String>,

    /// UI: random spinner verbs (stable across re-renders, shared between components).
    pub spinner_verb: Option<String>,
    pub past_tense_verb: Option<String>,

    /// Lifecycle: whether the teammate is idle.
    pub is_idle: bool,

    /// Lifecycle: whether a shutdown has been requested.
    pub shutdown_requested: bool,

    /// Callbacks to notify when teammate becomes idle (runtime only).
    /// Used by leader to efficiently wait without polling.
    pub on_idle_callbacks: Option<Vec<Arc<dyn Fn() + Send + Sync>>>,

    /// Progress tracking (for computing deltas in notifications).
    pub last_reported_tool_count: u32,
    pub last_reported_token_count: u64,
}

// ---------------------------------------------------------------------------
// Serialization helpers
// ---------------------------------------------------------------------------

impl Serialize for InProcessTeammateTaskState {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;

        let mut s = serializer.serialize_struct("InProcessTeammateTaskState", 29)?;
        // TaskStateBase fields
        s.serialize_field("id", &self.id)?;
        s.serialize_field("type", "in_process_teammate")?;
        s.serialize_field("status", &self.status)?;
        s.serialize_field("description", &self.description)?;
        s.serialize_field("toolUseId", &self.tool_use_id)?;
        s.serialize_field("startTime", &self.start_time)?;
        s.serialize_field("endTime", &self.end_time)?;
        s.serialize_field("totalPausedMs", &self.total_paused_ms)?;
        s.serialize_field("outputFile", &self.output_file)?;
        s.serialize_field("outputOffset", &self.output_offset)?;
        s.serialize_field("notified", &self.notified)?;
        // Teammate-specific fields
        s.serialize_field("identity", &self.identity)?;
        s.serialize_field("prompt", &self.prompt)?;
        s.serialize_field("model", &self.model)?;
        s.serialize_field("selectedAgent", &self.selected_agent)?;
        // Runtime-only fields are NOT serialized
        s.serialize_field("awaitingPlanApproval", &self.awaiting_plan_approval)?;
        s.serialize_field("permissionMode", &self.permission_mode)?;
        s.serialize_field("error", &self.error)?;
        s.serialize_field("result", &self.result)?;
        s.serialize_field("progress", &self.progress)?;
        s.serialize_field("messages", &self.messages)?;
        s.serialize_field("inProgressToolUseIDs", &self.in_progress_tool_use_ids)?;
        s.serialize_field("pendingUserMessages", &self.pending_user_messages)?;
        s.serialize_field("spinnerVerb", &self.spinner_verb)?;
        s.serialize_field("pastTenseVerb", &self.past_tense_verb)?;
        s.serialize_field("isIdle", &self.is_idle)?;
        s.serialize_field("shutdownRequested", &self.shutdown_requested)?;
        s.serialize_field("lastReportedToolCount", &self.last_reported_tool_count)?;
        s.serialize_field("lastReportedTokenCount", &self.last_reported_token_count)?;
        s.end()
    }
}

impl<'de> Deserialize<'de> for InProcessTeammateTaskState {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Helper {
            id: String,
            // Accept both "type" (from JS) and "taskType"
            #[serde(alias = "taskType", rename = "type")]
            task_type_str: String,
            status: TaskStatus,
            description: String,
            tool_use_id: Option<String>,
            start_time: i64,
            end_time: Option<i64>,
            total_paused_ms: Option<i64>,
            output_file: String,
            output_offset: u64,
            notified: bool,
            identity: TeammateIdentity,
            prompt: String,
            model: Option<String>,
            selected_agent: Option<AgentDefinition>,
            awaiting_plan_approval: bool,
            permission_mode: PermissionMode,
            error: Option<String>,
            result: Option<AgentToolResult>,
            progress: Option<AgentProgress>,
            messages: Option<Vec<Message>>,
            in_progress_tool_use_ids: Option<HashSet<String>>,
            pending_user_messages: Vec<String>,
            spinner_verb: Option<String>,
            past_tense_verb: Option<String>,
            is_idle: bool,
            shutdown_requested: bool,
            last_reported_tool_count: u32,
            last_reported_token_count: u64,
        }

        let h = Helper::deserialize(deserializer)?;

        // Validate that the type discriminator matches
        if h.task_type_str != "in_process_teammate" {
            return Err(serde::de::Error::custom(format!(
                "expected type 'in_process_teammate', got '{}'",
                h.task_type_str
            )));
        }

        Ok(InProcessTeammateTaskState {
            id: h.id,
            task_type: TaskType::InProcessTeammate,
            status: h.status,
            description: h.description,
            tool_use_id: h.tool_use_id,
            start_time: h.start_time,
            end_time: h.end_time,
            total_paused_ms: h.total_paused_ms,
            output_file: h.output_file,
            output_offset: h.output_offset,
            notified: h.notified,
            identity: h.identity,
            prompt: h.prompt,
            model: h.model,
            selected_agent: h.selected_agent,
            // Runtime-only fields default to None on deserialization
            abort_flag: None,
            current_work_abort_flag: None,
            unregister_cleanup: None,
            awaiting_plan_approval: h.awaiting_plan_approval,
            permission_mode: h.permission_mode,
            error: h.error,
            result: h.result,
            progress: h.progress,
            messages: h.messages,
            in_progress_tool_use_ids: h.in_progress_tool_use_ids,
            pending_user_messages: h.pending_user_messages,
            spinner_verb: h.spinner_verb,
            past_tense_verb: h.past_tense_verb,
            is_idle: h.is_idle,
            shutdown_requested: h.shutdown_requested,
            on_idle_callbacks: None,
            last_reported_tool_count: h.last_reported_tool_count,
            last_reported_token_count: h.last_reported_token_count,
        })
    }
}

// ---------------------------------------------------------------------------
// TaskStateBase access
// ---------------------------------------------------------------------------

impl InProcessTeammateTaskState {
    /// Extract the `TaskStateBase` portion of this state.
    pub fn base(&self) -> TaskStateBase {
        TaskStateBase {
            id: self.id.clone(),
            task_type: self.task_type.clone(),
            status: self.status.clone(),
            description: self.description.clone(),
            tool_use_id: self.tool_use_id.clone(),
            start_time: self.start_time,
            end_time: self.end_time,
            total_paused_ms: self.total_paused_ms,
            output_file: self.output_file.clone(),
            output_offset: self.output_offset,
            notified: self.notified,
        }
    }

    /// Construct from a `TaskStateBase` plus teammate-specific fields.
    pub fn from_base(
        base: TaskStateBase,
        identity: TeammateIdentity,
        prompt: String,
        permission_mode: PermissionMode,
    ) -> Self {
        Self {
            id: base.id,
            task_type: base.task_type,
            status: base.status,
            description: base.description,
            tool_use_id: base.tool_use_id,
            start_time: base.start_time,
            end_time: base.end_time,
            total_paused_ms: base.total_paused_ms,
            output_file: base.output_file,
            output_offset: base.output_offset,
            notified: base.notified,
            identity,
            prompt,
            model: None,
            selected_agent: None,
            abort_flag: None,
            current_work_abort_flag: None,
            unregister_cleanup: None,
            awaiting_plan_approval: false,
            permission_mode,
            error: None,
            result: None,
            progress: None,
            messages: None,
            in_progress_tool_use_ids: None,
            pending_user_messages: Vec::new(),
            spinner_verb: None,
            past_tense_verb: None,
            is_idle: false,
            shutdown_requested: false,
            on_idle_callbacks: None,
            last_reported_tool_count: 0,
            last_reported_token_count: 0,
        }
    }

    /// Signal the whole-teammate abort flag.
    pub fn request_abort(&self) {
        if let Some(ref flag) = self.abort_flag {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
    }

    /// Signal the current-work abort flag (aborts one turn, not the whole teammate).
    pub fn request_current_work_abort(&self) {
        if let Some(ref flag) = self.current_work_abort_flag {
            flag.store(true, std::sync::atomic::Ordering::Release);
        }
    }

    /// Check whether the teammate has been signalled to abort.
    pub fn is_abort_requested(&self) -> bool {
        self.abort_flag
            .as_ref()
            .map_or(false, |f| f.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Check whether the current work should be aborted.
    pub fn is_current_work_abort_requested(&self) -> bool {
        self.current_work_abort_flag
            .as_ref()
            .map_or(false, |f| f.load(std::sync::atomic::Ordering::Acquire))
    }

    /// Run all on-idle callbacks and clear the list.
    pub fn fire_on_idle_callbacks(&mut self) {
        if let Some(callbacks) = self.on_idle_callbacks.take() {
            for cb in &callbacks {
                cb();
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Type guard
// ---------------------------------------------------------------------------

/// Check whether a `&dyn Any` refers to an `InProcessTeammateTaskState`.
///
/// This is the Rust equivalent of the TypeScript type guard
/// `isInProcessTeammateTask`. Because Rust does not have structural typing,
/// the check uses `Any::downcast_ref` which is exact-type (no duck-typing).
pub fn is_in_process_teammate_task(task: &dyn Any) -> bool {
    task.downcast_ref::<InProcessTeammateTaskState>().is_some()
}

// ---------------------------------------------------------------------------
// Message cap
// ---------------------------------------------------------------------------

/// Cap on the number of messages kept in `task.messages` (the app-state UI
/// mirror).
///
/// `task.messages` exists purely for the zoomed transcript dialog, which only
/// needs recent context. The full conversation lives in the local
/// `all_messages` array (in-process runner) and on disk at the agent
/// transcript path.
///
/// Analysis showed ~20 MB RSS per agent at 500+ turn sessions and ~125 MB
/// per concurrent agent in swarm bursts. One session launched 292 agents in
/// 2 minutes and reached 36.8 GB. The dominant cost is this array holding a
/// second full copy of every message.
pub const TEAMMATE_MESSAGES_UI_CAP: usize = 50;

/// Append an item to a message array, capping the result at
/// `TEAMMATE_MESSAGES_UI_CAP` entries by dropping the oldest. Always returns
/// a new `Vec` (app-state immutability).
pub fn append_capped_message<T: Clone>(prev: Option<&[T]>, item: T) -> Vec<T> {
    match prev {
        None | Some([]) => vec![item],
        Some(slice) if slice.len() >= TEAMMATE_MESSAGES_UI_CAP => {
            let keep = TEAMMATE_MESSAGES_UI_CAP - 1;
            let mut result: Vec<T> = slice[slice.len() - keep..].to_vec();
            result.push(item);
            result
        }
        Some(slice) => {
            let mut result = slice.to_vec();
            result.push(item);
            result
        }
    }
}
