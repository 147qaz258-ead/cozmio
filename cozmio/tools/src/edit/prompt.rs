//! `edit` tool prompt: exact string replacement.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "edit";

pub const DESCRIPTION: &str =
    "精确替换 writable root 下文本文件中的 old_string；写前自动快照，多处匹配需 replace_all。";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {
                        "type": "string",
                        "description": "目标文件路径，如 memory/USER.md 或 workspace/notes.md"
                    },
                    "old_string": {
                        "type": "string",
                        "description": "要被替换的精确原文，必须非空"
                    },
                    "new_string": {
                        "type": "string",
                        "description": "替换后的新文本"
                    },
                    "replace_all": {
                        "type": "boolean",
                        "description": "为 true 时替换全部匹配；默认 false，遇到多处匹配会拒绝"
                    }
                },
                "required": ["path", "old_string", "new_string"]
            }
        }
    })
});
