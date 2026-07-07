//! `web_search` tool prompt: name + description + JSON schema + prompt text.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "WebSearch";

pub const DESCRIPTION: &str = "搜索网页获取最新信息；返回带链接的搜索结果块，仅限美国地区";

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
                        "description": "搜索查询，至少2个字符",
                        "minLength": 2
                    },
                    "allowed_domains": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "仅包含这些域名的搜索结果"
                    },
                    "blocked_domains": {
                        "type": "array",
                        "items": { "type": "string" },
                        "description": "排除这些域名的搜索结果"
                    }
                },
                "required": ["query"]
            }
        }
    })
});

pub const PROMPT: &str = r#"
- 允许 Claude 搜索网页并使用结果辅助回答
- 提供截止日期之后的最新信息和当前事件
- 返回格式化的搜索结果块，包含 markdown 超链接
- 用于访问 Claude 知识截止日期之后的信息
- 搜索在单次 API 调用内自动完成

关键要求 — 必须遵守：
  - 回答用户问题后，必须在回复末尾包含 "Sources:" 部分
  - 在 Sources 部分列出所有相关 URL，使用 markdown 超链接格式：[Title](URL)
  - 这是强制性的 — 绝不能省略来源链接
  - 示例格式：

    [你的回答]

    Sources:
    - [Source Title 1](https://example.com/1)
    - [Source Title 2](https://example.com/2)

使用说明：
  - 支持域名过滤，可指定包含或排除特定网站
  - 网页搜索仅在美国地区可用

重要 — 搜索查询中使用正确年份：
  - 搜索最新信息、文档或当前事件时，必须使用当前年份
"#;
