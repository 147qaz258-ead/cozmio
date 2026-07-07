//! `ExitWorktree` tool module: exit a worktree session and restore the original CWD.

#[path = "exit_worktree/ExitWorktreeTool.rs"]
pub mod exit_worktree_tool;

pub use exit_worktree_tool::constants::EXIT_WORKTREE_TOOL_NAME;
pub use exit_worktree_tool::ExitWorktreeTool;
