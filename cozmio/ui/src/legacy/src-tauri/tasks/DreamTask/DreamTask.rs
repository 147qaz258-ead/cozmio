//! Background task entry for auto-dream (memory consolidation subagent).
//!
//! Makes the otherwise-invisible forked agent visible in the footer pill and
//! Shift+Down dialog. The dream agent itself is unchanged — this is pure UI
//! surfacing via the existing task registry.
//!
//! Translated from `tasks/DreamTask/DreamTask.ts`.

use std::any::Any;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use crate::tasks::DreamTask::dream_task_types::{
    DreamPhase, DreamTaskState, DreamTurn,
};
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// Constants

/// Keep only the N most recent turns for live display.
const MAX_TURNS: usize = 30;

// Type guard

/// Check whether a `&dyn Any` refers to a `DreamTaskState`.
pub fn is_dream_task(task: &dyn Any) -> bool {
    task.downcast_ref::<DreamTaskState>().is_some()
}

// Task ID generation

/// Generate a unique task ID for dream tasks.
fn generate_dream_task_id() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let random = (now as u64).wrapping_mul(0x5DEECE66D);
    format!("dream_{:016x}", random & 0xFFFFFFFFFFFFFFFF)
}

// Task lifecycle helpers

/// Register a new dream task in the task registry.
///
/// Returns the generated task ID.
///
/// TODO: Wire into the task registry once `register_task` / `set_app_state`
/// are available.
pub fn register_dream_task(
    sessions_reviewing: u32,
    prior_mtime: i64,
    abort_flag: Arc<AtomicBool>,
) -> String {
    let id = generate_dream_task_id();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    let _task = DreamTaskState {
        id: id.clone(),
        task_type: TaskType::Dream,
        status: TaskStatus::Running,
        description: "dreaming".to_owned(),
        tool_use_id: None,
        start_time: now,
        end_time: None,
        total_paused_ms: None,
        output_file: String::new(),
        output_offset: 0,
        notified: false,
        phase: DreamPhase::Starting,
        sessions_reviewing,
        files_touched: Vec::new(),
        turns: Vec::new(),
        abort_flag: Some(abort_flag),
        prior_mtime,
    };

    // TODO: register_task(task, set_app_state)
    id
}

/// Add a dream turn to the task, updating files_touched and phase.
///
/// Skips the update entirely if the turn is empty AND nothing new was touched.
/// Returns true if the task was actually updated.
pub fn add_dream_turn(
    task: &mut DreamTaskState,
    turn: DreamTurn,
    touched_paths: &[String],
) -> bool {
    let seen: std::collections::HashSet<&str> =
        task.files_touched.iter().map(|s| s.as_str()).collect();
    let new_touched: Vec<String> = touched_paths
        .iter()
        .filter(|p| !seen.contains(p.as_str()))
        .cloned()
        .collect();

    if turn.text.is_empty() && turn.tool_use_count == 0 && new_touched.is_empty() {
        return false;
    }

    if !new_touched.is_empty() {
        task.phase = DreamPhase::Updating;
        task.files_touched.extend(new_touched);
    }

    if task.turns.len() >= MAX_TURNS {
        let keep = MAX_TURNS - 1;
        task.turns = task.turns.split_off(task.turns.len().saturating_sub(keep));
    }
    task.turns.push(turn);

    true
}

/// Mark a dream task as completed.
pub fn complete_dream_task(task: &mut DreamTaskState) {
    task.status = TaskStatus::Completed;
    task.end_time = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    );
    task.notified = true;
    task.abort_flag = None;
}

/// Mark a dream task as failed.
pub fn fail_dream_task(task: &mut DreamTaskState) {
    task.status = TaskStatus::Failed;
    task.end_time = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    );
    task.notified = true;
    task.abort_flag = None;
}

/// Kill a running dream task: abort the agent and return prior_mtime for
/// consolidation lock rollback.
///
/// Returns `Some(prior_mtime)` if the task was running, `None` if already
/// in a terminal state.
pub fn kill_dream_task(task: &mut DreamTaskState) -> Option<i64> {
    if task.status != TaskStatus::Running {
        return None;
    }

    task.request_abort();
    let prior_mtime = task.prior_mtime;

    task.status = TaskStatus::Interrupted;
    task.end_time = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    );
    task.notified = true;
    task.abort_flag = None;

    Some(prior_mtime)
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn make_dream_task() -> DreamTaskState {
        DreamTaskState {
            id: "dream_test".to_owned(),
            task_type: TaskType::Dream,
            status: TaskStatus::Running,
            description: "dreaming".to_owned(),
            tool_use_id: None,
            start_time: 1000,
            end_time: None,
            total_paused_ms: None,
            output_file: String::new(),
            output_offset: 0,
            notified: false,
            phase: DreamPhase::Starting,
            sessions_reviewing: 3,
            files_touched: Vec::new(),
            turns: Vec::new(),
            abort_flag: Some(Arc::new(AtomicBool::new(false))),
            prior_mtime: 999,
        }
    }

    #[test]
    fn is_dream_task_positive() {
        let task = make_dream_task();
        assert!(is_dream_task(&task));
    }

    #[test]
    fn is_dream_task_negative() {
        assert!(!is_dream_task(&"hello"));
    }

    #[test]
    fn add_dream_turn_updates_phase() {
        let mut task = make_dream_task();
        let turn = DreamTurn {
            text: "reviewing".to_owned(),
            tool_use_count: 0,
        };
        let touched = vec!["/path/to/file".to_owned()];
        let updated = add_dream_turn(&mut task, turn, &touched);
        assert!(updated);
        assert_eq!(task.phase, DreamPhase::Updating);
        assert_eq!(task.files_touched.len(), 1);
    }

    #[test]
    fn add_dream_turn_skips_empty_noop() {
        let mut task = make_dream_task();
        let turn = DreamTurn {
            text: String::new(),
            tool_use_count: 0,
        };
        let updated = add_dream_turn(&mut task, turn, &[]);
        assert!(!updated);
        assert!(task.turns.is_empty());
    }

    #[test]
    fn add_dream_turn_caps_at_max() {
        let mut task = make_dream_task();
        for i in 0..=MAX_TURNS {
            let turn = DreamTurn {
                text: format!("turn {i}"),
                tool_use_count: 0,
            };
            add_dream_turn(&mut task, turn, &[]);
        }
        assert_eq!(task.turns.len(), MAX_TURNS);
        assert_eq!(task.turns[0].text, "turn 1");
    }

    #[test]
    fn complete_dream_task() {
        let mut task = make_dream_task();
        complete_dream_task(&mut task);
        assert_eq!(task.status, TaskStatus::Completed);
        assert!(task.notified);
        assert!(task.abort_flag.is_none());
    }

    #[test]
    fn fail_dream_task() {
        let mut task = make_dream_task();
        fail_dream_task(&mut task);
        assert_eq!(task.status, TaskStatus::Failed);
        assert!(task.abort_flag.is_none());
    }

    #[test]
    fn kill_dream_task_returns_prior_mtime() {
        let mut task = make_dream_task();
        let result = kill_dream_task(&mut task);
        assert_eq!(result, Some(999));
        assert_eq!(task.status, TaskStatus::Interrupted);
    }

    #[test]
    fn kill_dream_task_already_terminal() {
        let mut task = make_dream_task();
        task.status = TaskStatus::Completed;
        let result = kill_dream_task(&mut task);
        assert_eq!(result, None);
    }

    #[test]
    fn abort_flag_works() {
        let task = make_dream_task();
        assert!(!task.is_abort_requested());
        task.request_abort();
        assert!(task.is_abort_requested());
    }
}
