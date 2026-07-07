//! Pure type + type guard for LocalShellTask state.
//!
//! Extracted from LocalShellTask.tsx so non-React consumers (stopTask via
//! print) don't pull React/ink into the module graph.
//!
//! Translated from `tasks/LocalShellTask/guards.ts`.

use std::any::Any;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::tasks::in_process_teammate_task::types::TaskStateBase;
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// BashTaskKind
// ---------------------------------------------------------------------------

/// UI display variant for shell tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BashTaskKind {
    /// Standard bash command execution.
    Bash,
    /// Monitor mode: shows description instead of command, distinct status bar pill.
    Monitor,
}

// ---------------------------------------------------------------------------
// ShellCommand (placeholder)
// ---------------------------------------------------------------------------

/// Placeholder for `ShellCommand`.
/// TODO: Replace with `crate::utils::shell_command::ShellCommand`
#[derive(Debug, Clone)]
pub struct ShellCommand {
    /// Whether the shell command has been killed.
    pub killed: Arc<AtomicBool>,
}

impl ShellCommand {
    /// Create a new shell command handle.
    pub fn new() -> Self {
        Self {
            killed: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Signal the shell process to terminate.
    pub fn kill(&self) {
        self.killed.store(true, std::sync::atomic::Ordering::Release);
    }

    /// Clean up resources after the shell process exits.
    pub fn cleanup(&self) {
        // TODO: implement cleanup (close file handles, etc.)
    }
}

impl Default for ShellCommand {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// ShellTaskResult
// ---------------------------------------------------------------------------

/// Result of a completed shell command.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShellTaskResult {
    /// Exit code of the shell command.
    pub code: i32,
    /// Whether the command was interrupted (e.g. by signal).
    pub interrupted: bool,
}

// ---------------------------------------------------------------------------
// LocalShellTaskState
// ---------------------------------------------------------------------------

/// State for a local shell (bash) task.
///
/// Extends `TaskStateBase` with shell-specific fields. Runtime-only fields
/// (shell command handle, cleanup callback) use `Arc` wrappers and are
/// skipped during serialization.
#[derive(Debug, Clone)]
pub struct LocalShellTaskState {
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

    // --- LocalShellTask-specific fields ---

    /// The command being executed.
    pub command: String,

    /// Result of the command, once completed.
    pub result: Option<ShellTaskResult>,

    /// Whether the completion status has been sent in an attachment message.
    pub completion_status_sent_in_attachment: bool,

    /// Runtime only — handle to the running shell process.
    pub shell_command: Option<ShellCommand>,

    /// Runtime only — cleanup callback when task is unregistered.
    pub unregister_cleanup: Option<Arc<dyn Fn() + Send + Sync>>,

    /// Track what we last reported for computing deltas (total lines from TaskOutput).
    pub last_reported_total_lines: u64,

    /// Whether the task has been backgrounded (false = foreground running, true = backgrounded).
    pub is_backgrounded: bool,

    /// Agent that spawned this task. Used to kill orphaned bash tasks when the
    /// agent exits (see `kill_shell_tasks_for_agent`). None = main thread.
    pub agent_id: Option<String>,

    /// UI display variant.
    pub kind: Option<BashTaskKind>,
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

impl Serialize for LocalShellTaskState {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        use serde::ser::SerializeStruct;

        let mut s = serializer.serialize_struct("LocalShellTaskState", 16)?;
        // TaskStateBase fields
        s.serialize_field("id", &self.id)?;
        s.serialize_field("type", "local_bash")?;
        s.serialize_field("status", &self.status)?;
        s.serialize_field("description", &self.description)?;
        s.serialize_field("toolUseId", &self.tool_use_id)?;
        s.serialize_field("startTime", &self.start_time)?;
        s.serialize_field("endTime", &self.end_time)?;
        s.serialize_field("totalPausedMs", &self.total_paused_ms)?;
        s.serialize_field("outputFile", &self.output_file)?;
        s.serialize_field("outputOffset", &self.output_offset)?;
        s.serialize_field("notified", &self.notified)?;
        // Shell-specific fields
        s.serialize_field("command", &self.command)?;
        s.serialize_field("result", &self.result)?;
        s.serialize_field("completionStatusSentInAttachment", &self.completion_status_sent_in_attachment)?;
        s.serialize_field("lastReportedTotalLines", &self.last_reported_total_lines)?;
        s.serialize_field("isBackgrounded", &self.is_backgrounded)?;
        s.serialize_field("agentId", &self.agent_id)?;
        s.serialize_field("kind", &self.kind)?;
        // Runtime-only fields are NOT serialized
        s.end()
    }
}

impl<'de> Deserialize<'de> for LocalShellTaskState {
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
            command: String,
            result: Option<ShellTaskResult>,
            completion_status_sent_in_attachment: bool,
            last_reported_total_lines: u64,
            is_backgrounded: bool,
            agent_id: Option<String>,
            kind: Option<BashTaskKind>,
        }

        let h = Helper::deserialize(deserializer)?;

        if h.task_type_str != "local_bash" {
            return Err(serde::de::Error::custom(format!(
                "expected type 'local_bash', got '{}'",
                h.task_type_str
            )));
        }

        Ok(LocalShellTaskState {
            id: h.id,
            task_type: TaskType::LocalBash,
            status: h.status,
            description: h.description,
            tool_use_id: h.tool_use_id,
            start_time: h.start_time,
            end_time: h.end_time,
            total_paused_ms: h.total_paused_ms,
            output_file: h.output_file,
            output_offset: h.output_offset,
            notified: h.notified,
            command: h.command,
            result: h.result,
            completion_status_sent_in_attachment: h.completion_status_sent_in_attachment,
            // Runtime-only fields default to None on deserialization
            shell_command: None,
            unregister_cleanup: None,
            last_reported_total_lines: h.last_reported_total_lines,
            is_backgrounded: h.is_backgrounded,
            agent_id: h.agent_id,
            kind: h.kind,
        })
    }
}

// ---------------------------------------------------------------------------
// TaskStateBase access
// ---------------------------------------------------------------------------

impl LocalShellTaskState {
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

    /// Construct from a `TaskStateBase` plus shell-specific fields.
    pub fn from_base(base: TaskStateBase, command: String) -> Self {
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
            command,
            result: None,
            completion_status_sent_in_attachment: false,
            shell_command: None,
            unregister_cleanup: None,
            last_reported_total_lines: 0,
            is_backgrounded: false,
            agent_id: None,
            kind: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Type guard
// ---------------------------------------------------------------------------

/// Check whether a `&dyn Any` refers to a `LocalShellTaskState`.
///
/// Rust equivalent of the TypeScript type guard `isLocalShellTask`.
pub fn is_local_shell_task(task: &dyn Any) -> bool {
    task.downcast_ref::<LocalShellTaskState>().is_some()
}
