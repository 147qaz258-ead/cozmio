//! `tool_search` tool prompt: name + description + JSON schema + prompt text.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::TOOL_SEARCH_TOOL_NAME;

pub const NAME: &str = TOOL_SEARCH_TOOL_NAME;

/// <= 100 Chinese characters.
pub const DESCRIPTION: &str = "获取延迟加载工具的完整 schema 定义，使其可被调用";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "query": {
                        "type": "string",
                        "description": "搜索延迟工具；使用 \"select:<工具名>\" 直接选取，或关键词搜索"
                    },
                    "max_results": {
                        "type": "integer",
                        "description": "最大返回结果数，默认5",
                        "default": 5
                    }
                },
                "required": ["query"]
            }
        }
    })
});

pub const PROMPT: &str = r#"
获取延迟加载工具的完整 schema 定义，使其可被调用。

在获取之前，只有工具名称已知 — 没有参数 schema，因此工具无法被调用。此工具接受一个查询，在延迟工具列表中匹配，并在 <functions> 块中返回匹配工具的完整 JSONSchema 定义。一旦工具的 schema 出现在结果中，它就可以像提示顶部的任何工具一样被调用。

结果格式：每个匹配工具以 <function>{"description": "...", "name": "...", "parameters": {...}}</function> 行的形式出现在 <functions> 块内 — 与提示顶部的工具列表编码相同。

查询形式：
- "select:Read,Edit,Grep" — 按名称精确获取这些工具
- "notebook jupyter" — 关键词搜索，返回最多 max_results 个最佳匹配
- "+slack send" — 要求名称中包含 "slack"，按其余词条排序

延迟工具出现在 <system-reminder> 消息或 <available-deferred-tools> 消息中。
"#;
