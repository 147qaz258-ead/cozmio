#![allow(unused, dead_code, non_snake_case)]
//! Pre-tool hook execution.
//!
//! Translated from claude-code `toolHooks.ts` (`runPreToolUseHooks`).
//!
//! The TS source is an async generator yielding typed results:
//! - message (progress or attachment)
//! - hookPermissionResult (allow/deny/ask with decisionReason)
//! - hookUpdatedInput (passthrough input modification)
//! - preventContinuation
//! - stopReason
//! - additionalContext
//! - stop (abort detected)
//!
//! In Rust we collect into a `Vec<PreHookResult>` since Rust async generators
//! (Stream) add complexity without proportional benefit here.

use serde_json::Value;

use crate::tool_context::ToolUseContext;
use crate::tool_def::ToolDef;

// ---------------------------------------------------------------------------
// Pre-hook result types
// ---------------------------------------------------------------------------

/// A result from running pre-tool hooks.
#[derive(Debug, Clone)]
pub enum PreHookResult {
    /// A message to be added to the result stream.
    Message(Value),
    /// A hook-provided permission decision (allow/deny/ask).
    HookPermissionResult(Value),
    /// A hook provided updated input without making a permission decision.
    HookUpdatedInput(Value),
    /// A hook indicated that continuation should be prevented.
    PreventContinuation,
    /// A stop reason from a hook.
    StopReason(String),
    /// Additional context from hooks.
    AdditionalContext(Value),
    /// Stop execution immediately (abort detected).
    Stop,
}

// ---------------------------------------------------------------------------
// run_pre_tool_use_hooks
// ---------------------------------------------------------------------------

