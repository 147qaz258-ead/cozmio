use once_cell::sync::Lazy;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{ToolContext, ToolError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolExecutionKind {
    Http,
    InProcess,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolCapability {
    Read,
    Write,
    Agent,
}

/// Result of a permission check for a tool invocation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum PermissionResult {
    Allow,
    Deny { reason: String },
    Ask { message: String },
}

/// MCP server provenance for a tool registered from an MCP server.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpInfo {
    pub server_name: String,
    pub tool_name: String,
}

#[derive(Debug, Clone)]
pub struct BuiltTool {
    pub name: &'static str,
    pub description: &'static str,
    pub spec: Value,
    pub execution: ToolExecutionKind,
    pub capability: ToolCapability,
    pub model_visible: bool,
    pub is_concurrency_safe: bool,
    pub is_read_only: bool,
}

impl BuiltTool {
    pub fn is_write(&self) -> bool {
        self.capability == ToolCapability::Write
    }
}

pub trait ToolDef: Send + Sync {
    fn name(&self) -> &'static str;
    fn description(&self) -> &'static str;
    fn spec(&self) -> &'static Lazy<Value>;
    fn execution(&self) -> ToolExecutionKind;
    fn capability(&self) -> ToolCapability;

    fn model_visible(&self) -> bool {
        true
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError>;

    /// Check permissions for this tool invocation. Default: Allow.
    fn check_permissions(&self, _input: &Value, _ctx: &ToolContext) -> PermissionResult {
        PermissionResult::Allow
    }

    /// Validate input before execution. Default: pass.
    fn validate_input(&self, _input: &Value, _ctx: &ToolContext) -> Result<(), String> {
        Ok(())
    }

    /// Whether this tool is enabled. Default: true.
    fn is_enabled(&self) -> bool {
        true
    }

    /// Whether this tool is safe to run concurrently. Default: false.
    fn is_concurrency_safe_input(&self, _input: &Value) -> bool {
        false
    }

    /// Whether this tool invocation is read-only. Default: false.
    fn is_read_only(&self, _input: &Value) -> bool {
        false
    }

    /// Maximum result size in characters. Default: None (no limit).
    fn max_result_size_chars(&self) -> Option<usize> {
        None
    }

    /// MCP server provenance, if this tool comes from an MCP server.
    fn mcp_info(&self) -> Option<McpInfo> {
        None
    }
}

pub fn build_tool(tool: &dyn ToolDef) -> BuiltTool {
    BuiltTool {
        name: tool.name(),
        description: tool.description(),
        spec: (*tool.spec()).clone(),
        execution: tool.execution(),
        capability: tool.capability(),
        model_visible: tool.model_visible(),
        is_concurrency_safe: tool.is_concurrency_safe(),
        is_read_only: tool.is_read_only(&Value::Null),
    }
}

pub(crate) fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ToolError> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} is required")))
}

pub(crate) fn optional_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, ToolError> {
    match args.get(key) {
        Some(v) if !v.is_null() => v
            .as_str()
            .map(Some)
            .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} must be a string"))),
        _ => Ok(None),
    }
}

pub(crate) fn optional_string(args: &Value, key: &str) -> Result<Option<String>, ToolError> {
    Ok(optional_str(args, key)?.map(ToString::to_string))
}

pub(crate) fn required_usize(args: &Value, key: &str) -> Result<usize, ToolError> {
    args.get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} is required")))
}

pub(crate) fn optional_usize(args: &Value, key: &str) -> Result<Option<usize>, ToolError> {
    match args.get(key) {
        Some(v) if !v.is_null() => v
            .as_u64()
            .map(|n| Some(n as usize))
            .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} must be an integer"))),
        _ => Ok(None),
    }
}
