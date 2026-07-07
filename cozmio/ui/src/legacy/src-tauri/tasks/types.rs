//! Union types and helpers for the task state system.
//!
//! Defines the `TaskState` and `BackgroundTaskState` enums that encompass all
//! concrete task types, plus the `is_background_task` predicate.
//!
//! Translated from `tasks/types.ts`.

use std::any::Any;

use serde::{Deserialize, Serialize};

use crate::tasks::in_process_teammate_task::types::InProcessTeammateTaskState;
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// Forward declarations (placeholder until concrete types are migrated)
// ---------------------------------------------------------------------------

/// Placeholder for `LocalShellTaskState`.
/// TODO: Replace with `crate::tasks::local_shell_task::guards::LocalShellTaskState`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalShellTaskState {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub command: String,
    pub is_backgrounded: bool,
}

/// Placeholder for `LocalAgentTaskState`.
/// TODO: Replace with `crate::tasks::local_agent_task::LocalAgentTaskState`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalAgentTaskState {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub agent_type: Option<String>,
    pub is_backgrounded: Option<bool>,
}

/// Placeholder for `RemoteAgentTaskState`.
/// TODO: Replace with `crate::tasks::remote_agent_task::RemoteAgentTaskState`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteAgentTaskState {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub is_backgrounded: Option<bool>,
}

/// Placeholder for `LocalWorkflowTaskState`.
/// TODO: Replace with `crate::tasks::local_workflow_task::LocalWorkflowTaskState`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalWorkflowTaskState {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub is_backgrounded: Option<bool>,
}

/// Placeholder for `MonitorMcpTaskState`.
/// TODO: Replace with `crate::tasks::monitor_mcp_task::MonitorMcpTaskState`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorMcpTaskState {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub is_backgrounded: Option<bool>,
}

/// Placeholder for `DreamTaskState`.
/// TODO: Replace with `crate::tasks::dream_task::DreamTaskState`
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DreamTaskState {
    pub id: String,
    pub task_type: TaskType,
    pub status: TaskStatus,
    pub description: String,
    pub is_backgrounded: Option<bool>,
}

// ---------------------------------------------------------------------------
// TaskState — union of all concrete task state types
// ---------------------------------------------------------------------------

/// Union of all concrete task state types.
///
/// In TypeScript this was a union type; in Rust we use an enum with a
/// boxed inner type so callers can match on the discriminant and then
/// downcast.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TaskState {
    LocalBash(LocalShellTaskState),
    LocalAgent(LocalAgentTaskState),
    RemoteAgent(RemoteAgentTaskState),
    InProcessTeammate(InProcessTeammateTaskState),
    LocalWorkflow(LocalWorkflowTaskState),
    MonitorMcp(MonitorMcpTaskState),
    Dream(DreamTaskState),
}

impl TaskState {
    /// The status of this task.
    pub fn status(&self) -> &TaskStatus {
        match self {
            TaskState::LocalBash(t) => &t.status,
            TaskState::LocalAgent(t) => &t.status,
            TaskState::RemoteAgent(t) => &t.status,
            TaskState::InProcessTeammate(t) => &t.status,
            TaskState::LocalWorkflow(t) => &t.status,
            TaskState::MonitorMcp(t) => &t.status,
            TaskState::Dream(t) => &t.status,
        }
    }

    /// Whether this task is explicitly foregrounded (`is_backgrounded == false`).
    pub fn is_foregrounded(&self) -> bool {
        match self {
            TaskState::LocalBash(t) => !t.is_backgrounded,
            TaskState::LocalAgent(t) => t.is_backgrounded == Some(false),
            TaskState::RemoteAgent(t) => t.is_backgrounded == Some(false),
            TaskState::InProcessTeammate(_) => false,
            TaskState::LocalWorkflow(t) => t.is_backgrounded == Some(false),
            TaskState::MonitorMcp(t) => t.is_backgrounded == Some(false),
            TaskState::Dream(t) => t.is_backgrounded == Some(false),
        }
    }
}

/// Alias: same variants as `TaskState`, used for the background-tasks indicator.
pub type BackgroundTaskState = TaskState;

// ---------------------------------------------------------------------------
// is_background_task
// ---------------------------------------------------------------------------

/// Check if a task should be shown in the background tasks indicator.
///
/// A task is considered a background task if:
/// 1. It is running or pending
/// 2. It has not been explicitly foregrounded (`is_backgrounded === false`)
pub fn is_background_task(task: &TaskState) -> bool {
    let status = task.status();
    if *status != TaskStatus::Running && *status != TaskStatus::Pending {
        return false;
    }
    // Foreground tasks (is_backgrounded === false) are not "background tasks"
    if task.is_foregrounded() {
        return false;
    }
    true
}

/// Check whether a `&dyn Any` refers to a known `TaskState` variant by
/// inspecting the task type discriminator. This is a lightweight alternative
/// to full downcast when only the type tag matters.
pub fn is_task_state(any: &dyn Any) -> bool {
    any.downcast_ref::<TaskState>().is_some()
}
