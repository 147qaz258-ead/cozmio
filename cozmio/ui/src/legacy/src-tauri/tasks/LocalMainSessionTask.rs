//! LocalMainSessionTask — handles backgrounding the main session query.
//!
//! When user presses Ctrl+B twice during a query, the session is "backgrounded":
//! - The query continues running in the background
//! - The UI clears to a fresh prompt
//! - A notification is sent when the query completes
//!
//! Translated from `tasks/LocalMainSessionTask.ts`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::tasks::in_process_teammate_task::types::AgentDefinition;
use crate::tasks::local_main_session_task_types::LocalMainSessionTaskState;
use crate::tasks::pill_label::TaskType;
use crate::utils::types::TaskStatus;

// Constants

/// Max recent activities to keep for display.
const MAX_RECENT_ACTIVITIES: usize = 5;

/// Alphabet for generating task IDs (lowercase alphanumeric).
const TASK_ID_ALPHABET: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";

// Type guard

/// Check if a task is a main session task (vs a regular agent task).
pub fn is_main_session_task(task: &dyn std::any::Any) -> bool {
    task.downcast_ref::<LocalMainSessionTaskState>()
        .map(|t| t.agent_type == "main-session")
        .unwrap_or(false)
}

// Task ID generation

/// Generate a unique task ID for main session tasks.
/// Uses 's' prefix to distinguish from agent tasks ('a' prefix).
pub fn generate_main_session_task_id() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let seed = now.as_nanos() as u64;

    let mut id = String::from("s");
    let mut state = seed;
    for _ in 0..8 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let byte = (state & 0xFF) as usize;
        id.push(TASK_ID_ALPHABET[byte % TASK_ID_ALPHABET.len()] as char);
    }
    id
}

// Task lifecycle helpers

/// Register a backgrounded main session task.
///
/// Returns the task ID and abort signal for stopping the background query.
///
/// TODO: Wire into the task registry once `register_task` / `set_app_state`
/// are available.
pub fn register_main_session_task(
    description: &str,
    existing_abort_flag: Option<Arc<AtomicBool>>,
) -> (String, Arc<AtomicBool>) {
    let task_id = generate_main_session_task_id();
    let abort_flag = existing_abort_flag.unwrap_or_else(|| Arc::new(AtomicBool::new(false)));

    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    let _task = LocalMainSessionTaskState {
        id: task_id.clone(),
        task_type: TaskType::LocalAgent,
        status: TaskStatus::Running,
        description: description.to_owned(),
        tool_use_id: None,
        start_time: now,
        end_time: None,
        total_paused_ms: None,
        output_file: String::new(),
        output_offset: 0,
        notified: false,
        agent_id: task_id.clone(),
        prompt: description.to_owned(),
        selected_agent: None,
        agent_type: "main-session".to_owned(),
        abort_flag: Some(abort_flag.clone()),
        unregister_cleanup: None,
        retrieved: false,
        last_reported_tool_count: 0,
        last_reported_token_count: 0,
        is_backgrounded: true,
        pending_messages: Vec::new(),
        retain: false,
        disk_loaded: false,
        messages: None,
        progress: None,
        error: None,
        result: None,
    };

    // TODO: register_task(task, set_app_state)
    (task_id, abort_flag)
}

/// Complete the main session task and send notification.
pub fn complete_main_session_task(task: &mut LocalMainSessionTaskState, success: bool) {
    if task.status != TaskStatus::Running {
        return;
    }

    let was_backgrounded = task.is_backgrounded;

    if let Some(ref cleanup) = task.unregister_cleanup {
        cleanup();
    }

    task.status = if success {
        TaskStatus::Completed
    } else {
        TaskStatus::Failed
    };
    task.end_time = Some(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as i64,
    );

    if was_backgrounded {
        enqueue_main_session_notification(task);
    } else {
        task.notified = true;
        // TODO: emit_task_terminated_sdk(...)
    }
}

