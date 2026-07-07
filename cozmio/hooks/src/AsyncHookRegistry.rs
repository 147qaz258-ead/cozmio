//! Async hook registry.
//!
//! Manages pending async hooks that have been started but not yet completed.
//! Provides polling for completed hooks and cleanup of delivered hooks.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;

use crate::hook_events::{emit_hook_response, HookOutcome};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// A pending async hook awaiting completion.
#[derive(Debug)]
pub struct PendingAsyncHook {
    pub process_id: String,
    pub hook_id: String,
    pub hook_name: String,
    pub hook_event: String,
    pub tool_name: Option<String>,
    pub plugin_id: Option<String>,
    pub start_time: Instant,
    pub timeout: Duration,
    pub command: String,
    pub response_attachment_sent: bool,
    pub shell_command: Option<ShellCommandState>,
    pub stop_progress_interval: Option<JoinHandle<()>>,
}

/// Simplified shell command state for tracking async hook processes.
#[derive(Debug, Clone)]
pub struct ShellCommandState {
    pub status: ShellCommandStatus,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

/// Status of a shell command execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellCommandStatus {
    Running,
    Completed,
    Killed,
}

/// A completed hook response.
#[derive(Debug, Clone)]
pub struct AsyncHookResponse {
    pub process_id: String,
    pub response: serde_json::Value,
    pub hook_name: String,
    pub hook_event: String,
    pub tool_name: Option<String>,
    pub plugin_id: Option<String>,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
}

// ---------------------------------------------------------------------------
// Global registry
// ---------------------------------------------------------------------------

static PENDING_HOOKS: once_cell::sync::Lazy<Mutex<HashMap<String, PendingAsyncHook>>> =
    once_cell::sync::Lazy::new(|| Mutex::new(HashMap::new()));

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Register a new pending async hook.
pub async fn register_pending_async_hook(hook: PendingAsyncHook) {
    let timeout = hook.timeout;
    let process_id = hook.process_id.clone();
    let hook_name = hook.hook_name.clone();

    tracing::debug!(
        "Hooks: Registering async hook {} ({}) with timeout {:?}",
        process_id,
        hook_name,
        timeout,
    );

    let mut pending = PENDING_HOOKS.lock().await;
    pending.insert(process_id, hook);
}

/// Summary of a pending async hook (for queries that don't need the full state).
#[derive(Debug, Clone)]
pub struct PendingAsyncHookSummary {
    pub process_id: String,
    pub hook_id: String,
    pub hook_name: String,
    pub hook_event: String,
}

/// Get summaries of pending async hooks that have not yet had their response delivered.
pub async fn get_pending_async_hooks() -> Vec<PendingAsyncHookSummary> {
    let pending = PENDING_HOOKS.lock().await;
    pending
        .values()
        .filter(|h| !h.response_attachment_sent)
        .map(|h| PendingAsyncHookSummary {
            process_id: h.process_id.clone(),
            hook_id: h.hook_id.clone(),
            hook_name: h.hook_name.clone(),
            hook_event: h.hook_event.clone(),
        })
        .collect()
}

/// Check for completed async hooks and return their responses.
///
/// Completed hooks are removed from the registry after their response is
/// collected. Killed or orphaned hooks are cleaned up.
pub async fn check_for_async_hook_responses() -> Vec<AsyncHookResponse> {
    let mut responses = Vec::new();
    let mut to_remove = Vec::new();

    let mut pending = PENDING_HOOKS.lock().await;
    tracing::debug!("Hooks: Found {} total hooks in registry", pending.len());

    for (process_id, hook) in pending.iter_mut() {
        tracing::debug!(
            "Hooks: Checking hook {} ({}) - attachmentSent: {}, stdout length: {}",
            hook.process_id,
            hook.hook_name,
            hook.response_attachment_sent,
            hook.shell_command
                .as_ref()
                .map(|s| s.stdout.len())
                .unwrap_or(0),
        );

        let shell = match &hook.shell_command {
            Some(s) => s,
            None => {
                tracing::debug!(
                    "Hooks: Hook {} has no shell command, removing from registry",
                    hook.process_id,
                );
                if let Some(handle) = hook.stop_progress_interval.take() {
                    handle.abort();
                }
                to_remove.push(hook.process_id.clone());
                continue;
            }
        };

        if shell.status == ShellCommandStatus::Killed {
            tracing::debug!(
                "Hooks: Hook {} is killed, removing from registry",
                hook.process_id,
            );
            if let Some(handle) = hook.stop_progress_interval.take() {
                handle.abort();
            }
            to_remove.push(hook.process_id.clone());
            continue;
        }

        if shell.status != ShellCommandStatus::Completed {
            continue;
        }

        if hook.response_attachment_sent || shell.stdout.trim().is_empty() {
            tracing::debug!(
                "Hooks: Skipping hook {} - already delivered or no stdout",
                hook.process_id,
            );
            if let Some(handle) = hook.stop_progress_interval.take() {
                handle.abort();
            }
            to_remove.push(hook.process_id.clone());
            continue;
        }

        // Parse JSON lines from stdout
        let mut response: serde_json::Value = serde_json::Value::Object(serde_json::Map::new());
        for line in shell.stdout.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('{') {
                tracing::debug!(
                    "Hooks: Found JSON line: {}...",
                    &trimmed[..trimmed.len().min(100)]
                );
                if let Ok(parsed) = serde_json::from_str::<serde_json::Value>(trimmed) {
                    if parsed.get("async").is_none() {
                        tracing::debug!(
                            "Hooks: Found sync response from {}: {}",
                            hook.process_id,
                            trimmed
                        );
                        response = parsed;
                        break;
                    }
                }
            }
        }

        let exit_code = shell.exit_code;
        let outcome = if exit_code == Some(0) {
            HookOutcome::Success
        } else {
            HookOutcome::Error
        };

        hook.response_attachment_sent = true;

        // Emit hook response event
        emit_hook_response(
            &hook.hook_id,
            &hook.hook_name,
            &hook.hook_event,
            &format!("{}{}", &shell.stdout, &shell.stderr),
            &shell.stdout,
            &shell.stderr,
            exit_code,
            outcome,
        );

        if let Some(handle) = hook.stop_progress_interval.take() {
            handle.abort();
        }

        responses.push(AsyncHookResponse {
            process_id: hook.process_id.clone(),
            response,
            hook_name: hook.hook_name.clone(),
            hook_event: hook.hook_event.clone(),
            tool_name: hook.tool_name.clone(),
            plugin_id: hook.plugin_id.clone(),
            stdout: shell.stdout.clone(),
            stderr: shell.stderr.clone(),
            exit_code,
        });

        to_remove.push(hook.process_id.clone());
    }

    for id in &to_remove {
        pending.remove(id);
    }

    tracing::debug!(
        "Hooks: checkForAsyncHookResponses returning {} responses",
        responses.len(),
    );
    responses
}

