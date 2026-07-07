//! Dynamic MCP authentication pseudo-tool module.

#[path = "mcp_auth/McpAuthTool.rs"]
pub mod mcp_auth_tool;

pub use mcp_auth_tool::{
    build_mcp_auth_description, build_mcp_auth_spec, build_mcp_auth_tool_name, McpAuthOutput,
    McpAuthStatus, McpAuthTool, McpTransport,
};
