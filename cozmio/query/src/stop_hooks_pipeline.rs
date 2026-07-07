//! Stop-hook pipeline: the main `handle_stop_hooks` orchestration.
//!
//! Split from `stop_hooks.rs` because the combined module exceeds 400 lines.
//! This file contains the top-level pipeline; `stop_hooks.rs` owns the
//! types, stubs, and configuration.

use std::time::Duration;

use super::stop_hooks::*;
use super::stop_hooks_stubs::*;

// ---------------------------------------------------------------------------
// Summary message builder
// ---------------------------------------------------------------------------

/// Build a summary system message describing what the stop hooks did.
fn create_stop_hook_summary_message(
    hook_count: usize,
    hook_infos: &[StopHookInfo],
    hook_errors: &[String],
    prevented_continuation: bool,
    stop_reason: &str,
    has_output: bool,
    _stop_hook_tool_use_id: &str,
) -> HookStreamMessage {
    let mut parts = Vec::new();

    parts.push(format!("{} stop hook(s) ran", hook_count));

    if prevented_continuation {
        parts.push(format!("Continuation prevented: {}", stop_reason));
    }

    if !hook_errors.is_empty() {
        parts.push(format!("{} error(s):", hook_errors.len()));
        for err in hook_errors {
            parts.push(format!("  - {}", err));
        }
    }

    // Per-hook timing
    for info in hook_infos {
        let mut line = format!("  {}", info.command);
        if let Some(prompt) = &info.prompt_text {
            line.push_str(&format!(" (prompt: {})", prompt));
        }
        if let Some(ms) = info.duration_ms {
            line.push_str(&format!(" [{}ms]", ms));
        }
        parts.push(line);
    }

    if has_output {
        parts.push("(hooks produced output)".to_string());
    }

    HookStreamMessage::SystemMessage {
        content: parts.join("\n"),
        level: "info".to_string(),
    }
}

/// Build the message for a blocking error from a stop hook.
fn get_stop_hook_message(error: &BlockingError) -> String {
    format!("Stop hook blocked: {}", error.blocking_error)
}

/// Build the message for a blocking error from a TaskCompleted hook.
fn get_task_completed_hook_message(error: &BlockingError) -> String {
    format!("TaskCompleted hook blocked: {}", error.blocking_error)
}

/// Build the message for a blocking error from a TeammateIdle hook.
fn get_teammate_idle_hook_message(error: &BlockingError) -> String {
    format!("TeammateIdle hook blocked: {}", error.blocking_error)
}

// ---------------------------------------------------------------------------
// Main stop-hook pipeline
// ---------------------------------------------------------------------------

