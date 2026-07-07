//! `McpAuth` tool: pseudo-tool for unauthenticated MCP servers.
//!
//! When an MCP server is installed but requires authentication, this
//! tool is surfaced in place of the server's real tools. Calling it
//! starts the OAuth flow and returns an authorization URL.
//!
//! In this Rust port, the OAuth flow integration uses `todo!()` stubs.

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::{json, Value};

use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum McpAuthStatus {
    AuthUrl,
    Unsupported,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct McpAuthOutput {
    pub status: McpAuthStatus,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auth_url: Option<String>,
}

// ---------------------------------------------------------------------------
// MCP server transport types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpTransport {
    Stdio,
    Sse,
    Http,
    ClaudeaiProxy,
}

// ---------------------------------------------------------------------------
// Tool factory
// ---------------------------------------------------------------------------

/// Build the tool name for an MCP auth tool: `mcp__<server>__authenticate`.
pub fn build_mcp_auth_tool_name(server_name: &str) -> String {
    format!("mcp__{}__authenticate", server_name)
}

/// Build the JSON spec for an MCP auth tool.
pub fn build_mcp_auth_spec(server_name: &str, description: &str) -> Value {
    json!({
        "type": "function",
        "function": {
            "name": build_mcp_auth_tool_name(server_name),
            "description": description,
            "parameters": {
                "type": "object",
                "properties": {}
            }
        }
    })
}

/// Create a description string for an MCP auth tool.
pub fn build_mcp_auth_description(server_name: &str, transport: McpTransport) -> String {
    let transport_str = match transport {
        McpTransport::Stdio => "stdio",
        McpTransport::Sse => "sse",
        McpTransport::Http => "http",
        McpTransport::ClaudeaiProxy => "claudeai-proxy",
    };
    format!(
        "The `{}` MCP server ({}) is installed but requires authentication. \
         Call this tool to start the OAuth flow — you'll receive an authorization URL \
         to share with the user. Once the user completes authorization in their browser, \
         the server's real tools will become available automatically.",
        server_name, transport_str
    )
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

static GENERIC_MCP_AUTH_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": "mcp_authenticate",
            "description": "Authenticate an MCP server.",
            "parameters": {
                "type": "object",
                "properties": {}
            }
        }
    })
});

/// MCP auth tool for a specific server. Created dynamically per server.
pub struct McpAuthTool {
    pub server_name: String,
    pub transport: McpTransport,
    pub description: String,
}

impl McpAuthTool {
    pub fn new(server_name: String, transport: McpTransport) -> Self {
        let description = build_mcp_auth_description(&server_name, transport);
        Self {
            server_name,
            transport,
            description,
        }
    }
}

impl ToolDef for McpAuthTool {
    fn name(&self) -> &'static str {
        // MCP auth tools are dynamically named; we use a leaked Box<str>
        // to get a &'static str. This is acceptable for tool names which
        // live for the process lifetime.
        Box::leak(build_mcp_auth_tool_name(&self.server_name).into_boxed_str())
    }

    fn description(&self) -> &'static str {
        Box::leak(self.description.clone().into_boxed_str())
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &GENERIC_MCP_AUTH_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        // claude.ai connectors use a separate auth flow.
        if self.transport == McpTransport::ClaudeaiProxy {
            let output = McpAuthOutput {
                status: McpAuthStatus::Unsupported,
                message: format!(
                    "This is a claude.ai MCP connector. Ask the user to run /mcp and select \"{}\" to authenticate.",
                    self.server_name
                ),
                auth_url: None,
            };
            return serde_json::to_value(output)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
        }

        // Only SSE and HTTP transports support OAuth from this tool.
        if self.transport != McpTransport::Sse && self.transport != McpTransport::Http {
            let output = McpAuthOutput {
                status: McpAuthStatus::Unsupported,
                message: format!(
                    "Server \"{}\" uses a transport that does not support OAuth from this tool. Ask the user to run /mcp and authenticate manually.",
                    self.server_name
                ),
                auth_url: None,
            };
            return serde_json::to_value(output)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()));
        }

        // TODO: integrate with `performMCPOAuthFlow` when the MCP OAuth
        // runtime is ported. For now, return an error indicating the
        // feature is not yet available.
        let output = McpAuthOutput {
            status: McpAuthStatus::Error,
            message: format!(
                "OAuth flow for \"{}\" is not yet available in the Tauri build. \
                 Ask the user to run /mcp and authenticate manually.",
                self.server_name
            ),
            auth_url: None,
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}
