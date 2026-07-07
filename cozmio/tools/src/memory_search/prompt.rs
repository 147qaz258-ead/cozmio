//! `memory_search` tool prompt: name + description + JSON schema (the spec
//! the model sees through `recall_tool_specs`).
//!
//! Provides unified search over memory_entries: FTS5 full-text, vector
//! nearest-neighbor, metadata filters, and RRF fusion with time-decay
//! weighting. Returns answer-grade results directly usable by the model.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "memory_search";

/// <=100 Chinese characters. Describes what the tool does and the
/// default behavior (no filters = all sources, top 10).
pub const DESCRIPTION: &str =
    "统一检索记忆条目：全文+向量+时间衰减融合。不传过滤条件默认全源搜索，返回 top 10。";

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
                    "text": {
                        "type": "string",
                        "description": "搜索文本，用于 FTS5 全文匹配和向量近邻检索"
                    },
                    "time_range": {
                        "type": "object",
                        "description": "时间范围过滤（Unix 秒）",
                        "properties": {
                            "from": {"type": "integer", "description": "起始时间（含）"},
                            "to": {"type": "integer", "description": "结束时间（含）"}
                        }
                    },
                    "sources": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "按来源过滤，如 [\"screen_capture\", \"write_tool\"]"
                    },
                    "tags": {
                        "type": "array",
                        "items": {"type": "string"},
                        "description": "按标签过滤（交集）"
                    },
                    "limit": {
                        "type": "integer",
                        "description": "返回条数上限，默认 10，最大 50"
                    }
                },
                "required": ["text"]
            }
        }
    })
});