/// Handle stop hooks: background bookkeeping + user-defined hooks.
///
/// This is the main entry point called at the end of each agent turn.
/// It:
/// 1. Saves cache-safe params for main-thread queries
/// 2. Runs job classification (for template jobs)
/// 3. Fires background tasks (prompt suggestion, memory extraction, auto-dream)
/// 4. Executes user-defined stop hooks from settings
/// 5. Runs TeammateIdle / TaskCompleted hooks for teammate agents
///
/// Returns a `StopHookPipelineResult` with all yielded messages and the
/// final `StopHookResult`.
pub async fn handle_stop_hooks(
    messages_for_query: &[serde_json::Value],
    assistant_messages: &[serde_json::Value],
    system_prompt: &str,
    user_context: &std::collections::HashMap<String, String>,
    system_context: &std::collections::HashMap<String, String>,
    tool_use_context: &ToolUseContext,
    query_source: &QuerySource,
    stop_hook_active: bool,
) -> StopHookPipelineResult {
    let _hook_start_time = std::time::Instant::now();

    let mut yielded: Vec<HookStreamMessage> = Vec::new();

    // Build the hook context
    let mut all_messages: Vec<serde_json::Value> = messages_for_query.to_vec();
    all_messages.extend(assistant_messages.to_vec());

    let stop_hook_context = ReplHookContext {
        messages: all_messages.clone(),
        system_prompt: system_prompt.to_string(),
        user_context: user_context.clone(),
        system_context: system_context.clone(),
        query_source: Some(query_source.to_string()),
    };

    // Only save params for main session queries -- subagents must not
    // overwrite.  Outside the prompt-suggestion gate: the REPL /btw
    // command and the side_question SDK control_request both read this
    // snapshot.
    if query_source.is_main_thread() {
        save_cache_safe_params(create_cache_safe_params(&stop_hook_context));
    }

    // Template job classification: when running as a dispatched job,
    // classify state after each turn.  Gate on repl_main_thread so
    // background forks don't pollute the timeline.
    if let Some(job_dir) = std::env::var_os("CLAUDE_JOB_DIR") {
        if *query_source == QuerySource::ReplMainThread && tool_use_context.agent_id.is_none() {
            let job_dir_str = job_dir.to_string_lossy().to_string();
            let turn_assistant_messages: Vec<serde_json::Value> = all_messages
                .iter()
                .filter(|m| {
                    m.get("type")
                        .and_then(|t| t.as_str())
                        .map_or(false, |t| t == "assistant")
                })
                .cloned()
                .collect();

            let result = tokio::time::timeout(
                Duration::from_secs(60),
                classify_and_write_state(&job_dir_str, &turn_assistant_messages),
            )
            .await;

            if let Err(_timeout) = result {
                // Classifier timed out -- proceed without blocking
            }
        }
    }

    // --bare / SIMPLE: skip background bookkeeping.  Scripted -p calls
    // don't want auto-memory or forked agents contending for resources
    // during shutdown.
    if !is_bare_mode() {
        if !is_env_defined_falsy("CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION") {
            let ctx = stop_hook_context.clone();
            tokio::spawn(async move {
                execute_prompt_suggestion(&ctx).await;
            });
        }

        if tool_use_context.agent_id.is_none() && is_extract_mode_active() {
            let ctx = stop_hook_context.clone();
            let append_fn = tool_use_context.append_system_message.clone();
            tokio::spawn(async move {
                execute_extract_memories(&ctx, append_fn.as_ref()).await;
            });
        }

        if tool_use_context.agent_id.is_none() {
            let ctx = stop_hook_context.clone();
            let append_fn = tool_use_context.append_system_message.clone();
            tokio::spawn(async move {
                execute_auto_dream(&ctx, append_fn.as_ref()).await;
            });
        }
    }

    // --- Execute user-defined stop hooks ---
    let mut blocking_errors: Vec<HookStreamMessage> = Vec::new();
    let mut prevented_continuation = false;
    let mut stop_reason = String::new();

    let config = StopHookConfig::default(); // TODO: read from settings
    let hook_results = execute_stop_hooks_from_config(
        &config,
        &tool_use_context.cancel_token,
        tool_use_context,
        &all_messages,
    )
    .await;

    let mut stop_hook_tool_use_id = String::new();
    let mut hook_count: usize = 0;
    let mut has_output = false;
    let mut hook_errors: Vec<String> = Vec::new();
    let mut hook_infos: Vec<StopHookInfo> = Vec::new();

    for result in hook_results {
        if let Some(msg) = &result.message {
            yielded.push(msg.clone());

            match msg {
                HookStreamMessage::Progress { tool_use_id, data } => {
                    stop_hook_tool_use_id = tool_use_id.clone();
                    hook_count += 1;
                    if let Some(cmd) = &data.command {
                        hook_infos.push(StopHookInfo {
                            command: cmd.clone(),
                            prompt_text: data.prompt_text.clone(),
                            duration_ms: None,
                        });
                    }
                }
                HookStreamMessage::Attachment(attachment) => match attachment {
                    HookAttachment::HookNonBlockingError {
                        stderr, exit_code, ..
                    } => {
                        let err_msg = stderr
                            .clone()
                            .unwrap_or_else(|| format!("Exit code {:?}", exit_code));
                        hook_errors.push(err_msg);
                        has_output = true;
                    }
                    HookAttachment::HookErrorDuringExecution { content, .. } => {
                        hook_errors.push(content.clone());
                        has_output = true;
                    }
                    HookAttachment::HookSuccess { stdout, stderr, .. } => {
                        let stdout_some = stdout.as_deref().map(|s| !s.trim().is_empty());
                        let stderr_some = stderr.as_deref().map(|s| !s.trim().is_empty());
                        if stdout_some == Some(true) || stderr_some == Some(true) {
                            has_output = true;
                        }
                    }
                    HookAttachment::HookStoppedContinuation { .. } => {}
                },
                _ => {}
            }
        }

        if let Some(err) = &result.blocking_error {
            let user_message = HookStreamMessage::UserMessage {
                content: get_stop_hook_message(err),
                is_meta: true,
            };
            blocking_errors.push(user_message.clone());
            yielded.push(user_message);
            has_output = true;
            hook_errors.push(err.blocking_error.clone());
        }

        if result.prevent_continuation {
            prevented_continuation = true;
            stop_reason = result
                .stop_reason
                .unwrap_or_else(|| "Stop hook prevented continuation".to_string());
            yielded.push(HookStreamMessage::Attachment(
                HookAttachment::HookStoppedContinuation {
                    message: stop_reason.clone(),
                    hook_name: "Stop".to_string(),
                    tool_use_id: stop_hook_tool_use_id.clone(),
                    hook_event: "Stop".to_string(),
                },
            ));
        }

        // Check if we were aborted during hook execution
        if tool_use_context.cancel_token.is_cancelled() {
            log_event(
                "tengu_pre_stop_hooks_cancelled",
                &serde_json::json!({
                    "queryChainId": tool_use_context.query_tracking.as_ref().map(|q| q.chain_id.as_str()).unwrap_or(""),
                    "queryDepth": tool_use_context.query_tracking.as_ref().map(|q| q.depth),
                }),
            );
            yielded.push(HookStreamMessage::UserMessage {
                content: "Interrupted".to_string(),
                is_meta: false,
            });
            return StopHookPipelineResult {
                yielded,
                result: StopHookResult {
                    blocking_errors: Vec::new(),
                    prevent_continuation: true,
                },
            };
        }
    }

    // Create summary system message if hooks ran
    if hook_count > 0 {
        let summary = create_stop_hook_summary_message(
            hook_count,
            &hook_infos,
            &hook_errors,
            prevented_continuation,
            &stop_reason,
            has_output,
            &stop_hook_tool_use_id,
        );
        yielded.push(summary);

        if !hook_errors.is_empty() {
            if let Some(add_notif) = &tool_use_context.add_notification {
                add_notif(NotificationRequest {
                    key: "stop-hook-error".to_string(),
                    text: "Stop hook error occurred".to_string(),
                    priority: NotificationPriority::Immediate,
                });
            }
        }
    }

    if prevented_continuation {
        return StopHookPipelineResult {
            yielded,
            result: StopHookResult {
                blocking_errors: Vec::new(),
                prevent_continuation: true,
            },
        };
    }

    if !blocking_errors.is_empty() {
        return StopHookPipelineResult {
            yielded,
            result: StopHookResult {
                blocking_errors,
                prevent_continuation: false,
            },
        };
    }

    // --- Teammate hooks ---
    if tool_use_context.agent_id.is_some() {
        let teammate_result = handle_teammate_hooks(tool_use_context, &mut yielded).await;
        if teammate_result.prevent_continuation || !teammate_result.blocking_errors.is_empty() {
            return StopHookPipelineResult {
                yielded,
                result: teammate_result,
            };
        }
    }

    // Suppress unused-variable warning for the parameter
    let _ = stop_hook_active;

    StopHookPipelineResult {
        yielded,
        result: StopHookResult {
            blocking_errors: Vec::new(),
            prevent_continuation: false,
        },
    }
}

