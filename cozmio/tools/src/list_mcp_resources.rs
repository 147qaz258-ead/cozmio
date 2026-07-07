//! `ListMcpResources` tool module: list resources from configured MCP servers.

#[path = "list_mcp_resources/ListMcpResourcesTool.rs"]
pub mod list_mcp_resources_tool;
#[path = "list_mcp_resources/prompt.rs"]
pub mod prompt;

pub use list_mcp_resources_tool::ListMcpResourcesTool;
