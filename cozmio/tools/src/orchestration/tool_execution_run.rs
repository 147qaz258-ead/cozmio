#![allow(unused, dead_code, non_snake_case)]
//! Top-level tool-use dispatch: `run_tool_use`.
//!
//! Translated from claude-code `toolExecution.ts` (the `runToolUse` generator
//! and its immediate helpers).

use serde_json::Value;

use super::mcp_helpers::{
    get_mcp_server_base_url_from_tool_name, get_mcp_server_type, McpServerConnection,
};
use super::tool_execution_types::MessageUpdateLazy;
use super::tool_orchestration::ToolUseBlock;
use crate::permission::PermissionSet;
use crate::registry;
use crate::tool_context::ToolUseContext;
use crate::tool_def::{PermissionResult, ToolDef};

// ---------------------------------------------------------------------------
// run_tool_use
// ---------------------------------------------------------------------------

/// Dispatch a single tool call: find the tool, check abort, delegate to
/// `streamed_check_permissions_and_call_tool`, handle errors.
///
/// Faithfully translates the TS `runToolUse` async generator.
/// In TS this is an `AsyncGenerator<MessageUpdateLazy>`.
/// Here we return a single `MessageUpdateLazy` for simplicity.
pub async fn run_tool_use(
    tool_use: &ToolUseBlock,
    can_use_tool: &dyn Fn(&dyn ToolDef, &Value, &ToolUseContext) -> PermissionResult,
    tool_use_context: &ToolUseContext,
) -> MessageUpdateLazy {
    let tool_name = &tool_use.name;

    // TS: Try to find in the available tools.
    // TS: If not found, check if it's a deprecated tool being called by alias.
    // Our simplified version just looks up by name.
    let tool = find_tool_by_name(tool_use_context, tool_name);

    // Check if the tool exists.
    let Some(tool) = tool else {
        return MessageUpdateLazy {
            message: Some(tool_not_found_message(tool_name, &tool_use.id)),
            context_modifier: None,
        };
    };

    // TS: Check abort (abortController.signal.aborted).
    // Our ToolUseContext doesn't carry an abort signal yet.
    // When added, this would yield a cancellation message.

    // Delegate to the full permission + execution pipeline.
    streamed_check_permissions_and_call_tool(
        tool,
        &tool_use.id,
        &tool_use.input,
        tool_use_context,
        can_use_tool,
    )
    .await
}

// ---------------------------------------------------------------------------
// streamed_check_permissions_and_call_tool
// ---------------------------------------------------------------------------

/// Bridge the async execution into a collected result.
///
/// In the TS source this creates a `Stream<MessageUpdateLazy>` and feeds
/// results + errors into it from `checkPermissionsAndCallTool`. Since Rust
/// doesn't have the same stream primitive, we simply await the inner call.
async fn streamed_check_permissions_and_call_tool(
    tool: &dyn ToolDef,
    tool_use_id: &str,
    input: &Value,
    tool_use_context: &ToolUseContext,
    can_use_tool: &dyn Fn(&dyn ToolDef, &Value, &ToolUseContext) -> PermissionResult,
) -> MessageUpdateLazy {
    match super::tool_execution_check::check_permissions_and_call_tool(
        tool,
        tool_use_id,
        input,
        tool_use_context,
        can_use_tool,
    )
    .await
    {
        Ok(updates) => {
            // Merge updates into a single MessageUpdateLazy.
            // In the TS source each update is yielded individually; here we
            // collect the last message and any context modifier.
            let mut last_message = None;
            let mut context_modifier = None;
            for update in updates {
                if update.message.is_some() {
                    last_message = update.message;
                }
                if update.context_modifier.is_some() {
                    context_modifier = update.context_modifier;
                }
            }
            MessageUpdateLazy {
                message: last_message,
                context_modifier,
            }
        }
        Err(error_msg) => MessageUpdateLazy {
            message: Some(tool_error_message(tool.name(), &error_msg, tool_use_id)),
            context_modifier: None,
        },
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Find a tool by name from the same registry/profile path that builds the
/// model-visible pool.
fn find_tool_by_name(ctx: &ToolUseContext, name: &str) -> Option<&'static dyn ToolDef> {
    registry::executable_tool_def_for_permissions(name, permission_set_from_context(ctx))
}

fn permission_set_from_context(ctx: &ToolUseContext) -> PermissionSet {
    match ctx
        .permission_context
        .as_ref()
        .map(|permission| permission.permission_mode.as_str())
    {
        Some("readonly" | "read_only") => PermissionSet::read_only(),
        Some("full" | "auto" | "autoaccept") => PermissionSet::full(),
        _ => PermissionSet::default(),
    }
}

fn tool_not_found_message(tool_name: &str, tool_use_id: &str) -> Value {
    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": format!("<tool_use_error>Error: No such tool available: {}</tool_use_error>", tool_name),
            "is_error": true,
            "tool_use_id": tool_use_id,
        }],
        "toolUseResult": format!("Error: No such tool available: {}", tool_name),
    })
}

fn tool_error_message(tool_name: &str, error: &str, tool_use_id: &str) -> Value {
    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": format!("<tool_use_error>Error calling tool ({}): {}</tool_use_error>", tool_name, error),
            "is_error": true,
            "tool_use_id": tool_use_id,
        }],
        "toolUseResult": format!("Error calling tool ({}): {}", tool_name, error),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn run_tool_use_uses_registry_lookup_for_known_tool() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let ctx = ToolUseContext::new(tmp.path().to_path_buf());
        let block = ToolUseBlock {
            id: "call-1".to_string(),
            name: "read".to_string(),
            input: serde_json::json!({}),
        };

        let update = run_tool_use(
            &block,
            &|_tool: &dyn ToolDef, _input: &Value, _ctx: &ToolUseContext| PermissionResult::Allow,
            &ctx,
        )
        .await;
        let message = serde_json::to_string(&update.message).expect("serialize message");

        assert!(
            !message.contains("No such tool available"),
            "registered tool should not take the not-found path: {message}"
        );
        assert!(
            message.contains("path is required") || message.contains("invalid_argument"),
            "read should be found and fail on its missing required input: {message}"
        );
    }
}