// ---------------------------------------------------------------------------
// Teammate hooks (TaskCompleted + TeammateIdle)
// ---------------------------------------------------------------------------

/// Run TeammateIdle and TaskCompleted hooks for teammate agents.
async fn handle_teammate_hooks(
    tool_use_context: &ToolUseContext,
    yielded: &mut Vec<HookStreamMessage>,
) -> StopHookResult {
    let teammate_name = tool_use_context
        .agent_id
        .as_deref()
        .unwrap_or("")
        .to_string();
    let team_name = String::new(); // TODO: extract from agent context
    let permission_mode = tool_use_context.permission_mode.clone();

    let mut teammate_blocking_errors: Vec<HookStreamMessage> = Vec::new();
    let mut teammate_prevented_continuation = false;
    #[allow(unused_assignments)]
    let mut teammate_stop_reason: Option<String> = None;
    let mut teammate_hook_tool_use_id = String::new();

    // Run TaskCompleted hooks for in-progress tasks owned by this teammate.
    // TODO: wire to the real task list when available
    let in_progress_tasks: Vec<TaskInfo> = Vec::new(); // placeholder

    for task in &in_progress_tasks {
        let results = execute_task_completed_hooks(
            &task.id,
            &task.subject,
            task.description.as_deref(),
            &teammate_name,
            &team_name,
            &permission_mode,
            &tool_use_context.cancel_token,
        )
        .await;

        for result in results {
            if let Some(msg) = &result.message {
                if let HookStreamMessage::Progress { tool_use_id, .. } = msg {
                    teammate_hook_tool_use_id = tool_use_id.clone();
                }
                yielded.push(msg.clone());
            }

            if let Some(err) = &result.blocking_error {
                let user_message = HookStreamMessage::UserMessage {
                    content: get_task_completed_hook_message(err),
                    is_meta: true,
                };
                teammate_blocking_errors.push(user_message.clone());
                yielded.push(user_message);
            }

            if result.prevent_continuation {
                teammate_prevented_continuation = true;
                teammate_stop_reason =
                    Some(result.stop_reason.unwrap_or_else(|| {
                        "TaskCompleted hook prevented continuation".to_string()
                    }));
                yielded.push(HookStreamMessage::Attachment(
                    HookAttachment::HookStoppedContinuation {
                        message: teammate_stop_reason.clone().unwrap_or_default(),
                        hook_name: "TaskCompleted".to_string(),
                        tool_use_id: teammate_hook_tool_use_id.clone(),
                        hook_event: "TaskCompleted".to_string(),
                    },
                ));
            }

            if tool_use_context.cancel_token.is_cancelled() {
                return StopHookResult {
                    blocking_errors: Vec::new(),
                    prevent_continuation: true,
                };
            }
        }
    }

    // Run TeammateIdle hooks
    let idle_results = execute_teammate_idle_hooks(
        &teammate_name,
        &team_name,
        &permission_mode,
        &tool_use_context.cancel_token,
    )
    .await;

    for result in idle_results {
        if let Some(msg) = &result.message {
            if let HookStreamMessage::Progress { tool_use_id, .. } = msg {
                teammate_hook_tool_use_id = tool_use_id.clone();
            }
            yielded.push(msg.clone());
        }

        if let Some(err) = &result.blocking_error {
            let user_message = HookStreamMessage::UserMessage {
                content: get_teammate_idle_hook_message(err),
                is_meta: true,
            };
            teammate_blocking_errors.push(user_message.clone());
            yielded.push(user_message);
        }

        if result.prevent_continuation {
            teammate_prevented_continuation = true;
            teammate_stop_reason = Some(
                result
                    .stop_reason
                    .unwrap_or_else(|| "TeammateIdle hook prevented continuation".to_string()),
            );
            yielded.push(HookStreamMessage::Attachment(
                HookAttachment::HookStoppedContinuation {
                    message: teammate_stop_reason.clone().unwrap_or_default(),
                    hook_name: "TeammateIdle".to_string(),
                    tool_use_id: teammate_hook_tool_use_id.clone(),
                    hook_event: "TeammateIdle".to_string(),
                },
            ));
        }

        if tool_use_context.cancel_token.is_cancelled() {
            return StopHookResult {
                blocking_errors: Vec::new(),
                prevent_continuation: true,
            };
        }
    }

    if teammate_prevented_continuation {
        return StopHookResult {
            blocking_errors: Vec::new(),
            prevent_continuation: true,
        };
    }

    StopHookResult {
        blocking_errors: teammate_blocking_errors,
        prevent_continuation: false,
    }
}

