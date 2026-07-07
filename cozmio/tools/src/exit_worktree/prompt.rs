//! `ExitWorktree` tool prompt: name + description + JSON schema + prompt text.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::EXIT_WORKTREE_TOOL_NAME;

pub const NAME: &str = EXIT_WORKTREE_TOOL_NAME;

/// <= 100 Chinese characters.
pub const DESCRIPTION: &str = "退出由 EnterWorktree 创建的 worktree 会话，恢复原始工作目录";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["keep", "remove"],
                        "description": "\"keep\" 保留 worktree 目录和分支在磁盘上；\"remove\" 删除两者。"
                    },
                    "discard_changes": {
                        "type": "boolean",
                        "description": "当 action 为 \"remove\" 且 worktree 有未提交文件或未合并提交时必须设为 true。否则工具会拒绝并列出变更。"
                    }
                },
                "required": ["action"]
            }
        }
    })
});

pub const PROMPT: &str = r#"退出由 EnterWorktree 创建的 worktree 会话，将工作目录恢复到原始位置。

## 作用范围

此工具仅操作由 EnterWorktree 在本会话中创建的 worktree。它不会触及：
- 手动用 `git worktree add` 创建的 worktree
- 之前会话中由 EnterWorktree 创建的 worktree（即使当时是 EnterWorktree 创建的）
- 如果从未调用过 EnterWorktree，则当前目录不受影响

如果在 EnterWorktree 会话之外调用，工具为空操作：报告没有活跃的 worktree 会话，不执行任何操作。文件系统状态不变。

## 何时使用

- 用户明确要求"退出 worktree"、"离开 worktree"、"回去"，或以其他方式结束 worktree 会话
- 不要主动调用——仅在用户要求时使用

## 参数

- `action`（必填）：`"keep"` 或 `"remove"`
  - `"keep"` — 保留 worktree 目录和分支在磁盘上。如果用户想稍后回来继续工作，或有变更需要保留，使用此选项。
  - `"remove"` — 删除 worktree 目录及其分支。工作完成或放弃时，使用此选项进行干净退出。
- `discard_changes`（可选，默认 false）：仅在 `action: "remove"` 时有意义。如果 worktree 有未提交文件或不在原始分支上的提交，除非设为 `true`，否则工具会拒绝删除。如果工具返回错误并列出变更，先与用户确认后再以 `discard_changes: true` 重新调用。

## 行为

- 将会话工作目录恢复到 EnterWorktree 之前的位置
- 清除依赖 CWD 的缓存（系统提示段、记忆文件、计划目录），使会话状态反映原始目录
- 如果有 tmux 会话附加到 worktree：`remove` 时终止，`keep` 时保持运行（返回其名称以便用户重新附加）
- 退出后可以再次调用 EnterWorktree 创建新的 worktree
"#;
