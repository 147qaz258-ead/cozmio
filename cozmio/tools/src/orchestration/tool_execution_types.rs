#![allow(unused, dead_code, non_snake_case)]
//! Shared types for the tool execution pipeline.
//!
//! Translated from claude-code `toolExecution.ts` (type definitions and
//! small helpers at the top of the file).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::tool_context::ToolUseContext;

// ---------------------------------------------------------------------------
// MessageUpdateLazy — the primary yield type from tool execution
// ---------------------------------------------------------------------------

/// A lazily-evaluated message update produced by a tool execution step.
#[derive(Serialize, Deserialize)]
pub struct MessageUpdateLazy {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<serde_json::Value>,
    /// Context modifier -- not serialized because it contains a closure.
    #[serde(skip)]
    pub context_modifier: Option<ContextModifier>,
}

impl Clone for MessageUpdateLazy {
    fn clone(&self) -> Self {
        Self {
            message: self.message.clone(),
            context_modifier: None, // ContextModifier contains closure, cannot be cloned
        }
    }
}

impl std::fmt::Debug for MessageUpdateLazy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageUpdateLazy")
            .field("message", &self.message)
            .field("context_modifier", &self.context_modifier.is_some())
            .finish()
    }
}

/// A context modifier carried alongside a tool result.
pub struct ContextModifier {
    pub tool_use_id: String,
    pub modify_context: Box<dyn Fn(&ToolUseContext) -> ToolUseContext + Send + Sync>,
}

impl fmt::Debug for ContextModifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ContextModifier")
            .field("tool_use_id", &self.tool_use_id)
            .finish_non_exhaustive()
    }
}

// ---------------------------------------------------------------------------
// McpServerType — transport type for MCP server connections
// ---------------------------------------------------------------------------

/// Transport type for an MCP server connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpServerType {
    Stdio,
    Sse,
    Http,
    Ws,
    Sdk,
    #[serde(rename = "sse-ide")]
    SseIde,
    #[serde(rename = "ws-ide")]
    WsIde,
    #[serde(rename = "claudeai-proxy")]
    ClaudeaiProxy,
}

// ---------------------------------------------------------------------------
// Error classification
// ---------------------------------------------------------------------------

/// Classify a tool execution error into a telemetry-safe string.
///
/// In minified/external builds, `error.constructor.name` is mangled into
/// short identifiers like "nJT" or "Chq" -- useless for diagnostics.
/// This function extracts structured, telemetry-safe information instead.
pub fn classify_tool_error(error: &dyn std::error::Error) -> String {
    // Check for known error types by their Display representation.
    let msg = error.to_string();

    // If the error message looks like a filesystem error code, extract it.
    if msg.starts_with("ENOENT") || msg.starts_with("EACCES") {
        return format!("Error:{}", &msg[..5]);
    }

    // Fallback: use the short type name if informative, else "Error".
    let type_name = std::any::type_name_of_val(error);
    let short = type_name.rsplit("::").next().unwrap_or("Error");
    if short.len() > 3 && short != "Error" {
        return short.to_string().chars().take(60).collect();
    }
    "Error".to_string()
}

// ---------------------------------------------------------------------------
// OTel source mapping
// ---------------------------------------------------------------------------

/// Map a rule's origin to the documented OTel `source` vocabulary.
pub fn rule_source_to_otel_source(rule_source: &str, behavior: &str) -> String {
    match rule_source {
        "session" => {
            if behavior == "allow" {
                "user_temporary".to_string()
            } else {
                "user_reject".to_string()
            }
        }
        "localSettings" | "userSettings" => {
            if behavior == "allow" {
                "user_permanent".to_string()
            } else {
                "user_reject".to_string()
            }
        }
        _ => "config".to_string(),
    }
}

/// Map a `PermissionDecisionReason` to the OTel `source` label.
pub fn decision_reason_to_otel_source(
    reason: Option<&serde_json::Value>,
    behavior: &str,
) -> String {
    let Some(reason) = reason else {
        return "config".to_string();
    };

    let reason_type = reason
        .get("type")
        .and_then(|v: &serde_json::Value| v.as_str())
        .unwrap_or("");

    match reason_type {
        "permissionPromptTool" => {
            let classified = reason
                .get("toolResult")
                .and_then(|tr: &serde_json::Value| tr.get("decisionClassification"))
                .and_then(|v: &serde_json::Value| v.as_str());
            match classified {
                Some("user_temporary" | "user_permanent" | "user_reject") => {
                    classified.unwrap().to_string()
                }
                _ => {
                    if behavior == "allow" {
                        "user_temporary".to_string()
                    } else {
                        "user_reject".to_string()
                    }
                }
            }
        }
        "rule" => {
            let source = reason
                .get("rule")
                .and_then(|r: &serde_json::Value| r.get("source"))
                .and_then(|v: &serde_json::Value| v.as_str())
                .unwrap_or("");
            rule_source_to_otel_source(source, behavior)
        }
        "hook" => "hook".to_string(),
        "mode" | "classifier" | "subcommandResults" | "asyncAgent" | "sandboxOverride"
        | "workingDir" | "safetyCheck" | "other" => "config".to_string(),
        _ => "config".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Minimum total hook duration (ms) to show inline timing summary.
pub const HOOK_TIMING_DISPLAY_THRESHOLD_MS: u64 = 500;

/// Log a debug warning when hooks/permission-decision block for this long.
pub const SLOW_PHASE_LOG_THRESHOLD_MS: u64 = 2000;
