//! `ListMcpResources` tool: list resources from connected MCP servers.
//!
//! Delegates to the runtime-injected `McpToolCaller` via `ToolUseContext`.
//! Uses the canonical `McpResourceEntry` from `tool_context` (no local duplicate).

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_context::McpResourceEntry;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::prompt::{LIST_MCP_RESOURCES_SPEC, LIST_MCP_RESOURCES_TOOL_NAME};

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct ListMcpResourcesTool;

impl ToolDef for ListMcpResourcesTool {
    fn name(&self) -> &'static str {
        LIST_MCP_RESOURCES_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &LIST_MCP_RESOURCES_SPEC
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
        let server_filter = args
            .get("server")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && *s != "*");

        let mcp_caller = match &ctx.mcp_caller {
            Some(c) => c.clone(),
            None => {
                return Err(ToolError::new(
                    "mcp_not_configured",
                    "MCP client not available for listing resources",
                ));
            }
        };

        let handle = tokio::runtime::Handle::try_current().map_err(|_| {
            ToolError::new(
                "runtime_error",
                "No tokio runtime available for MCP resource listing",
            )
        })?;

        let entries: Vec<McpResourceEntry> = tokio::task::block_in_place(|| {
            handle.block_on(async {
                mcp_caller
                    .list_resources(server_filter)
                    .await
                    .map_err(|e| ToolError::new("mcp_list_resources_failed", e))
            })
        })?;

        Ok(serde_json::json!({
            "resources": entries,
        }))
    }
}
