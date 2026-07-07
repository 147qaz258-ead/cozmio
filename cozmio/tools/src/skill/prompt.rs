//! `Skill` tool prompt: name + description + JSON schema.
//!
//! Budget management and command formatting are runtime concerns
//! that depend on the skill registry; only the model-facing
//! constants and spec live here.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "Skill";

/// Concise Chinese description matching the project style.
pub const DESCRIPTION: &str =
    "按名称调用 slash-command skill。用户提到 /xxx 或任务匹配可用 skill 时必须先调用此工具再生成其他回复。";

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
                    "skill": {"type": "string", "description": "Skill name"},
                    "args": {"type": "string", "description": "Optional arguments"}
                },
                "required": ["skill"]
            }
        }
    })
});
