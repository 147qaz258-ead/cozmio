//! `ReadMcpResource` tool module: read resources from configured MCP servers.

#[path = "read_mcp_resource/prompt.rs"]
pub mod prompt;
#[path = "read_mcp_resource/ReadMcpResourceTool.rs"]
pub mod read_mcp_resource_tool;

pub use read_mcp_resource_tool::ReadMcpResourceTool;
