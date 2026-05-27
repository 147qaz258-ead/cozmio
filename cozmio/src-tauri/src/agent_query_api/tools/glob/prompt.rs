//! `glob` tool prompt: name + description + JSON schema.
//!
//! Description style follows Claude Code's GlobTool prompt.ts: emphasis
//! on mtime-desc ordering so the model knows this is the right tool
//! for "what changed recently".

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "glob";

/// ≤100 Chinese characters.
pub const DESCRIPTION: &str =
    "按 glob 模式列文件，返回结果按 mtime 倒序（最新在前）。想知道最近变了哪些文件用这个，别靠 grep 模糊猜。";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"}
                },
                "required": ["pattern"]
            }
        }
    })
});
