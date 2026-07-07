//! `CronDelete` tool: cancel a scheduled cron job by ID.
//!
//! Deletes from CronTaskStore (cron_tasks.json).

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use crate::tool_def::required_str;
use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::cron_create_tool::CronTaskStore;
use super::prompt::{is_kairos_cron_enabled, CRON_DELETE_SPEC, CRON_DELETE_TOOL_NAME};

// ---------------------------------------------------------------------------
// Output types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct CronDeleteOutput {
    pub status: &'static str,
    pub id: String,
    pub message: String,
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct CronDeleteTool;

impl ToolDef for CronDeleteTool {
    fn name(&self) -> &'static str {
        CRON_DELETE_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::CRON_DELETE_DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &CRON_DELETE_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Write
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn model_visible(&self) -> bool {
        is_kairos_cron_enabled()
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let id = required_str(args, "id")?;

        if id.is_empty() {
            return Err(ToolError::new("invalid_argument", "id must not be empty"));
        }

        let store = CronTaskStore::new(&ctx.data_dir);
        let removed = store.delete(id)?;

        let (status, message) = if removed {
            ("cron_deleted", format!("Cron task {} deleted.", id))
        } else {
            ("cron_not_found", format!("Cron task {} not found.", id))
        };

        let output = CronDeleteOutput {
            status,
            id: id.to_string(),
            message,
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}
