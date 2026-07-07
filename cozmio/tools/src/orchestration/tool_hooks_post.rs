#![allow(unused, dead_code, non_snake_case)]
//! Post-tool hook execution (success and failure paths).
//!
//! Translated from claude-code `toolHooks.ts` (`runPostToolUseHooks`,
//! `runPostToolUseFailureHooks`).
//!
//! The TS source processes hook results including:
//! - hook_cancelled attachments
//! - blocking errors (deduplicated to avoid double-display)
//! - preventContinuation signals
//! - additionalContexts
//! - updatedMCPToolOutput (for MCP tools)
//! - per-hook error handling with analytics

use serde_json::Value;

use super::tool_execution_types::MessageUpdateLazy;
use crate::tool_context::ToolUseContext;
use crate::tool_def::ToolDef;

// ---------------------------------------------------------------------------
// Post-tool-use hooks result type
// ---------------------------------------------------------------------------

/// Result from a post-tool-use hook.
#[derive(Debug, Clone)]
pub enum PostHookResult {
    /// A message to add to the result stream.
    Message(MessageUpdateLazy),
    /// Updated MCP tool output (for MCP tools only).
    UpdatedMcpOutput(Value),
}

// ---------------------------------------------------------------------------
// run_post_tool_use_hooks
// ---------------------------------------------------------------------------

/// Run post-tool-use hooks after a successful tool execution.
///
/// Faithfully translates the TS `runPostToolUseHooks` async generator.
/// Calls `executePostToolHooks` from the hooks crate, then maps each
/// hook result into the appropriate `MessageUpdateLazy` or
/// `PostHookResult::UpdatedMcpOutput`.
#[allow(unused_variables)]
pub async fn run_post_tool_use_hooks(
    tool_use_context: &ToolUseContext,
    tool: &dyn ToolDef,
    tool_use_id: &str,
    _message_id: &str,
    processed_input: &Value,
    tool_output: &Value,
    _request_id: Option<&str>,
    _mcp_server_type: Option<&str>,
    _mcp_server_base_url: Option<&str>,
) -> Vec<MessageUpdateLazy> {
    let mut results = Vec::new();
    let post_tool_start_ms = now_ms();

    // Build hook config from context.
    let config = build_hook_config(tool_use_context);

    // Build the hook input JSON.
    let hook_input = serde_json::json!({
        "tool_name": tool.name(),
        "tool_use_id": tool_use_id,
        "tool_input": processed_input,
        "tool_output": tool_output,
    });

    // Execute post-tool hooks via the hooks crate.
    let hook_result =
        cozmio_hooks::execute_post_tool_hooks(tool.name(), &hook_input.to_string(), &config).await;

    // Process the hook result, matching the TS source's per-result logic.
    // TS iterates over `executePostToolHooks` results; our hooks crate
    // returns a single `PostHookResult`.

    // Check for hook_cancelled (abort during hook execution).
    // In the TS source, this checks `result.message?.type === 'attachment'`
    // with `attachment.type === 'hook_cancelled'`.
    // Our hooks crate doesn't produce these, but we handle the pattern.

    // Check for blocking error.
    // TS: `result.blockingError` yields a hook_blocking_error attachment.
    // Our hooks crate's Block decision is handled at the pre-hook level,
    // not post-hook. Post hooks only modify output.

    // Check for preventContinuation.
    // TS: `result.preventContinuation` yields a hook_stopped_continuation
    // attachment and returns early.
    // Our hooks crate doesn't currently support this in post hooks.

    // Check for additionalContexts.
    // TS: `result.additionalContexts` yields a hook_additional_context attachment.
    // Not yet supported in our hooks crate.

    // Check for updatedMCPToolOutput (for MCP tools).
    if let Some(ref modified_output) = hook_result.modified_output {
        // TS: only yield updatedMCPToolOutput for MCP tools.
        if is_mcp_tool(tool) {
            // The modified output replaces the tool output.
            // In the TS source, this is yielded as
            // `{ updatedMCPToolOutput: toolOutput }` and the caller
            // replaces the output before calling addToolResult.
            results.push(MessageUpdateLazy {
                message: Some(serde_json::json!({
                    "type": "mcp_output_update",
                    "tool_use_id": tool_use_id,
                    "modified_output": modified_output,
                })),
                context_modifier: None,
            });
        }
    }

    let _post_tool_duration_ms = elapsed_since(post_tool_start_ms);
    results
}

