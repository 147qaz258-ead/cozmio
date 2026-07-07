//! Prompt / schema for the `get_screenshot` tool.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "get_screenshot";
pub const DESCRIPTION: &str =
    "Capture the current screen and return as a base64-encoded PNG image. \
     Use this when you need to see what is currently on screen — for example, \
     to verify a UI state, read text visible on screen, or check what the user \
     is working on. No parameters needed.";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {},
                "required": []
            }
        }
    })
});