// ---------------------------------------------------------------------------
// Task info (placeholder)
// ---------------------------------------------------------------------------

/// Minimal task info needed for TaskCompleted hook execution.
struct TaskInfo {
    id: String,
    subject: String,
    description: Option<String>,
}

// ---------------------------------------------------------------------------
// Hook executor stubs (TeammateIdle / TaskCompleted)
// ---------------------------------------------------------------------------

/// Execute TaskCompleted hooks for a specific task.
///
/// In the full implementation this spawns shell commands from
/// `settings.hooks.TaskCompleted` and collects their output.
async fn execute_task_completed_hooks(
    _task_id: &str,
    _task_subject: &str,
    _task_description: Option<&str>,
    _agent_name: &str,
    _team_name: &str,
    _permission_mode: &PermissionMode,
    _cancel_token: &CancellationToken,
) -> Vec<HookStepResult> {
    Vec::new()
}

/// Execute TeammateIdle hooks.
///
/// In the full implementation this spawns shell commands from
/// `settings.hooks.TeammateIdle` and collects their output.
async fn execute_teammate_idle_hooks(
    _agent_name: &str,
    _team_name: &str,
    _permission_mode: &PermissionMode,
    _cancel_token: &CancellationToken,
) -> Vec<HookStepResult> {
    Vec::new()
}

