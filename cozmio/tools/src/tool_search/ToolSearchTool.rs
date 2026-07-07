//! `ToolSearch` tool: searches the tool registry for schema loading.
//!
//! Searches registered tools by name/description match against a query
//! string. Supports `select:<name>` prefix for exact-name lookup.

use once_cell::sync::Lazy;
use serde_json::Value;

use crate::registry;
use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
use crate::{ToolContext, ToolError};

#[path = "constants.rs"]
pub mod constants;
#[path = "prompt.rs"]
pub mod prompt;

pub struct ToolSearchTool;

impl ToolDef for ToolSearchTool {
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

    fn execute(&self, _ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let query = args
            .get("query")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "query is required"))?;

        if query.is_empty() {
            return Err(ToolError::new(
                "invalid_argument",
                "query must not be empty",
            ));
        }

        let max_results = args
            .get("max_results")
            .and_then(|v| v.as_u64())
            .map(|n| n as usize)
            .unwrap_or(5);

        let tools = registry::all_tools();
        let results = if let Some(names_str) = query.strip_prefix("select:") {
            // Exact-name selection: comma-separated list
            let requested: Vec<&str> = names_str.split(',').map(|s| s.trim()).collect();
            tools
                .into_iter()
                .filter(|t| requested.contains(&t.name))
                .map(|t| {
                    serde_json::json!({
                        "name": t.name,
                        "description": t.description,
                        "spec": t.spec
                    })
                })
                .collect::<Vec<_>>()
        } else {
            // Keyword search: match against name and description
            let query_lower = query.to_lowercase();
            let mut matches: Vec<_> = tools
                .into_iter()
                .filter(|t| {
                    t.name.to_lowercase().contains(&query_lower)
                        || t.description.to_lowercase().contains(&query_lower)
                })
                .map(|t| {
                    serde_json::json!({
                        "name": t.name,
                        "description": t.description,
                        "spec": t.spec
                    })
                })
                .collect();
            matches.truncate(max_results);
            matches
        };

        Ok(serde_json::json!({
            "results": results
        }))
    }
}
