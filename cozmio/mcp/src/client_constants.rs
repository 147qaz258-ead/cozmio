//! MCP client constants and configuration helpers.
//!
//! Timeouts, limits, batch sizes, and environment-variable-driven config
//! for MCP tool calls, connections, and batch processing.

use crate::types::ScopedMcpServerConfig;

/// Default timeout for MCP tool calls (effectively infinite — ~27.8 hours).
pub const DEFAULT_MCP_TOOL_TIMEOUT_MS: u64 = 100_000_000;

/// Cap on MCP tool descriptions and server instructions sent to the model.
/// OpenAPI-generated MCP servers have been observed dumping 15–60 KB of endpoint
/// docs into `tool.description`; this caps the p95 tail without losing intent.
pub const MAX_MCP_DESCRIPTION_LENGTH: usize = 2048;

/// Default timeout for individual MCP requests (auth, tool calls, etc.).
pub const MCP_REQUEST_TIMEOUT_MS: u64 = 60_000;

/// Auth cache TTL: skip re-probing servers that recently returned 401.
pub const MCP_AUTH_CACHE_TTL_MS: u64 = 15 * 60 * 1000; // 15 min

/// Max cache size for `fetch_*` caches. Keyed by server name (stable across
/// reconnects), bounded to prevent unbounded growth with many MCP servers.
pub const MCP_FETCH_CACHE_SIZE: usize = 20;

/// Max consecutive terminal errors before triggering reconnect via close.
pub const MAX_ERRORS_BEFORE_RECONNECT: u32 = 3;

/// Max retries for URL elicitation (-32042) during tool calls.
pub const MAX_URL_ELICITATION_RETRIES: u32 = 3;

/// MCP Streamable HTTP spec: clients must advertise acceptance of both
/// JSON and SSE on every POST.
pub const MCP_STREAMABLE_HTTP_ACCEPT: &str = "application/json, text/event-stream";

/// Gets the timeout for MCP tool calls in milliseconds.
/// Uses `MCP_TOOL_TIMEOUT` environment variable if set, otherwise defaults.
pub fn get_mcp_tool_timeout_ms() -> u64 {
    std::env::var("MCP_TOOL_TIMEOUT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(DEFAULT_MCP_TOOL_TIMEOUT_MS)
}

/// Gets the connection timeout in milliseconds.
/// Uses `MCP_TIMEOUT` environment variable if set, otherwise defaults to 30s.
pub fn get_connection_timeout_ms() -> u64 {
    std::env::var("MCP_TIMEOUT")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(30_000)
}

/// Batch size for connecting to MCP servers concurrently.
/// Uses `MCP_SERVER_CONNECTION_BATCH_SIZE` env var if set, otherwise defaults to 3.
pub fn get_mcp_server_connection_batch_size() -> usize {
    std::env::var("MCP_SERVER_CONNECTION_BATCH_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(3)
}

/// Batch size for connecting to remote MCP servers concurrently.
/// Uses `MCP_REMOTE_SERVER_CONNECTION_BATCH_SIZE` env var if set, otherwise defaults to 20.
pub fn get_remote_mcp_server_connection_batch_size() -> usize {
    std::env::var("MCP_REMOTE_SERVER_CONNECTION_BATCH_SIZE")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(20)
}

/// Returns `true` if the server is local (stdio or sdk) — not a remote
/// network transport. Local servers need lower concurrency due to process
/// spawning resource contention.
pub fn is_local_mcp_server(config: &ScopedMcpServerConfig) -> bool {
    matches!(
        config.config,
        crate::types::McpServerConfig::Stdio(_) | crate::types::McpServerConfig::Sdk(_)
    )
}

/// Image MIME types that should be treated as images (not persisted as blobs).
pub const IMAGE_MIME_TYPES: &[&str] = &["image/jpeg", "image/png", "image/gif", "image/webp"];

/// IDE tools that are allowed through the MCP filter.
pub const ALLOWED_IDE_TOOLS: &[&str] = &["mcp__ide__executeCode", "mcp__ide__getDiagnostics"];
