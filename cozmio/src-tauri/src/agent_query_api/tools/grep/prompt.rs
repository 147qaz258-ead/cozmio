//! `grep` tool prompt: name + description + JSON schema.
//!
//! Description style follows Claude Code's GrepTool prompt.ts: list
//! the three output_mode choices so the model knows it picks; default
//! is `files_with_matches` (cheap address list, model can `read`
//! after).

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "grep";

/// ≤100 Chinese characters. Includes the 3 output_mode hint inline so
/// the model doesn't need to read parameter docs separately.
pub const DESCRIPTION: &str =
    "在 ~/.cozmio/{world,memory}/ 下用正则搜索；output_mode 选 content / files_with_matches / count（默认后者）；可用 glob 过滤文件名。";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "pattern": {"type": "string"},
                    "path": {"type": "string", "description": "默认 ~/.cozmio/world/"},
                    "glob": {"type": "string", "description": "文件名 glob 过滤"},
                    "output_mode": {
                        "type": "string",
                        "description": "content | files_with_matches | count（默认 files_with_matches）"
                    },
                    "max_results": {"type": "integer", "description": "默认 100，上限 500"}
                },
                "required": ["pattern"]
            }
        }
    })
});