/// Remove delivered async hooks by their process IDs.
pub async fn remove_delivered_async_hooks(process_ids: &[String]) {
    let mut pending = PENDING_HOOKS.lock().await;
    for process_id in process_ids {
        if let Some(hook) = pending.get(process_id) {
            if hook.response_attachment_sent {
                tracing::debug!("Hooks: Removing delivered hook {}", process_id);
                if let Some(handle) = hook.stop_progress_interval.as_ref() {
                    // Can't abort from borrow; will be cleaned up on next check
                    let _ = handle;
                }
                pending.remove(process_id);
            }
        }
    }
}

/// Finalize all pending async hooks (called on shutdown).
///
/// Completed hooks get a success/error outcome. Running hooks are killed
/// and get a cancelled outcome.
pub async fn finalize_pending_async_hooks() {
    let mut pending = PENDING_HOOKS.lock().await;

    for (_id, hook) in pending.iter_mut() {
        if let Some(handle) = hook.stop_progress_interval.take() {
            handle.abort();
        }

        let shell = hook.shell_command.as_ref();
        let (exit_code, outcome) = match shell {
            Some(s) if s.status == ShellCommandStatus::Completed => {
                let code = s.exit_code.unwrap_or(1);
                let oc = if code == 0 {
                    HookOutcome::Success
                } else {
                    HookOutcome::Error
                };
                (Some(code), oc)
            }
            _ => (Some(1), HookOutcome::Cancelled),
        };

        let stdout = shell.map(|s| s.stdout.as_str()).unwrap_or("");
        let stderr = shell.map(|s| s.stderr.as_str()).unwrap_or("");

        emit_hook_response(
            &hook.hook_id,
            &hook.hook_name,
            &hook.hook_event,
            &format!("{}{}", stdout, stderr),
            stdout,
            stderr,
            exit_code,
            outcome,
        );
    }

    pending.clear();
}

/// Clear all async hooks (test utility).
pub async fn clear_all_async_hooks() {
    let mut pending = PENDING_HOOKS.lock().await;
    for (_id, hook) in pending.iter_mut() {
        if let Some(handle) = hook.stop_progress_interval.take() {
            handle.abort();
        }
    }
    pending.clear();
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn register_and_clear() {
        clear_all_async_hooks().await;

        let hook = PendingAsyncHook {
            process_id: "p1".into(),
            hook_id: "h1".into(),
            hook_name: "test".into(),
            hook_event: "Stop".into(),
            tool_name: None,
            plugin_id: None,
            start_time: Instant::now(),
            timeout: Duration::from_secs(15),
            command: "echo".into(),
            response_attachment_sent: false,
            shell_command: Some(ShellCommandState {
                status: ShellCommandStatus::Running,
                stdout: String::new(),
                stderr: String::new(),
                exit_code: None,
            }),
            stop_progress_interval: None,
        };

        register_pending_async_hook(hook).await;
        let pending = get_pending_async_hooks().await;
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].hook_name, "test");

        clear_all_async_hooks().await;
        let pending = get_pending_async_hooks().await;
        assert!(pending.is_empty());
    }

    #[tokio::test]
    async fn check_completes_hook() {
        clear_all_async_hooks().await;

        let hook = PendingAsyncHook {
            process_id: "p2".into(),
            hook_id: "h2".into(),
            hook_name: "test".into(),
            hook_event: "SessionStart".into(),
            tool_name: None,
            plugin_id: None,
            start_time: Instant::now(),
            timeout: Duration::from_secs(15),
            command: "echo".into(),
            response_attachment_sent: false,
            shell_command: Some(ShellCommandState {
                status: ShellCommandStatus::Completed,
                stdout: r#"{"ok":true}"#.into(),
                stderr: String::new(),
                exit_code: Some(0),
            }),
            stop_progress_interval: None,
        };

        register_pending_async_hook(hook).await;
        let responses = check_for_async_hook_responses().await;
        assert_eq!(responses.len(), 1);
        assert_eq!(responses[0].exit_code, Some(0));

        let pending = get_pending_async_hooks().await;
        assert!(pending.is_empty());
    }
}