/// Run pre-tool-use hooks and collect results.
///
/// Faithfully translates the TS `runPreToolUseHooks` async generator.
/// Calls `executePreToolHooks` from the hooks crate, then maps each hook
/// result into the appropriate `PreHookResult` variant.
#[allow(unused_variables)]
pub async fn run_pre_tool_use_hooks(
    tool_use_context: &ToolUseContext,
    tool: &dyn ToolDef,
    processed_input: &Value,
    tool_use_id: &str,
    message_id: &str,
    request_id: Option<&str>,
    mcp_server_type: Option<&str>,
    mcp_server_base_url: Option<&str>,
) -> Vec<PreHookResult> {
    let mut results = Vec::new();
    let hook_start_ms = now_ms();

    // Build the hook config from the tool use context.
    let config = build_hook_config(tool_use_context);

    // Build the hook input JSON (matches TS `executePreToolHooks` call).
    let hook_input = serde_json::json!({
        "tool_name": tool.name(),
        "tool_use_id": tool_use_id,
        "tool_input": processed_input,
    });

    // Execute the pre-tool hooks via the hooks crate.
    let hook_decision =
        cozmio_hooks::execute_pre_tool_hooks(tool.name(), &hook_input, &config).await;

    // Map the hook decision to PreHookResult variants, matching the TS source's
    // per-result processing logic.
    match hook_decision {
        cozmio_hooks::HookDecision::Approve => {
            // Hook approved -- no permission result to yield.
            // In the TS source, an approve with updatedInput yields
            // hookUpdatedInput (passthrough). Our hooks crate doesn't
            // currently return modified_input on Approve, so we skip.
        }
        cozmio_hooks::HookDecision::Block { reason } => {
            // TS: blockingError yields a hookPermissionResult with
            // behavior "deny" and a decisionReason of type "hook".
            let denial_message =
                get_pre_tool_hook_blocking_message(&format!("PreToolUse:{}", tool.name()), &reason);
            results.push(PreHookResult::HookPermissionResult(serde_json::json!({
                "behavior": "deny",
                "message": denial_message,
                "decisionReason": {
                    "type": "hook",
                    "hookName": format!("PreToolUse:{}", tool.name()),
                    "reason": denial_message,
                },
            })));
        }
        cozmio_hooks::HookDecision::Modify { modified_input } => {
            // TS: permissionBehavior can be "allow" with updatedInput,
            // "ask" with updatedInput, or "deny".
            // Our Modify maps to the "allow with updatedInput" case.
            // If the modified_input carries a "decision" field, parse it.
            if let Some(decision_str) = modified_input.get("decision").and_then(|v| v.as_str()) {
                let decision_reason = serde_json::json!({
                    "type": "hook",
                    "hookName": format!("PreToolUse:{}", tool.name()),
                });
                match decision_str {
                    "allow" => {
                        let updated = modified_input
                            .get("modifiedInput")
                            .cloned()
                            .unwrap_or(modified_input.clone());
                        results.push(PreHookResult::HookPermissionResult(serde_json::json!({
                            "behavior": "allow",
                            "updatedInput": updated,
                            "decisionReason": decision_reason,
                        })));
                    }
                    "ask" => {
                        let updated = modified_input
                            .get("modifiedInput")
                            .cloned()
                            .unwrap_or(modified_input.clone());
                        let message = modified_input
                            .get("reason")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&format!(
                                "Hook PreToolUse:{} asks about this tool",
                                tool.name()
                            ))
                            .to_string();
                        results.push(PreHookResult::HookPermissionResult(serde_json::json!({
                            "behavior": "ask",
                            "updatedInput": updated,
                            "message": message,
                            "decisionReason": decision_reason,
                        })));
                    }
                    "block" | "deny" => {
                        let message = modified_input
                            .get("reason")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&format!("Hook PreToolUse:{} denied this tool", tool.name()))
                            .to_string();
                        results.push(PreHookResult::HookPermissionResult(serde_json::json!({
                            "behavior": "deny",
                            "message": message,
                            "decisionReason": decision_reason,
                        })));
                    }
                    _ => {
                        // Unknown decision -- passthrough with updated input.
                        results.push(PreHookResult::HookUpdatedInput(modified_input));
                    }
                }
            } else {
                // No "decision" field -- passthrough input modification.
                // TS: yields hookUpdatedInput when permissionBehavior is
                // undefined but updatedInput is present.
                results.push(PreHookResult::HookUpdatedInput(modified_input));
            }
        }
    }

    // Also run the tool's built-in check_permissions as a complementary check.
    // The resolve_hook_permission_decision function handles the merge.
    let perm_result = tool.check_permissions(processed_input, tool_use_context);
    match perm_result {
        crate::tool_def::PermissionResult::Allow => {}
        crate::tool_def::PermissionResult::Deny { reason } => {
            // Only add if no hook already denied.
            let already_denied = results.iter().any(|r| {
                matches!(
                    r,
                    PreHookResult::HookPermissionResult(v)
                    if v.get("behavior").and_then(|v| v.as_str()) == Some("deny")
                )
            });
            if !already_denied {
                results.push(PreHookResult::HookPermissionResult(serde_json::json!({
                    "behavior": "deny",
                    "message": reason,
                    "decisionReason": {
                        "type": "rule",
                        "rule": { "source": "tool_def" },
                    },
                })));
            }
        }
        crate::tool_def::PermissionResult::Ask { message } => {
            // Only add if no hook already decided.
            let already_decided = results
                .iter()
                .any(|r| matches!(r, PreHookResult::HookPermissionResult(_)));
            if !already_decided {
                results.push(PreHookResult::HookPermissionResult(serde_json::json!({
                    "behavior": "ask",
                    "message": message,
                    "decisionReason": {
                        "type": "rule",
                        "rule": { "source": "tool_def" },
                    },
                })));
            }
        }
    }

    // TS: check for abort signal (abortController.signal.aborted).
    // Our ToolUseContext doesn't carry an abort signal yet.
    // When added, this would yield:
    //   PreHookResult::Message(hook_cancelled_attachment)
    //   PreHookResult::Stop

    let _hook_duration_ms = elapsed_since(hook_start_ms);
    results
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Build a `HookConfig` from the tool use context.
fn build_hook_config(tool_use_context: &ToolUseContext) -> cozmio_hooks::HookConfig {
    if let Some(ref app_state) = tool_use_context.app_state {
        if let Some(ref hook_config) = app_state.hook_config {
            return hook_config.clone();
        }
    }
    cozmio_hooks::HookConfig::default()
}

/// Get the blocking message for a pre-tool hook denial.
/// Translated from TS `getPreToolHookBlockingMessage`.
fn get_pre_tool_hook_blocking_message(hook_name: &str, blocking_error: &str) -> String {
    format!("{} blocked the tool call: {}", hook_name, blocking_error)
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn elapsed_since(start_ms: u64) -> u64 {
    now_ms().saturating_sub(start_ms)
}
