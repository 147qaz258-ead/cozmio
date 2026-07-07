//! `ExitPlanMode` (V2) tool: exits plan mode and submits the plan for approval.
//!
//! In-process implementation sets `AppState.plan_mode` to inactive.

use once_cell::sync::Lazy;
use serde_json::Value;

use super::super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};
use super::prompt;

pub struct ExitPlanModeV2Tool;

impl ToolDef for ExitPlanModeV2Tool {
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
        plan.exit();

        Ok(serde_json::json!({
            "status": "plan_mode_exited"
        }))
    }
}
