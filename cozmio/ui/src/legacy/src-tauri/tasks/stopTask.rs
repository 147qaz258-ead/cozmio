//! Shared logic for stopping a running task.
//!
//! Used by `TaskStopTool` (LLM-invoked) and SDK `stop_task` control request.
//!
//! Translated from `tasks/stopTask.ts`.

use std::fmt;

use crate::tasks::in_process_teammate_task::types::TaskStateBase;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// StopTaskError
// ---------------------------------------------------------------------------

/// Error codes for task-stop failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopTaskErrorCode {
    /// No task found with the given ID.
    NotFound,
    /// Task exists but is not in a running state.
    NotRunning,
    /// Task type does not support being stopped.
    UnsupportedType,
}

impl fmt::Display for StopTaskErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StopTaskErrorCode::NotFound => write!(f, "not_found"),
            StopTaskErrorCode::NotRunning => write!(f, "not_running"),
            StopTaskErrorCode::UnsupportedType => write!(f, "unsupported_type"),
        }
    }
}

/// Error returned when a task cannot be stopped.
#[derive(Debug)]
pub struct StopTaskError {
    /// Human-readable error message.
    pub message: String,
    /// Machine-readable error code.
    pub code: StopTaskErrorCode,
}

impl StopTaskError {
    pub fn not_found(task_id: &str) -> Self {
        Self {
            message: format!("No task found with ID: {task_id}"),
            code: StopTaskErrorCode::NotFound,
        }
    }

    pub fn not_running(task_id: &str, status: &TaskStatus) -> Self {
        Self {
            message: format!("Task {task_id} is not running (status: {status})"),
            code: StopTaskErrorCode::NotRunning,
        }
    }

    pub fn unsupported_type(task_type: &str) -> Self {
        Self {
            message: format!("Unsupported task type: {task_type}"),
            code: StopTaskErrorCode::UnsupportedType,
        }
    }
}

impl fmt::Display for StopTaskError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for StopTaskError {}

// ---------------------------------------------------------------------------
// StopTaskContext
// ---------------------------------------------------------------------------

/// Context needed to stop a task: access to app state for reading and writing.
pub struct StopTaskContext<'a> {
    /// Read the current app state.
    pub get_app_state: Box<dyn Fn() -> AppStateSnapshot + 'a>,
    /// Update the app state.
    pub set_app_state: Box<dyn Fn(Box<dyn FnOnce(&mut AppStateSnapshot)>) + 'a>,
}

/// Snapshot of the app state relevant to task stopping.
/// TODO: Replace with `crate::state::app_state::AppState`
#[derive(Debug, Clone, Default)]
pub struct AppStateSnapshot {
    /// All tasks keyed by ID.
    pub tasks: std::collections::HashMap<String, TaskStateBase>,
}

// ---------------------------------------------------------------------------
// StopTaskResult
// ---------------------------------------------------------------------------

/// Result of successfully stopping a task.
#[derive(Debug, Clone)]
pub struct StopTaskResult {
    /// The ID of the stopped task.
    pub task_id: String,
    /// The type discriminator of the stopped task.
    pub task_type: String,
    /// The command (for shell tasks) or description (for other tasks).
    pub command: Option<String>,
}

// ---------------------------------------------------------------------------
// stop_task
// ---------------------------------------------------------------------------

/// Look up a task by ID, validate it is running, kill it, and mark it as notified.
///
/// Returns `StopTaskError` when the task cannot be stopped (not found,
/// not running, or unsupported type). Callers can inspect `error.code` to
/// distinguish the failure reason.
pub async fn stop_task(
    task_id: &str,
    context: &StopTaskContext<'_>,
) -> Result<StopTaskResult, StopTaskError> {
    let app_state = (context.get_app_state)();
    let task = app_state.tasks.get(task_id);

    let task = task.ok_or_else(|| StopTaskError::not_found(task_id))?;

    if task.status != TaskStatus::Running {
        return Err(StopTaskError::not_running(task_id, &task.status));
    }

    // TODO: get_task_by_type(task.task_type) — look up the Task implementation
    // and call task_impl.kill(task_id, set_app_state).
    // For now, this is a stub that returns UnsupportedType.
    let task_type_str = format!("{:?}", task.task_type);
    return Err(StopTaskError::unsupported_type(&task_type_str));

    // After kill succeeds:
    // - For LocalShellTask: suppress the "exit code 137" notification (noise).
    //   Set `notified = true` atomically and emit SDK event.
    // - For agent tasks: don't suppress — the AbortError catch sends a
    //   notification carrying extractPartialResult, which is payload not noise.
    //
    // TODO: implement the full stop logic once Task trait and get_task_by_type
    // are available:
    //
    // let task_impl = get_task_by_type(&task.task_type)
    //     .ok_or_else(|| StopTaskError::unsupported_type(&format!("{:?}", task.task_type)))?;
    //
    // task_impl.kill(task_id, &context.set_app_state).await?;
    //
    // if is_local_shell_task(task) {
    //     let mut suppressed = false;
    //     (context.set_app_state)(Box::new(|state| {
    //         if let Some(prev_task) = state.tasks.get_mut(task_id) {
    //             if !prev_task.notified {
    //                 prev_task.notified = true;
    //                 suppressed = true;
    //             }
    //         }
    //     }));
    //     if suppressed {
    //         // TODO: emit_task_terminated_sdk(task_id, "stopped", ...)
    //     }
    // }
    //
    // let command = if is_local_shell_task(task) {
    //     Some(task.command.clone())
    // } else {
    //     Some(task.description.clone())
    // };
    //
    // Ok(StopTaskResult {
    //     task_id: task_id.to_owned(),
    //     task_type: format!("{:?}", task.task_type),
    //     command,
    // })
}
