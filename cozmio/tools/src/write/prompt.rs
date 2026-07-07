//! `write` tool prompt: name + description + JSON schema.
//!
//! The write tool is a generic file writer with three modes:
//! - `append`: add content to end of file (creates if missing)
//! - `replace`: overwrite entire file (requires expected_hash)
//! - `patch`: replace a line range (requires expected_hash)

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "write";

/// ≤100 Chinese characters.
pub const DESCRIPTION: &str =
    "写文件到 ~/.cozmio/{memory,workspace,skills}/ 下，支持 append/replace/patch 三种模式。";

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
                    "path": {
                        "type": "string",
                        "description": "目标文件路径，如 memory/USER.md 或 workspace/notes.md"
                    },
                    "mode": {
                        "type": "string",
                        "enum": ["append", "replace", "patch"],
                        "description": "写入模式"
                    },
                    "content": {
                        "type": "string",
                        "description": "要写入的内容（append 和 replace 模式必填）"
                    },
                    "expected_hash": {
                        "type": "string",
                        "description": "文件当前内容的哈希值（replace 和 patch 模式必填，从 read 工具的 hash 字段获取）"
                    },
                    "patch": {
                        "type": "object",
                        "description": "patch 模式的行范围替换（patch 模式必填）",
                        "properties": {
                            "start_line": {
                                "type": "integer",
                                "description": "起始行号（1-indexed，包含）"
                            },
                            "end_line": {
                                "type": "integer",
                                "description": "结束行号（1-indexed，包含）"
                            },
                            "replacement": {
                                "type": "string",
                                "description": "替换内容"
                            }
                        },
                        "required": ["start_line", "end_line", "replacement"]
                    }
                },
                "required": ["path", "mode"]
            }
        }
    })
});
