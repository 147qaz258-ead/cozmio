//! `TodoWrite` tool: manage the session task checklist.
//!
//! The original TS implementation writes todos to AppState and
//! checks whether a verification-agent nudge is needed. In this
//! Rust port the core logic is translated; AppState integration
//! uses `todo!()` stubs.

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

use super::constants::TODO_WRITE_TOOL_NAME;
use super::prompt::TODO_WRITE_SPEC;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct TodoItem {
    pub subject: String,
    pub description: String,
    pub active_form: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TodoWriteOutput {
    pub old_todos: Vec<TodoItem>,
    pub new_todos: Vec<TodoItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_nudge_needed: Option<bool>,
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct TodoWriteTool;

impl ToolDef for TodoWriteTool {
    fn name(&self) -> &'static str {
        TODO_WRITE_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        super::prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &TODO_WRITE_SPEC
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

    fn execute(&self, _ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let todos_val = args
            .get("todos")
            .and_then(|v| v.as_array())
            .ok_or_else(|| ToolError::new("invalid_argument", "todos is required"))?;

        let todos: Vec<TodoItem> = todos_val
            .iter()
            .map(|t| TodoItem {
                subject: t
                    .get("subject")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                description: t
                    .get("description")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                active_form: t
                    .get("activeForm")
                    .or_else(|| t.get("active_form"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string(),
                status: t
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("pending")
                    .to_string(),
            })
            .collect();

        // Check if all tasks are completed (verification nudge logic).
        let all_done = todos.iter().all(|t| t.status == "completed");
        let verification_nudge_needed = if all_done && todos.len() >= 3 {
            let has_verification = todos
                .iter()
                .any(|t| t.subject.contains("verif") || t.description.contains("verif"));
            Some(!has_verification)
        } else {
            None
        };

        // TODO: integrate with AppState for persisting todos.
        // For now, return the data without writing to state.

        let output = TodoWriteOutput {
            old_todos: vec![], // Would be read from AppState
            new_todos: todos,
            verification_nudge_needed,
        };

        serde_json::to_value(output)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}