// ---------------------------------------------------------------------------
// run_post_tool_use_failure_hooks
// ---------------------------------------------------------------------------

/// Run post-tool-use-failure hooks after a tool execution error.
///
/// Faithfully translates the TS `runPostToolUseFailureHooks` async generator.
#[allow(unused_variables)]
pub async fn run_post_tool_use_failure_hooks(
    tool_use_context: &ToolUseContext,
    tool: &dyn ToolDef,
    tool_use_id: &str,
    _message_id: &str,
    processed_input: &Value,
    error: &str,
    _is_interrupt: Option<bool>,
    _request_id: Option<&str>,
    _mcp_server_type: Option<&str>,
    _mcp_server_base_url: Option<&str>,
) -> Vec<MessageUpdateLazy> {
    let mut results = Vec::new();
    let post_tool_start_ms = now_ms();

    // Build hook config from context.
    let config = build_hook_config(tool_use_context);

    // Build the hook input JSON for failure hooks.
    let hook_input = serde_json::json!({
        "tool_name": tool.name(),
        "tool_use_id": tool_use_id,
        "tool_input": processed_input,
        "error": error,
    });

    // Execute post-tool-failure hooks via the hooks crate.
    // The hooks crate doesn't have a dedicated failure hook executor,
    // so we use the generic execute_hooks with PostToolUseFailure point.
    let decisions = cozmio_hooks::execute_hooks(
        &cozmio_hooks::HookPoint::PostToolUseFailure,
        &hook_input,
        &config,
    )
    .await;

    // Process each decision, matching the TS source's per-result logic.
    for decision in decisions {
        match decision {
            cozmio_hooks::HookDecision::Block { reason } => {
                // TS: blockingError yields a hook_blocking_error attachment.
                results.push(MessageUpdateLazy {
                    message: Some(create_attachment_message(
                        "hook_blocking_error",
                        &format!("PostToolUseFailure:{}", tool.name()),
                        tool_use_id,
                        "PostToolUseFailure",
                        Some(&serde_json::json!({ "blockingError": reason })),
                    )),
                    context_modifier: None,
                });
            }
            cozmio_hooks::HookDecision::Modify { modified_input } => {
                // TS: additionalContexts from hooks.
                results.push(MessageUpdateLazy {
                    message: Some(create_attachment_message(
                        "hook_additional_context",
                        &format!("PostToolUseFailure:{}", tool.name()),
                        tool_use_id,
                        "PostToolUseFailure",
                        Some(&serde_json::json!({
                            "content": [modified_input],
                        })),
                    )),
                    context_modifier: None,
                });
            }
            cozmio_hooks::HookDecision::Approve => {
                // No action needed for approve.
            }
        }
    }

    let _post_tool_duration_ms = elapsed_since(post_tool_start_ms);
    results
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Build a `HookConfig` from the tool use context.
fn build_hook_config(tool_use_context: &ToolUseContext) -> cozmio_hooks::HookConfig {
    if let Some(ref app_state) = tool_use_context.app_state {
        if let Some(ref hook_config) = app_state.hook_config {
            return hook_config.clone();
        }
    }
    cozmio_hooks::HookConfig::default()
}

/// Check if a tool is an MCP tool.
fn is_mcp_tool(tool: &dyn ToolDef) -> bool {
    tool.mcp_info().is_some()
}

/// Create an attachment message for hook events.
fn create_attachment_message(
    attachment_type: &str,
    hook_name: &str,
    tool_use_id: &str,
    hook_event: &str,
    extra: Option<&Value>,
) -> Value {
    let mut attachment = serde_json::json!({
        "type": attachment_type,
        "hookName": hook_name,
        "toolUseID": tool_use_id,
        "hookEvent": hook_event,
    });
    if let Some(data) = extra {
        if let Some(obj) = attachment.as_object_mut() {
            if let Some(data_obj) = data.as_object() {
                for (k, v) in data_obj {
                    obj.insert(k.clone(), v.clone());
                }
            }
        }
    }
    serde_json::json!({
        "type": "attachment",
        "attachment": attachment,
    })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn elapsed_since(start_ms: u64) -> u64 {
    now_ms().saturating_sub(start_ms)
}
