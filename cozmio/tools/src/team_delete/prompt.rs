//! `TeamDelete` tool prompt: name + description + JSON schema + prompt text.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::TEAM_DELETE_TOOL_NAME;

pub const NAME: &str = TEAM_DELETE_TOOL_NAME;

/// <= 100 Chinese characters.
pub const DESCRIPTION: &str = "删除团队及任务目录，清理团队资源";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {},
                "required": []
            }
        }
    })
});

pub const PROMPT: &str = r#"# TeamDelete

当集群工作完成时，移除团队和任务目录。

此操作：
- 移除团队目录（`~/.claude/teams/{team-name}/`）
- 移除任务目录（`~/.claude/tasks/{team-name}/`）
- 清除当前会话的团队上下文

**重要**：如果团队仍有活跃成员，TeamDelete 会失败。先优雅终止队友，然后在所有队友关闭后再调用 TeamDelete。

当所有队友完成工作且你想清理团队资源时使用此工具。团队名称从当前会话的团队上下文中自动确定。
"#;
