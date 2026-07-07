//! LSP tool prompt: name, description, and JSON spec.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "LSP";

pub const DESCRIPTION: &str = "Interact with Language Server Protocol (LSP) \
    servers to get code intelligence features.";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "operation": {
                        "type": "string",
                        "enum": [
                            "goToDefinition", "findReferences", "hover",
                            "documentSymbol", "workspaceSymbol", "goToImplementation",
                            "prepareCallHierarchy", "incomingCalls", "outgoingCalls"
                        ],
                        "description": "The LSP operation to perform"
                    },
                    "filePath": {
                        "type": "string",
                        "description": "The file path to operate on"
                    },
                    "line": {
                        "type": "integer",
                        "description": "The line number (1-based)"
                    },
                    "character": {
                        "type": "integer",
                        "description": "The character offset (1-based)"
                    }
                },
                "required": ["operation", "filePath", "line", "character"]
            }
        }
    })
});
