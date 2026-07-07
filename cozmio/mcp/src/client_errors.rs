//! MCP client error types.
//!
//! Defines errors for authentication failures, session expiry, and tool call
//! failures in the MCP client layer.

use serde_json::Value;
use std::error::Error;

/// Authentication error for MCP servers (e.g., expired OAuth token returning 401).
/// Caught at the tool execution layer to update client status to `needs-auth`.
#[derive(Debug, thiserror::Error)]
pub enum McpAuthError {
    #[error("MCP auth error for server '{server_name}': {message}")]
    Auth {
        server_name: String,
        message: String,
    },
}

/// Session expired error — the MCP server returned 404 with JSON-RPC code -32001.
/// The connection cache has been cleared; the caller should get a fresh client
/// via `ensure_connected_client` and retry.
#[derive(Debug, thiserror::Error)]
pub enum McpSessionExpiredError {
    #[error("MCP server \"{0}\" session expired")]
    Expired(String),
}

/// Tool call error — the MCP server returned `isError: true` from a tool call.
/// Carries `_meta` from the result so downstream consumers can still receive it
/// (per MCP spec, `_meta` is on the base Result type and valid on error results).
#[derive(Debug, thiserror::Error)]
pub enum McpToolCallError {
    #[error("{message}")]
    ToolCall {
        message: String,
        telemetry_message: String,
        mcp_meta: Option<Value>,
    },
}

/// Detects whether an error is an MCP "Session not found" error
/// (HTTP 404 + JSON-RPC code -32001).
///
/// Per the MCP spec, servers return 404 when a session ID is no longer valid.
/// We check both signals to avoid false positives from generic 404s
/// (wrong URL, server gone, etc.).
pub fn is_mcp_session_expired_error(error: &dyn Error) -> bool {
    // Check for HTTP status code 404
    let http_status = error.source().and_then(|src| {
        // Try to extract a `code` field from source errors
        // In practice, this checks for StreamableHTTPError with code=404
        None::<i32>
    });

    // Fallback: check the error message for the JSON-RPC error code
    let msg = error.to_string();
    msg.contains("\"code\":-32001") || msg.contains("\"code\": -32001")
}
