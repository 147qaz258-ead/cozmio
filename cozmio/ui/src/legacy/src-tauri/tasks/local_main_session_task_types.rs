//! Types for local main session tasks.
//!
//! Split from `LocalMainSessionTask.rs` to stay under the 300-line limit.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::tasks::in_process_teammate_task::types::{
    AgentDefinition, AgentProgress, AgentToolResult, Message, TaskStateBase,
};
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// ToolActivity (local definition)
// ---------------------------------------------------------------------------

/// A single tool activity for progress display.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToolActivity {
    /// Name of the tool invoked.
    pub tool_name: String,
    /// Input to the tool.
    pub input: serde_json::Value,
}

// ---------------------------------------------------------------------------
// LocalMainSessionTaskState
// ---------------------------------------------------------------------------

/// State for a backgrounded main session task.
///
/// Uses `LocalAgentTaskState` with `agent_type = "main-session"`.
/// Runtime-only fields (abort flag, cleanup callback) use `Arc` wrappers.
#[derive(Debug, Clone)]
pub struct LocalMainSessionTaskState {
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

    // --- LocalAgent fields ---
    /// The agent ID equals the task ID for main-session tasks.
    pub agent_id: String,
    /// The prompt that launched this task.
    pub prompt: String,
    /// The selected agent definition (or default).
    pub selected_agent: Option<AgentDefinition>,
    /// Discriminator: always "main-session" for this type.
    pub agent_type: String,

    /// Runtime only — abort flag for the background query.
    pub abort_flag: Option<Arc<AtomicBool>>,

    /// Runtime only — cleanup callback when task is unregistered.
    pub unregister_cleanup: Option<Arc<dyn Fn() + Send + Sync>>,

    /// Whether the task result has been retrieved.
    pub retrieved: bool,

    /// Progress tracking (for computing deltas in notifications).
    pub last_reported_tool_count: u32,
    pub last_reported_token_count: u64,

    /// Whether the task has been backgrounded (false = foreground running).
    pub is_backgrounded: bool,

    /// Pending messages for the task.
    pub pending_messages: Vec<String>,

    /// Whether the task should be retained in the task list.
    pub retain: bool,

    /// Whether the task state was loaded from disk.
    pub disk_loaded: bool,

    /// Conversation messages for the task.
    pub messages: Option<Vec<Message>>,

    /// Progress info for the task.
    pub progress: Option<AgentProgress>,

    /// Error message if the task failed.
    pub error: Option<String>,

    /// Result if the task completed.
    pub result: Option<AgentToolResult>,
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

impl Serialize for LocalMainSessionTaskState {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;

        let mut s = serializer.serialize_struct("LocalMainSessionTaskState", 23)?;
        s.serialize_field("id", &self.id)?;
        s.serialize_field("type", "local_agent")?;
        s.serialize_field("status", &self.status)?;
        s.serialize_field("description", &self.description)?;
        s.serialize_field("toolUseId", &self.tool_use_id)?;
        s.serialize_field("startTime", &self.start_time)?;
        s.serialize_field("endTime", &self.end_time)?;
        s.serialize_field("totalPausedMs", &self.total_paused_ms)?;
        s.serialize_field("outputFile", &self.output_file)?;
        s.serialize_field("outputOffset", &self.output_offset)?;
        s.serialize_field("notified", &self.notified)?;
        s.serialize_field("agentId", &self.agent_id)?;
        s.serialize_field("prompt", &self.prompt)?;
        s.serialize_field("selectedAgent", &self.selected_agent)?;
        s.serialize_field("agentType", &self.agent_type)?;
        s.serialize_field("retrieved", &self.retrieved)?;
        s.serialize_field("lastReportedToolCount", &self.last_reported_tool_count)?;
        s.serialize_field("lastReportedTokenCount", &self.last_reported_token_count)?;
        s.serialize_field("isBackgrounded", &self.is_backgrounded)?;
        s.serialize_field("pendingMessages", &self.pending_messages)?;
        s.serialize_field("retain", &self.retain)?;
        s.serialize_field("diskLoaded", &self.disk_loaded)?;
        s.serialize_field("messages", &self.messages)?;
        s.serialize_field("progress", &self.progress)?;
        s.serialize_field("error", &self.error)?;
        s.serialize_field("result", &self.result)?;
        s.end()
    }
}

impl<'de> Deserialize<'de> for LocalMainSessionTaskState {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Helper {
            id: String,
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
            agent_id: String,
            prompt: String,
            selected_agent: Option<AgentDefinition>,
            agent_type: String,
            retrieved: bool,
            last_reported_tool_count: u32,
            last_reported_token_count: u64,
            is_backgrounded: bool,
            pending_messages: Vec<String>,
            retain: bool,
            disk_loaded: bool,
            messages: Option<Vec<Message>>,
            progress: Option<AgentProgress>,
            error: Option<String>,
            result: Option<AgentToolResult>,
        }

        let h = Helper::deserialize(deserializer)?;

        if h.task_type_str != "local_agent" {
            return Err(serde::de::Error::custom(format!(
                "expected type 'local_agent', got '{}'",
                h.task_type_str
            )));
        }

        Ok(LocalMainSessionTaskState {
            id: h.id,
            task_type: TaskType::LocalAgent,
            status: h.status,
            description: h.description,
            tool_use_id: h.tool_use_id,
            start_time: h.start_time,
            end_time: h.end_time,
            total_paused_ms: h.total_paused_ms,
            output_file: h.output_file,
            output_offset: h.output_offset,
            notified: h.notified,
            agent_id: h.agent_id,
            prompt: h.prompt,
            selected_agent: h.selected_agent,
            agent_type: h.agent_type,
            abort_flag: None,
            unregister_cleanup: None,
            retrieved: h.retrieved,
            last_reported_tool_count: h.last_reported_tool_count,
            last_reported_token_count: h.last_reported_token_count,
            is_backgrounded: h.is_backgrounded,
            pending_messages: h.pending_messages,
            retain: h.retain,
            disk_loaded: h.disk_loaded,
            messages: h.messages,
            progress: h.progress,
            error: h.error,
            result: h.result,
        })
    }
}

// ---------------------------------------------------------------------------
// TaskStateBase access + abort helpers
// ---------------------------------------------------------------------------

impl LocalMainSessionTaskState {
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

    /// Signal the abort flag.
    pub fn request_abort(&self) {
        if let Some(ref flag) = self.abort_flag {
            flag.store(true, Ordering::Release);
        }
    }

    /// Check whether abort has been requested.
    pub fn is_abort_requested(&self) -> bool {
        self.abort_flag
            .as_ref()
            .map_or(false, |f| f.load(Ordering::Acquire))
    }
}
