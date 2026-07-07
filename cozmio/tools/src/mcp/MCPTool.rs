//! `MCP` tool: passthrough for Model Context Protocol server tools.
//!
//! Delegates to the runtime-injected `McpToolCaller` via `ToolUseContext`.
//! Because `ToolDef::execute` is synchronous but `McpToolCaller` methods
//! are async, we bridge with `tokio::task::block_in_place` +
//! `Handle::current().block_on` to avoid starving the runtime.

use once_cell::sync::Lazy;
use serde_json::Value;

use super::super::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
use super::super::{ToolContext, ToolError};
use super::prompt;

pub struct MCPTool;

impl ToolDef for MCPTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let server = args
            .get("server")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let tool = args
            .get("tool")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");
        let arguments = args
            .get("arguments")
            .cloned()
            .unwrap_or(Value::Object(Default::default()));

        let mcp_caller = match &ctx.mcp_caller {
            Some(c) => c.clone(),
            None => {
                return Err(ToolError::new(
                    "mcp_not_configured",
                    format!("MCP client not available. Server: {server}, Tool: {tool}"),
                ));
            }
        };

        let handle = tokio::runtime::Handle::try_current().map_err(|_| {
            ToolError::new(
                "runtime_error",
                "No tokio runtime available for MCP tool call",
            )
        })?;

        tokio::task::block_in_place(|| {
            handle.block_on(async {
                mcp_caller
                    .call_tool(server, tool, &arguments)
                    .await
                    .map_err(|e| ToolError::new("mcp_call_failed", e))
            })
        })
    }
}
