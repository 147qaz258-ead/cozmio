//! `agent` tool prompt: name + description + JSON schema.
//!
//! The agent tool spawns a subagent with an isolated context to handle
//! tasks that would flood the main conversation (broad searches, large
//! file analysis, multi-step research). The subagent runs independently
//! and returns only its final text result or an output file path.
//!
//! Description style follows Claude Code's放权 voice.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "agent";

/// ≤100 Chinese characters. Describes what the tool does, not when to use it.
pub const DESCRIPTION: &str =
    "启动隔离子 Agent 执行独立任务，只返回最终结果，不污染主对话上下文。";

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
                    "directive": {
                        "type": "string",
                        "description": "子 Agent 的任务描述（自然语言）"
                    },
                    "allowed_tools": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "子 Agent 可使用的工具列表，默认为全部工具"
                    },
                    "cwd": {
                        "type": "string",
                        "description": "子 Agent 的工作目录根路径"
                    },
                    "max_turns": {
                        "type": "integer",
                        "description": "最大 ReAct 步数，默认 8"
                    }
                },
                "required": ["directive"]
            }
        }
    })
});
