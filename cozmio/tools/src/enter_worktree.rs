//! `EnterWorktree` tool module: create an isolated git worktree and switch into it.

#[path = "enter_worktree/EnterWorktreeTool.rs"]
pub mod enter_worktree_tool;

pub use enter_worktree_tool::constants::ENTER_WORKTREE_TOOL_NAME;
pub use enter_worktree_tool::EnterWorktreeTool;
