#![allow(unused, dead_code, non_snake_case)]
//! Message builders for the tool execution pipeline.
//!
//! Extracted from `tool_execution_check.rs` to keep file sizes under 300 lines.

use serde_json::Value;

use super::tool_execution_types::MessageUpdateLazy;

// ---------------------------------------------------------------------------
// Message builders
// ---------------------------------------------------------------------------

pub fn validation_error_message(tool_name: &str, err: &str, tool_use_id: &str) -> Value {
    let _ = tool_name;
    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": format!("<tool_use_error>InputValidationError: {}</tool_use_error>", err),
            "is_error": true,
            "tool_use_id": tool_use_id,
        }],
        "toolUseResult": format!("InputValidationError: {}", err),
    })
}

pub fn permission_denied_message(tool_use_id: &str, error_msg: &str) -> Value {
    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": error_msg,
            "is_error": true,
            "tool_use_id": tool_use_id,
        }],
        "toolUseResult": format!("Error: {}", error_msg),
    })
}

pub fn build_tool_result_message(
    tool_use_id: &str,
    result_data: &Value,
    _processed_input: &Value,
    _tool_name: &str,
) -> Value {
    let content_str = match result_data {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    };

    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": content_str,
            "tool_use_id": tool_use_id,
        }],
    })
}

pub fn tool_execution_error_message(tool_use_id: &str, error: &str) -> Value {
    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": format!("<tool_use_error>{}</tool_use_error>", error),
            "is_error": true,
            "tool_use_id": tool_use_id,
        }],
        "toolUseResult": format!("Error: {}", error),
    })
}

pub fn hook_stopped_continuation_message(
    tool_name: &str,
    tool_use_id: &str,
    stop_reason: Option<&str>,
) -> Value {
    let msg = stop_reason.unwrap_or("Execution stopped by hook");
    serde_json::json!({
        "type": "attachment",
        "attachment": {
            "type": "hook_stopped_continuation",
            "message": msg,
            "hookName": format!("PreToolUse:{}", tool_name),
            "toolUseID": tool_use_id,
            "hookEvent": "PreToolUse",
        }
    })
}

pub fn progress_message(tool_use_id: &str, progress_data: &Value) -> Value {
    serde_json::json!({
        "type": "progress",
        "toolUseID": tool_use_id,
        "data": progress_data,
    })
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Hook info for timing display.
pub struct HookInfo {
    pub command: String,
    pub duration_ms: u64,
}

/// Check if a tool is an MCP tool.
pub fn is_mcp_tool(tool: &dyn crate::tool_def::ToolDef) -> bool {
    tool.mcp_info().is_some()
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn elapsed_since(start_ms: u64) -> u64 {
    now_ms().saturating_sub(start_ms)
}

/// Extension trait to get messages from context for image paste ID calculation.
pub trait ToolUseContextExt {
    fn messages_from_context(&self) -> Vec<Value>;
}

impl ToolUseContextExt for crate::tool_context::ToolUseContext {
    fn messages_from_context(&self) -> Vec<Value> {
        // The TS source reads toolUseContext.messages.
        // Our ToolUseContext doesn't carry messages yet.
        Vec::new()
    }
}
