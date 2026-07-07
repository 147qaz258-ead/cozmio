//! Tool execution pipeline -- re-exports from sub-modules.
//!
//! The original `toolExecution.ts` (1746 lines) is split into:
//! - `tool_execution_types` -- shared types, error classification, OTel helpers
//! - `mcp_helpers` -- MCP server lookup
//! - `tool_execution_helpers` -- schema hint, image IDs, input sanitization
//! - `tool_execution_run` -- `run_tool_use` top-level dispatch
//! - `tool_execution_check` -- `check_permissions_and_call_tool` pipeline

pub use super::tool_execution_check::check_permissions_and_call_tool;
pub use super::tool_execution_helpers::{
    build_schema_not_sent_hint, build_tool_attributes, get_next_image_paste_id,
    strip_simulated_sed_edit,
};
pub use super::tool_execution_run::run_tool_use;
pub use super::tool_execution_types::{
    classify_tool_error, decision_reason_to_otel_source, rule_source_to_otel_source,
    ContextModifier, McpServerType, MessageUpdateLazy, HOOK_TIMING_DISPLAY_THRESHOLD_MS,
    SLOW_PHASE_LOG_THRESHOLD_MS,
};
