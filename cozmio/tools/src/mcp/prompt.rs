//! `MCP` tool prompt: placeholder.
//!
//! The actual prompt and description are overridden at runtime
//! by the MCP client once it discovers the server's tools.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "mcp";

/// Placeholder — overridden at runtime by mcpClient.
pub const DESCRIPTION: &str = "";

/// Placeholder spec with passthrough input schema.
/// The real schema is populated per-tool by the MCP client.
pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "additionalProperties": true
            }
        }
    })
});
