//! `SyntheticOutput` tool: return the final response as structured JSON.
//!
//! Only enabled in non-interactive (SDK/CLI) sessions. The tool accepts any
//! object input (passthrough schema) and returns it as structured output.

use once_cell::sync::Lazy;
use serde_json::{json, Value};

use crate::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

pub const SYNTHETIC_OUTPUT_TOOL_NAME: &str =
    cozmio_core::constants::tools::SYNTHETIC_OUTPUT_TOOL_NAME;

// ---------------------------------------------------------------------------
// Prompt / schema
// ---------------------------------------------------------------------------

pub const NAME: &str = SYNTHETIC_OUTPUT_TOOL_NAME;
pub const DESCRIPTION: &str = "以请求的结构化格式返回最终响应";

pub static SPEC: Lazy<Value> = Lazy::new(|| {
    json!({
        "type": "function",
        "function": {
            "name": NAME,
            "description": DESCRIPTION,
            "parameters": {
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": true
            }
        }
    })
});

pub const PROMPT: &str = "\
使用此工具以请求的结构化格式返回最终响应。\
你必须在响应末尾恰好调用此工具一次，以提供结构化输出。";

// ---------------------------------------------------------------------------
// Feature gate
// ---------------------------------------------------------------------------

/// Returns `true` when the tool should be registered (non-interactive sessions).
pub fn is_synthetic_output_tool_enabled(is_non_interactive_session: bool) -> bool {
    is_non_interactive_session
}

// ---------------------------------------------------------------------------
// Tool struct
// ---------------------------------------------------------------------------

pub struct SyntheticOutputTool;

impl ToolDef for SyntheticOutputTool {
    fn name(&self) -> &'static str {
        NAME
    }

    fn description(&self) -> &'static str {
        DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn model_visible(&self) -> bool {
        false
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, _ctx: &ToolContext, _args: &Value) -> Result<Value, ToolError> {
        // Runtime-coupled: schema validation and structured output extraction
        // depend on the session-level JSON schema injected at tool-creation
        // time. Implement when the non-interactive session runtime is wired up.
        todo!()
    }
}
