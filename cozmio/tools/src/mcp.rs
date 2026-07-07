//! `MCP` tool module: passthrough for Model Context Protocol server tools.
//!
//! MCP tools are discovered at runtime from connected MCP servers.
//! The tool definitions and execution are populated dynamically
//! by the MCP client infrastructure.

#[path = "mcp/classifyForCollapse.rs"]
pub mod classify_for_collapse;
#[path = "mcp/MCPTool.rs"]
pub mod mcp_tool;
#[path = "mcp/prompt.rs"]
pub mod prompt;

pub use classify_for_collapse::{classify_mcp_tool_forCollapse, CollapseClassification};
pub use mcp_tool::MCPTool;
