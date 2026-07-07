//! `read` tool prompt: name + description + JSON schema (the spec
//! the model sees through `recall_tool_specs`).
//!
//! Description style follows Claude Code's prompt.ts (放权 voice):
//! say what the tool does, default behavior, and one ergonomic hint
//! ("整文件读最稳"). No imperative role-play.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "read";

/// ≤100 Chinese characters. The "推荐不传 offset/limit" hint mirrors
/// Claude Code's "It is preferable to read the whole file" stance.
pub const DESCRIPTION: &str =
    "读取运行时允许 root 下的文件。优先使用动态上下文里的 alias-relative path。推荐不传 offset/limit 直接读全文。";

/// JSON spec served to the model. Lazy so we pay the allocation once.
pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "path": {"type": "string"},
                    "offset": {"type": "integer", "description": "1-indexed 行号"},
                    "limit": {"type": "integer", "description": "默认2000，上限2000"}
                },
                "required": ["path"]
            }
        }
    })
});
