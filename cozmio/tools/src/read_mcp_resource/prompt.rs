//! ReadMcpResource tool prompt: description and JSON spec.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const READ_MCP_RESOURCE_TOOL_NAME: &str = "ReadMcpResourceTool";

pub const DESCRIPTION: &str =
    "Reads a specific resource from an MCP server, identified by server name and resource URI.";

pub const PROMPT: &str = "Reads a specific resource from an MCP server, identified by server name and resource URI.\n\nParameters:\n- server (required): The name of the MCP server from which to read the resource\n- uri (required): The URI of the resource to read";

pub static READ_MCP_RESOURCE_SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": READ_MCP_RESOURCE_TOOL_NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "server": {
                        "type": "string",
                        "description": "The MCP server name"
                    },
                    "uri": {
                        "type": "string",
                        "description": "The resource URI to read"
                    }
                },
                "required": ["server", "uri"]
            }
        }
    })
});
