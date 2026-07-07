//! `CronList` tool: list all scheduled cron jobs.
//!
//! Reads from CronTaskStore (cron_tasks.json).

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::cron_create_tool::CronTaskStore;
use super::prompt::{is_kairos_cron_enabled, CRON_LIST_SPEC, CRON_LIST_TOOL_NAME};

// ---------------------------------------------------------------------------
// Output types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct CronJobEntry {
    pub id: String,
    pub cron: String,
    pub human_schedule: String,
    pub prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recurring: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub durable: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CronListOutput {
    pub status: &'static str,
    pub jobs: Vec<CronJobEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<&'static str>,
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct CronListTool;

impl ToolDef for CronListTool {
    fn name(&self) -> &'static str {
        CRON_LIST_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::CRON_LIST_DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &CRON_LIST_SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn model_visible(&self) -> bool {
        is_kairos_cron_enabled()
    }

    fn execute(&self, ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        let store = CronTaskStore::new(&ctx.data_dir);
        let tasks = store.load()?;

        let jobs: Vec<CronJobEntry> = tasks
            .into_iter()
            .map(|t| CronJobEntry {
                id: t.id,
                cron: t.cron,
                human_schedule: t.human_schedule,
                prompt: t.prompt,
                recurring: Some(t.recurring),
                durable: if t.durable { Some(true) } else { None },
            })
            .collect();

        let output = CronListOutput {
            status: "cron_list",
            jobs,
            message: None,
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}
