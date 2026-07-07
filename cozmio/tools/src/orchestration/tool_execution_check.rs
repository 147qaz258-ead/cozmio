#![allow(unused, dead_code, non_snake_case)]
//! Permission checking and tool execution pipeline.
//!
//! Translated from claude-code `toolExecution.ts`
//! (`checkPermissionsAndCallTool` -- the main pipeline function).

use serde_json::Value;

use super::tool_execution_helpers::{
    build_tool_attributes, get_next_image_paste_id, strip_simulated_sed_edit,
};
use super::tool_execution_messages::{
    self, elapsed_since, hook_stopped_continuation_message, is_mcp_tool, now_ms, progress_message,
    validation_error_message, HookInfo, ToolUseContextExt,
};
use super::tool_execution_types::{
    decision_reason_to_otel_source, ContextModifier, MessageUpdateLazy,
    HOOK_TIMING_DISPLAY_THRESHOLD_MS, SLOW_PHASE_LOG_THRESHOLD_MS,
};
use super::tool_hooks;
use super::tool_hooks_pre::PreHookResult;
use crate::tool_context::ToolUseContext;
use crate::tool_def::ToolDef;

// ---------------------------------------------------------------------------
// check_permissions_and_call_tool
// ---------------------------------------------------------------------------

/// Full permission + execution pipeline for a single tool call.
pub async fn check_permissions_and_call_tool(
    tool: &dyn ToolDef,
    tool_use_id: &str,
    input: &Value,
    tool_use_context: &ToolUseContext,
    can_use_tool: &dyn Fn(
        &dyn ToolDef,
        &Value,
        &ToolUseContext,
    ) -> crate::tool_def::PermissionResult,
) -> Result<Vec<MessageUpdateLazy>, String> {
    let mut resulting_messages: Vec<MessageUpdateLazy> = Vec::new();
    let mut processed_input = input.clone();

    // 1. Input validation
    if let Err(err_msg) = tool.validate_input(input, tool_use_context) {
        return Ok(vec![MessageUpdateLazy {
            message: Some(validation_error_message(tool.name(), &err_msg, tool_use_id)),
            context_modifier: None,
        }]);
    }

    // 2. Strip _simulatedSedEdit from Bash input
    if tool.name() == cozmio_core::constants::tools::BASH_TOOL_NAME {
        strip_simulated_sed_edit(&mut processed_input);
    }

    // 3. Backfill observable input (ToolDef doesn't have this method yet)
    let call_input = processed_input.clone();

    // 4. Pre-tool hooks
    let mut should_prevent_continuation = false;
    let mut stop_reason: Option<String> = None;
    let mut hook_permission_result: Option<Value> = None;
    let mut pre_tool_hook_infos: Vec<HookInfo> = Vec::new();
    let pre_tool_hook_start = now_ms();

    let pre_hook_results = tool_hooks::run_pre_tool_use_hooks(
        tool_use_context,
        tool,
        &processed_input,
        tool_use_id,
        "",
        None,
        None,
        None,
    )
    .await;

    for result in &pre_hook_results {
        match result {
            PreHookResult::Message(msg) => {
                if msg.get("type").and_then(|v| v.as_str()) == Some("progress") {
                    resulting_messages.push(MessageUpdateLazy {
                        message: Some(progress_message(tool_use_id, msg)),
                        context_modifier: None,
                    });
                } else {
                    resulting_messages.push(MessageUpdateLazy {
                        message: Some(msg.clone()),
                        context_modifier: None,
                    });
                    if let Some(att) = msg.get("attachment") {
                        if att.get("command").is_some() && att.get("durationMs").is_some() {
                            pre_tool_hook_infos.push(HookInfo {
                                command: att
                                    .get("command")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string(),
                                duration_ms: att
                                    .get("durationMs")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(0),
                            });
                        }
                    }
                }
            }
            PreHookResult::HookPermissionResult(perm) => {
                hook_permission_result = Some(perm.clone());
            }
            PreHookResult::HookUpdatedInput(updated) => {
                processed_input = updated.clone();
            }
            PreHookResult::PreventContinuation => {
                should_prevent_continuation = true;
            }
            PreHookResult::StopReason(reason) => {
                stop_reason = Some(reason.clone());
            }
            PreHookResult::AdditionalContext(msg) => {
                resulting_messages.push(MessageUpdateLazy {
                    message: Some(msg.clone()),
                    context_modifier: None,
                });
            }
            PreHookResult::Stop => {
                return Ok(resulting_messages);
            }
        }
    }

    let _pre_tool_hook_duration_ms = elapsed_since(pre_tool_hook_start);

    // 5. Permission decision
    let resolved = tool_hooks::resolve_hook_permission_decision(
        hook_permission_result.as_ref(),
        tool,
        &processed_input,
        tool_use_context,
        can_use_tool,
    )
    .await;

    let permission_behavior = resolved.behavior.clone();
    processed_input = resolved.input;
    let permission_decision = resolved.decision;

    // 6. Permission denied path
    if permission_behavior != "allow" {
        let error_msg = permission_decision
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Permission denied")
            .to_string();

        let msg = if should_prevent_continuation && error_msg.is_empty() {
            format!(
                "Execution stopped by PreToolUse hook{}",
                stop_reason
                    .as_ref()
                    .map(|r| format!(": {}", r))
                    .unwrap_or_default()
            )
        } else {
            error_msg
        };

        resulting_messages.push(MessageUpdateLazy {
            message: Some(tool_execution_messages::permission_denied_message(
                tool_use_id,
                &msg,
            )),
            context_modifier: None,
        });

        return Ok(resulting_messages);
    }

    // 7. Use updated input from permissions if provided
    if let Some(updated) = permission_decision.get("updatedInput") {
        processed_input = updated.clone();
    }

    // 8. Tool execution
    let start_time = now_ms();
    let _tool_attributes = build_tool_attributes(tool.name(), &processed_input);
    let execution_result = tool.execute(tool_use_context, &call_input);

    match execution_result {
        Ok(result_data) => {
            let _duration_ms = elapsed_since(start_time);
            let tool_result = tool_execution_messages::build_tool_result_message(
                tool_use_id,
                &result_data,
                &processed_input,
                tool.name(),
            );
            let context_modifier = None;

            resulting_messages.push(MessageUpdateLazy {
                message: Some(tool_result),
                context_modifier,
            });

            // 9. Post-tool hooks (success path)
            let mut hook_results: Vec<MessageUpdateLazy> = Vec::new();
            let mut post_tool_hook_infos: Vec<HookInfo> = Vec::new();
            let post_tool_hook_start = now_ms();

            let post_hook_results = tool_hooks::run_post_tool_use_hooks(
                tool_use_context,
                tool,
                tool_use_id,
                "",
                &processed_input,
                &result_data,
                None,
                None,
                None,
            )
            .await;

            for hook_result in &post_hook_results {
                if !is_mcp_tool(tool) {
                    resulting_messages.push(hook_result.clone());
                    if let Some(ref msg) = hook_result.message {
                        if msg.get("type").and_then(|v| v.as_str()) == Some("attachment") {
                            if let Some(att) = msg.get("attachment") {
                                if att.get("command").is_some() && att.get("durationMs").is_some() {
                                    post_tool_hook_infos.push(HookInfo {
                                        command: att
                                            .get("command")
                                            .and_then(|v| v.as_str())
                                            .unwrap_or("")
                                            .to_string(),
                                        duration_ms: att
                                            .get("durationMs")
                                            .and_then(|v| v.as_u64())
                                            .unwrap_or(0),
                                    });
                                }
                            }
                        }
                    }
                } else {
                    hook_results.push(hook_result.clone());
                }
            }

            let _post_tool_hook_duration_ms = elapsed_since(post_tool_hook_start);

            // 10. Prevent continuation after success
            if should_prevent_continuation {
                resulting_messages.push(MessageUpdateLazy {
                    message: Some(hook_stopped_continuation_message(
                        tool.name(),
                        tool_use_id,
                        stop_reason.as_deref(),
                    )),
                    context_modifier: None,
                });
            }

            for hook_result in hook_results {
                resulting_messages.push(hook_result);
            }

            Ok(resulting_messages)
        }
        Err(tool_error) => {
            let _duration_ms = elapsed_since(start_time);
            let error_str = tool_error.to_string();

            let failure_hook_messages = tool_hooks::run_post_tool_use_failure_hooks(
                tool_use_context,
                tool,
                tool_use_id,
                "",
                &processed_input,
                &error_str,
                None,
                None,
                None,
                None,
            )
            .await;

            let mut error_messages = vec![MessageUpdateLazy {
                message: Some(tool_execution_messages::tool_execution_error_message(
                    tool_use_id,
                    &error_str,
                )),
                context_modifier: None,
            }];
            error_messages.extend(failure_hook_messages);

            Ok(error_messages)
        }
    }
}