/// Atomically check-and-set `notified` to prevent duplicate notifications.
fn enqueue_main_session_notification(task: &mut LocalMainSessionTaskState) {
    if task.notified {
        return;
    }
    task.notified = true;
    // TODO: build XML notification and call enqueue_pending_notification
}

/// Foreground a main session task.
///
/// Returns true if the task was found and foregrounded.
pub fn foreground_main_session_task(
    task_id: &str,
    tasks: &mut HashMap<String, LocalMainSessionTaskState>,
) -> bool {
    let Some(task) = tasks.get_mut(task_id) else {
        return false;
    };
    if task.task_type != TaskType::LocalAgent || task.agent_type != "main-session" {
        return false;
    }
    task.is_backgrounded = false;
    true
}

/// Start a fresh background session with the given messages.
///
/// TODO: implement once `query()` and `run_with_agent_context` are available.
pub fn start_background_session(
    _description: &str,
    _agent_definition: Option<AgentDefinition>,
) -> String {
    todo!(
        "start_background_session: requires query() and run_with_agent_context"
    )
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;

    fn make_task() -> LocalMainSessionTaskState {
        LocalMainSessionTaskState {
            id: "s_test".to_owned(),
            task_type: TaskType::LocalAgent,
            status: TaskStatus::Running,
            description: "test".to_owned(),
            tool_use_id: None,
            start_time: 0,
            end_time: None,
            total_paused_ms: None,
            output_file: String::new(),
            output_offset: 0,
            notified: false,
            agent_id: "s_test".to_owned(),
            prompt: "test".to_owned(),
            selected_agent: None,
            agent_type: "main-session".to_owned(),
            abort_flag: None,
            unregister_cleanup: None,
            retrieved: false,
            last_reported_tool_count: 0,
            last_reported_token_count: 0,
            is_backgrounded: true,
            pending_messages: Vec::new(),
            retain: false,
            disk_loaded: false,
            messages: None,
            progress: None,
            error: None,
            result: None,
        }
    }

    #[test]
    fn generate_task_id_has_s_prefix() {
        let id = generate_main_session_task_id();
        assert!(id.starts_with('s'));
        assert_eq!(id.len(), 9);
    }

    #[test]
    fn generate_task_id_is_unique() {
        let id1 = generate_main_session_task_id();
        let id2 = generate_main_session_task_id();
        assert_ne!(id1, id2);
    }

    #[test]
    fn is_main_session_task_positive() {
        let task = make_task();
        assert!(is_main_session_task(&task));
    }

    #[test]
    fn is_main_session_task_negative() {
        assert!(!is_main_session_task(&"not a task"));
    }

    #[test]
    fn complete_main_session_task_success() {
        let mut task = make_task();
        complete_main_session_task(&mut task, true);
        assert_eq!(task.status, TaskStatus::Completed);
        assert!(task.end_time.is_some());
        assert!(task.notified);
    }

    #[test]
    fn complete_main_session_task_already_terminal() {
        let mut task = make_task();
        task.status = TaskStatus::Completed;
        task.end_time = Some(100);
        task.notified = true;
        let original_end_time = task.end_time;
        complete_main_session_task(&mut task, false);
        assert_eq!(task.status, TaskStatus::Completed);
        assert_eq!(task.end_time, original_end_time);
    }

    #[test]
    fn register_main_session_task() {
        let (task_id, abort_flag) = register_main_session_task("test query", None);
        assert!(task_id.starts_with('s'));
        assert!(!abort_flag.load(Ordering::Acquire));
    }

    #[test]
    fn register_main_session_task_with_existing_abort() {
        let existing = Arc::new(AtomicBool::new(true));
        let (_, abort_flag) = register_main_session_task("test query", Some(existing));
        assert!(abort_flag.load(Ordering::Acquire));
    }

    #[test]
    fn foreground_main_session_task() {
        let mut tasks = HashMap::new();
        tasks.insert("s_test".to_owned(), make_task());
        let found = foreground_main_session_task("s_test", &mut tasks);
        assert!(found);
        assert!(!tasks["s_test"].is_backgrounded);
    }
}
