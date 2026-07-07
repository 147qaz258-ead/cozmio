//! `ReadMcpResource` tool: read a specific resource from an MCP server.
//!
//! Delegates to the runtime-injected `McpToolCaller` via `ToolUseContext`.
//! Uses the canonical `McpResourceContent` from `tool_context` (no local duplicate).

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_context::McpResourceContent;
use crate::tool_def::required_str;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::prompt::{READ_MCP_RESOURCE_SPEC, READ_MCP_RESOURCE_TOOL_NAME};

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct ReadMcpResourceTool;

impl ToolDef for ReadMcpResourceTool {
    fn name(&self) -> &'static str {
        READ_MCP_RESOURCE_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &READ_MCP_RESOURCE_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let server = required_str(args, "server")?;
        let uri = required_str(args, "uri")?;

        let mcp_caller = match &ctx.mcp_caller {
            Some(c) => c.clone(),
            None => {
                return Err(ToolError::new(
                    "mcp_not_configured",
                    format!("MCP client not available. Server: {server}, URI: {uri}"),
                ));
            }
        };

        let handle = tokio::runtime::Handle::try_current().map_err(|_| {
            ToolError::new(
                "runtime_error",
                "No tokio runtime available for MCP resource reading",
            )
        })?;

        let contents: Vec<McpResourceContent> = tokio::task::block_in_place(|| {
            handle.block_on(async {
                mcp_caller
                    .read_resource(server, uri)
                    .await
                    .map_err(|e| ToolError::new("mcp_read_resource_failed", e))
            })
        })?;

        Ok(serde_json::json!({
            "contents": contents,
        }))
    }
}
