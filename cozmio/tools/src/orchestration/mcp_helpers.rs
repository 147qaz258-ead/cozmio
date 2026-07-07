#![allow(unused, dead_code, non_snake_case)]
//! MCP server lookup helpers.
//!
//! Translated from claude-code `toolExecution.ts` (findMcpServerConnection,
//! getMcpServerType, getMcpServerBaseUrlFromToolName).

use serde_json::Value;

use super::tool_execution_types::McpServerType;

// ---------------------------------------------------------------------------
// MCP info parsing
// ---------------------------------------------------------------------------

/// Parse an MCP tool name like `mcp__serverName__toolName` into its parts.
fn mcp_info_from_string(tool_name: &str) -> Option<(String, String)> {
    if !tool_name.starts_with("mcp__") {
        return None;
    }
    let rest = &tool_name[5..]; // strip "mcp__"
    let mut parts = rest.splitn(2, "__");
    let server_name = parts.next()?;
    let mcp_tool_name = parts.next()?;
    if server_name.is_empty() || mcp_tool_name.is_empty() {
        return None;
    }
    Some((server_name.to_string(), mcp_tool_name.to_string()))
}

/// Normalize a name for MCP comparison (strip dots, spaces, dashes to
/// underscored form).
fn normalize_name_for_mcp(name: &str) -> String {
    name.replace('.', "_").replace(' ', "_").replace('-', "_")
}

// ---------------------------------------------------------------------------
// MCP server connection types
// ---------------------------------------------------------------------------

/// Stand-in for the TS `MCPServerConnection` union type.
#[derive(Debug, Clone)]
pub struct McpServerConnection {
    pub name: String,
    pub connection_type: McpConnectionType,
    pub config: McpServerConfig,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum McpConnectionType {
    Connected,
    NeedsAuth,
    Disconnected,
    Starting,
}

#[derive(Debug, Clone)]
pub struct McpServerConfig {
    pub transport: Option<McpServerType>,
    pub base_url: Option<String>,
}

// ---------------------------------------------------------------------------
// Lookup helpers
// ---------------------------------------------------------------------------

/// Find the MCP server connection for a tool name.
pub fn find_mcp_server_connection<'a>(
    tool_name: &str,
    mcp_clients: &'a [McpServerConnection],
) -> Option<&'a McpServerConnection> {
    if !tool_name.starts_with("mcp__") {
        return None;
    }

    let (server_name, _) = mcp_info_from_string(tool_name)?;

    mcp_clients
        .iter()
        .find(|client| normalize_name_for_mcp(&client.name) == server_name)
}

/// Extract the MCP server transport type from a tool name.
pub fn get_mcp_server_type(
    tool_name: &str,
    mcp_clients: &[McpServerConnection],
) -> Option<McpServerType> {
    let conn = find_mcp_server_connection(tool_name, mcp_clients)?;

    if conn.connection_type == McpConnectionType::Connected {
        // Handle stdio configs where type field is optional (defaults to stdio).
        Some(conn.config.transport.unwrap_or(McpServerType::Stdio))
    } else {
        None
    }
}

/// Extract the MCP server base URL for a tool by looking up its server
/// connection. Returns `None` for stdio servers, built-in tools, or if
/// the server is not connected.
pub fn get_mcp_server_base_url_from_tool_name<'a>(
    tool_name: &str,
    mcp_clients: &'a [McpServerConnection],
) -> Option<&'a str> {
    let conn = find_mcp_server_connection(tool_name, mcp_clients)?;
    if conn.connection_type != McpConnectionType::Connected {
        return None;
    }
    conn.config.base_url.as_deref()
}
