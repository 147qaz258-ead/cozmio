use once_cell::sync::Lazy;
use serde_json::Value;

use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

pub mod prompt {
    pub use cozmio_subagent::prompt::{DESCRIPTION, NAME, SPEC};
}

pub struct AgentTool;

impl ToolDef for AgentTool {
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

    fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        Err(ToolError::new(
            "unsupported_execution_surface",
            "agent is dispatched by the Recall reactor in-process",
        ))
    }
}
