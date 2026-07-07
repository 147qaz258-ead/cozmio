//! Prompt / schema for the `Sleep` tool.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

pub const NAME: &str = "Sleep";

pub const DESCRIPTION: &str = "等待指定时长";

pub const TICK_TAG: &str = "tick";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "duration": {
                        "type": "integer",
                        "description": "等待秒数"
                    }
                },
                "required": []
            }
        }
    })
});

/// System prompt text for the Sleep tool.
pub const PROMPT: &str = "\
等待指定时长。用户可随时中断睡眠。

当用户让你休息、无事可做、或等待某事完成时使用此工具。

你可能收到 <tick> 提示——这是定期检查信号。先检查是否有有用的工作，再继续睡眠。

此工具可与其他工具并发调用，不会干扰它们。

优先使用此工具而非 Bash(sleep ...)——它不占用 shell 进程。

每次唤醒消耗一次 API 调用，但 prompt cache 在 5 分钟不活动后过期——请据此权衡。";