// ---------------------------------------------------------------------------
// Pipeline result
// ---------------------------------------------------------------------------

/// Result of the full stop-hook pipeline, including all yielded messages.
pub struct StopHookPipelineResult {
    /// All messages yielded during pipeline execution.
    pub yielded: Vec<HookStreamMessage>,
    /// The final stop-hook result.
    pub result: StopHookResult,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::stop_hooks::*;

    #[test]
    fn query_source_is_main_thread() {
        assert!(QuerySource::ReplMainThread.is_main_thread());
        assert!(QuerySource::Sdk.is_main_thread());
        assert!(!QuerySource::Subagent.is_main_thread());
        assert!(!QuerySource::SideQuestion.is_main_thread());
    }

    #[test]
    fn bare_mode_defaults_to_false() {
        assert!(!is_bare_mode());
    }

    #[test]
    fn stop_hook_info_default() {
        let info = StopHookInfo::default();
        assert!(info.command.is_empty());
        assert!(info.prompt_text.is_none());
        assert!(info.duration_ms.is_none());
    }

    #[test]
    fn blocking_error_message() {
        let err = BlockingError {
            blocking_error: "test error".to_string(),
        };
        assert_eq!(get_stop_hook_message(&err), "Stop hook blocked: test error");
    }

    #[test]
    fn task_completed_hook_message() {
        let err = BlockingError {
            blocking_error: "task failed".to_string(),
        };
        assert_eq!(
            get_task_completed_hook_message(&err),
            "TaskCompleted hook blocked: task failed"
        );
    }

    #[test]
    fn teammate_idle_hook_message() {
        let err = BlockingError {
            blocking_error: "idle blocked".to_string(),
        };
        assert_eq!(
            get_teammate_idle_hook_message(&err),
            "TeammateIdle hook blocked: idle blocked"
        );
    }

    #[test]
    fn cancellation_token_default_not_cancelled() {
        let token = CancellationToken::default();
        assert!(!token.is_cancelled());
    }

    #[test]
    fn cancellation_token_cancel_sets_flag() {
        let token = CancellationToken::new();
        token.cancel();
        assert!(token.is_cancelled());
    }

    #[test]
    fn cancellation_token_clone_shares_state() {
        let token = CancellationToken::new();
        let clone = token.clone();
        token.cancel();
        assert!(clone.is_cancelled());
    }

    #[test]
    fn query_source_display() {
        assert_eq!(QuerySource::ReplMainThread.to_string(), "repl_main_thread");
        assert_eq!(QuerySource::Sdk.to_string(), "sdk");
        assert_eq!(QuerySource::Subagent.to_string(), "subagent");
    }

    #[tokio::test]
    async fn handle_stop_hooks_empty_returns_ok() {
        let cancel = CancellationToken::new();
        let ctx = ToolUseContext {
            agent_id: None,
            agent_type: None,
            cancel_token: cancel,
            permission_mode: PermissionMode::Default,
            query_tracking: None,
            add_notification: None,
            append_system_message: None,
            get_app_state: None,
        };

        let result = handle_stop_hooks(
            &[],
            &[],
            "test system prompt",
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &ctx,
            &QuerySource::ReplMainThread,
            false,
        )
        .await;

        assert!(!result.result.prevent_continuation);
        assert!(result.result.blocking_errors.is_empty());
    }

    #[tokio::test]
    async fn handle_stop_hooks_subagent_skips_background() {
        let cancel = CancellationToken::new();
        let ctx = ToolUseContext {
            agent_id: Some("worker-1".to_string()),
            agent_type: Some("worker".to_string()),
            cancel_token: cancel,
            permission_mode: PermissionMode::Default,
            query_tracking: None,
            add_notification: None,
            append_system_message: None,
            get_app_state: None,
        };

        let result = handle_stop_hooks(
            &[],
            &[],
            "test system prompt",
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
            &ctx,
            &QuerySource::Subagent,
            false,
        )
        .await;

        assert!(!result.result.prevent_continuation);
    }
}
