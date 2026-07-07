//! `EnterPlanMode` tool: switches the agent into plan mode.
//!
//! In-process implementation sets `AppState.plan_mode` to active.

use once_cell::sync::Lazy;
use serde_json::Value;

use super::super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};
use super::prompt;

pub struct EnterPlanModeTool;

impl ToolDef for EnterPlanModeTool {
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
        ToolCapability::Read
    }

    fn model_visible(&self) -> bool {
        true
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        let app_state = ctx.app_state.as_ref().ok_or_else(|| {
            ToolError::new("invalid_argument", "AppState not available in this context")
        })?;

        let mut plan = app_state
            .plan_mode
            .lock()
            .map_err(|e| ToolError::new("internal_error", format!("plan_mode lock failed: {e}")))?;
        plan.enter();

        Ok(serde_json::json!({
            "status": "plan_mode_entered"
        }))
    }
}
