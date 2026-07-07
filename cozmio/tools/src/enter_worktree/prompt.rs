//! `EnterWorktree` tool prompt: name + description + JSON schema + prompt text.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use super::constants::ENTER_WORKTREE_TOOL_NAME;

pub const NAME: &str = ENTER_WORKTREE_TOOL_NAME;

/// <= 100 Chinese characters.
pub const DESCRIPTION: &str = "创建隔离的 git worktree 并将会话切换到其中";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {
                    "name": {
                        "type": "string",
                        "description": "可选的 worktree 名称。每个 / 分隔的段只能包含字母、数字、点、下划线和连字符；总长最多 64 字符。未提供时自动生成随机名称。"
                    }
                },
                "required": []
            }
        }
    })
});

pub const PROMPT: &str = r#"仅在用户明确要求使用 worktree 时才调用此工具。此工具创建一个隔离的 git worktree 并将当前会话切换到其中。

## 何时使用

- 用户明确说"worktree"（例如"启动一个 worktree"、"在 worktree 中工作"、"创建一个 worktree"、"使用 worktree"）

## 何时不使用

- 用户要求创建分支、切换分支或在其他分支上工作——使用 git 命令
- 用户要求修复 bug 或开发功能——使用正常 git 工作流，除非他们特别提到 worktree
- 除非用户明确提到"worktree"，否则不要使用此工具

## 前提条件

- 必须在 git 仓库中，或者在 settings.json 中配置了 WorktreeCreate/WorktreeRemove 钩子
- 不能已经在 worktree 中

## 行为

- 在 git 仓库中：在 `.claude/worktrees/` 内创建新的 git worktree，基于 HEAD 的新分支
- 在 git 仓库外：委托给 WorktreeCreate/WorktreeRemove 钩子实现 VCS 无关的隔离
- 将会话工作目录切换到新 worktree
- 使用 ExitWorktree 在会话中途离开 worktree（保留或删除）。会话退出时如果仍在 worktree 中，会提示用户保留或删除

## 参数

- `name`（可选）：worktree 的名称。未提供时自动生成随机名称。
"#;
