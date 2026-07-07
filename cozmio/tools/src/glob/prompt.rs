//! `glob` tool prompt: name + description + JSON schema.
//!
//! Description style follows Claude Code's GlobTool prompt.ts: emphasis
//! on ordering so the model knows this is the right tool
//! for "what changed recently".

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "glob";

/// ≤100 Chinese characters.
pub const DESCRIPTION: &str =
    "按模式列出运行时允许 root 下的路径。结果使用 display path。想知道最近变了哪些文件用这个。";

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
