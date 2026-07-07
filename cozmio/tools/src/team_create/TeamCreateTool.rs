//! `TeamCreate` tool: creates a multi-agent team for coordinated work.
//!
//! In-process implementation stores team entries in `AppState.teams`.

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::tool_def::ToolDef;
use crate::{ToolCapability, ToolContext, ToolError, ToolExecutionKind};

#[path = "constants.rs"]
pub mod constants;
#[path = "prompt.rs"]
pub mod prompt;

pub struct TeamCreateTool;

impl ToolDef for TeamCreateTool {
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

        let team_name = args
            .get("team_name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "team_name is required"))?;

        let id = uuid::Uuid::new_v4().to_string();
        let members: Vec<String> = args
            .get("members")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();

        let mut store = app_state.teams.lock().map_err(|e| {
            ToolError::new("internal_error", format!("team store lock failed: {e}"))
        })?;
        store.create(id.clone(), team_name.to_string(), members);

        Ok(serde_json::json!({
            "status": "created",
            "id": id,
            "name": team_name
        }))
    }
}
