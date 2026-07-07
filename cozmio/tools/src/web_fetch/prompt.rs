//! `web_fetch` tool prompt: fetch URL content.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "web_fetch";

pub const DESCRIPTION: &str =
    "获取 http/https URL 内容并返回可读文本；prompt 只作为阅读提示返回，不在工具层调用模型。";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "url": {
                        "type": "string",
                        "description": "http:// 或 https:// URL"
                    },
                    "prompt": {
                        "type": "string",
                        "description": "可选阅读提示；工具只原样返回，不做模型摘要"
                    },
                    "timeout_ms": {
                        "type": "integer",
                        "description": "请求超时，默认30000，上限120000"
                    }
                },
                "required": ["url"]
            }
        }
    })
});
