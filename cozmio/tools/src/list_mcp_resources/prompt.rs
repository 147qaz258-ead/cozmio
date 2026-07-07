//! ListMcpResources tool prompt: name, description, and JSON spec.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const LIST_MCP_RESOURCES_TOOL_NAME: &str = "ListMcpResourcesTool";

pub const DESCRIPTION: &str = "Lists available resources from configured MCP servers. Each resource object includes a 'server' field indicating which server it's from.";

pub const PROMPT: &str = "List available resources from configured MCP servers. Each returned resource will include all standard MCP resource fields plus a 'server' field indicating which server the resource belongs to.\n\nParameters:\n- server (optional): The name of a specific MCP server to get resources from. If not provided, resources from all servers will be returned.";

pub static LIST_MCP_RESOURCES_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": LIST_MCP_RESOURCES_TOOL_NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "server": {
                        "type": "string",
                        "description": "Optional server name to filter resources by"
                    }
                }
            }
        }
    })
});
