//! Pure (non-React) kill helpers for LocalShellTask.
//!
//! Extracted so `runAgent` can kill agent-scoped bash tasks without pulling
//! React/Ink into its module graph (same rationale as `guards.rs`).
//!
//! Translated from `tasks/LocalShellTask/killShellTasks.ts`.

use std::collections::HashMap;
use std::sync::Arc;

use crate::tasks::in_process_teammate_task::types::TaskStateBase;
use crate::tasks::LocalShellTask::guards::{is_local_shell_task, LocalShellTaskState};
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// ---------------------------------------------------------------------------
// AppState (placeholder)
// ---------------------------------------------------------------------------

/// Placeholder for `AppState`.
/// TODO: Replace with `crate::state::app_state::AppState`
#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub tasks: HashMap<String, TaskStateEnum>,
    pub foregrounded_task_id: Option<String>,
}

/// Simplified task-state enum for the kill helpers.
/// TODO: Replace with the full `TaskState` enum from `crate::tasks::types`.
#[derive(Debug, Clone)]
pub enum TaskStateEnum {
    LocalShell(LocalShellTaskState),
    Other(TaskStateBase),
}

// ---------------------------------------------------------------------------
// kill_task
// ---------------------------------------------------------------------------

/// Kill a single running shell task.
///
/// Calls `shell_command.kill()` and `shell_command.cleanup()`, sets the
/// status to `Killed`, clears runtime fields, and evicts the task output.
pub fn kill_task(task_id: &str, app_state: &mut AppState) {
    let task = app_state.tasks.get_mut(task_id);
    let Some(task) = task else {
        return;
    };

    let TaskStateEnum::LocalShell(shell_task) = task else {
        return;
    };

    if shell_task.status != TaskStatus::Running {
        return;
    }

    // Kill and cleanup the shell process
    if let Some(ref shell_cmd) = shell_task.shell_command {
        shell_cmd.kill();
        shell_cmd.cleanup();
    }

    // Run the cleanup callback
    if let Some(ref cleanup) = shell_task.unregister_cleanup {
        cleanup();
    }

    // Transition to killed state
    shell_task.status = TaskStatus::Interrupted;
    shell_task.notified = true;
    shell_task.shell_command = None;
    shell_task.unregister_cleanup = None;
    shell_task.end_time = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    );

    // TODO: evict_task_output(task_id) — disk output eviction
    // void evict_task_output(task_id)
}

// ---------------------------------------------------------------------------
// kill_shell_tasks_for_agent
// ---------------------------------------------------------------------------

/// Kill all running bash tasks spawned by a given agent.
///
/// Called from `runAgent`'s finally block so background processes don't
/// outlive the agent that started them (prevents 10-day zombie processes).
pub fn kill_shell_tasks_for_agent(agent_id: &str, app_state: &mut AppState) {
    // Collect task IDs to kill (can't mutate while iterating)
    let task_ids_to_kill: Vec<String> = app_state
        .tasks
        .iter()
        .filter(|(_, task)| {
            if let TaskStateEnum::LocalShell(shell_task) = task {
                shell_task.agent_id.as_deref() == Some(agent_id)
                    && shell_task.status == TaskStatus::Running
            } else {
                false
            }
        })
        .map(|(id, _)| id.clone())
        .collect();

    for task_id in task_ids_to_kill {
        kill_task(&task_id, app_state);
    }

    // TODO: Purge queued notifications addressed to this agent.
    // dequeue_all_matching(|cmd| cmd.agent_id == agent_id)
    // KillTask fires 'killed' notifications asynchronously; drop the ones
    // already queued and any that land later sit harmlessly (no consumer
    // matches a dead agentId).
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::LocalShellTask::guards::ShellCommand;

    fn make_running_shell_task(
        id: &str,
        agent_id: Option<&str>,
    ) -> (String, TaskStateEnum) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64;

        (
            id.to_owned(),
            TaskStateEnum::LocalShell(LocalShellTaskState {
                id: id.to_owned(),
                task_type: TaskType::LocalBash,
                status: TaskStatus::Running,
                description: format!("Test shell task {id}"),
                tool_use_id: None,
                start_time: now,
                end_time: None,
                total_paused_ms: None,
                output_file: String::new(),
                output_offset: 0,
                notified: false,
                command: "echo hello".to_owned(),
                result: None,
                completion_status_sent_in_attachment: false,
                shell_command: Some(ShellCommand::new()),
                unregister_cleanup: None,
                last_reported_total_lines: 0,
                is_backgrounded: true,
                agent_id: agent_id.map(|s| s.to_owned()),
                kind: None,
            }),
        )
    }

    #[test]
    fn kill_task_transitions_running_to_interrupted() {
        let (id, task) = make_running_shell_task("t1", None);
        let mut state = AppState {
            tasks: HashMap::from([(id.clone(), task)]),
            foregrounded_task_id: None,
        };

        kill_task("t1", &mut state);

        let TaskStateEnum::LocalShell(shell) = &state.tasks["t1"] else {
            panic!("expected LocalShell");
        };
        assert_eq!(shell.status, TaskStatus::Interrupted);
        assert!(shell.notified);
        assert!(shell.end_time.is_some());
        assert!(shell.shell_command.is_none());
    }

    #[test]
    fn kill_shell_tasks_for_agent_only_kills_matching() {
        let (id1, task1) = make_running_shell_task("t1", Some("agent_a"));
        let (id2, task2) = make_running_shell_task("t2", Some("agent_b"));
        let (id3, task3) = make_running_shell_task("t3", None);

        let mut state = AppState {
            tasks: HashMap::from([
                (id1, task1),
                (id2, task2),
                (id3, task3),
            ]),
            foregrounded_task_id: None,
        };

        kill_shell_tasks_for_agent("agent_a", &mut state);

        // agent_a's task should be killed
        let TaskStateEnum::LocalShell(shell1) = &state.tasks["t1"] else {
            panic!("expected LocalShell");
        };
        assert_eq!(shell1.status, TaskStatus::Interrupted);

        // agent_b's task should still be running
        let TaskStateEnum::LocalShell(shell2) = &state.tasks["t2"] else {
            panic!("expected LocalShell");
        };
        assert_eq!(shell2.status, TaskStatus::Running);

        // main thread's task should still be running
        let TaskStateEnum::LocalShell(shell3) = &state.tasks["t3"] else {
            panic!("expected LocalShell");
        };
        assert_eq!(shell3.status, TaskStatus::Running);
    }
}
