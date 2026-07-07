//! `EnterWorktree` tool: creates an isolated git worktree and switches the
//! session into it.
//!
//! In-process implementation records the worktree entry in `AppState.worktrees`.

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_def::ToolDef;
use crate::{ToolCapability, ToolContext, ToolError, ToolExecutionKind};

#[path = "constants.rs"]
pub mod constants;
#[path = "prompt.rs"]
pub mod prompt;

pub struct EnterWorktreeTool;

impl ToolDef for EnterWorktreeTool {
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

        let name = args
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("default");

        let id = uuid::Uuid::new_v4().to_string();
        let path = format!(".claude/worktrees/{name}");

        let mut store = app_state.worktrees.lock().map_err(|e| {
            ToolError::new("internal_error", format!("worktree store lock failed: {e}"))
        })?;
        store.enter(id.clone(), path.clone());

        Ok(serde_json::json!({
            "status": "entered",
            "id": id,
            "path": path
        }))
    }
}
