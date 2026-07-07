//! `ExitWorktree` tool: exits a worktree session created by EnterWorktree
//! and restores the original working directory.
//!
//! In-process implementation removes the worktree entry from `AppState.worktrees`.

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_def::ToolDef;
use crate::{ToolCapability, ToolContext, ToolError, ToolExecutionKind};

#[path = "constants.rs"]
pub mod constants;
#[path = "prompt.rs"]
pub mod prompt;

pub struct ExitWorktreeTool;

impl ToolDef for ExitWorktreeTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn model_visible(&self) -> bool {
        true
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let app_state = ctx.app_state.as_ref().ok_or_else(|| {
            ToolError::new("invalid_argument", "AppState not available in this context")
        })?;

        let worktree_id = args
            .get("worktree_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "worktree_id is required"))?;

        let mut store = app_state.worktrees.lock().map_err(|e| {
            ToolError::new("internal_error", format!("worktree store lock failed: {e}"))
        })?;

        if store.exit(worktree_id) {
            Ok(serde_json::json!({
                "status": "exited",
                "id": worktree_id
            }))
        } else {
            Err(ToolError::new(
                "not_found",
                format!("worktree not found: {worktree_id}"),
            ))
        }
    }
}
