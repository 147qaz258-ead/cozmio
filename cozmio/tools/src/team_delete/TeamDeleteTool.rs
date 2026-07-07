//! `TeamDelete` tool: removes team and task directories when the swarm
//! work is complete.
//!
//! In-process implementation removes team entries from `AppState.teams`.

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_def::ToolDef;
use crate::{ToolCapability, ToolContext, ToolError, ToolExecutionKind};

#[path = "constants.rs"]
pub mod constants;
#[path = "prompt.rs"]
pub mod prompt;

pub struct TeamDeleteTool;

impl ToolDef for TeamDeleteTool {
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
        ToolCapability::Agent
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

        let team_id = args
            .get("team_id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "team_id is required"))?;

        let mut store = app_state.teams.lock().map_err(|e| {
            ToolError::new("internal_error", format!("team store lock failed: {e}"))
        })?;

        if store.delete(team_id) {
            Ok(serde_json::json!({
                "status": "deleted",
                "id": team_id
            }))
        } else {
            Err(ToolError::new(
                "not_found",
                format!("team not found: {team_id}"),
            ))
        }
    }
}
