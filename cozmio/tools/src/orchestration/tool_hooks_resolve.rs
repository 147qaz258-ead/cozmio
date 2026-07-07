#![allow(unused, dead_code, non_snake_case)]
//! Hook permission resolution.
//!
//! Translated from claude-code `toolHooks.ts` (`resolveHookPermissionDecision`).
//!
//! Encapsulates the invariant that hook "allow" does NOT bypass settings.json
//! deny/ask rules -- `checkRuleBasedPermissions` still applies. Also handles
//! the `requiresUserInteraction` / `requireCanUseTool` guards and the "ask"
//! `forceDecision` passthrough.

use serde_json::Value;

use crate::tool_context::ToolUseContext;
use crate::tool_def::{PermissionResult, ToolDef};

// ---------------------------------------------------------------------------
// ResolvedPermissionDecision
// ---------------------------------------------------------------------------

/// The output of `resolve_hook_permission_decision`.
#[derive(Debug, Clone)]
pub struct ResolvedPermissionDecision {
    /// The behavior: "allow", "deny", or "ask".
    pub behavior: String,
    /// The full permission decision object.
    pub decision: Value,
    /// The (possibly updated) input.
    pub input: Value,
}

// ---------------------------------------------------------------------------
// resolve_hook_permission_decision
// ---------------------------------------------------------------------------

/// Resolve a PreToolUse hook's permission result into a final
/// `PermissionDecision`.
///
/// Faithfully translates the TS `resolveHookPermissionDecision`:
/// - Hook "allow" does NOT bypass deny/ask rules. Rule-based permissions
///   still apply.
/// - Hook "deny" is respected directly.
/// - No hook decision or "ask" falls through to normal permission flow,
///   possibly with `forceDecision` so the dialog shows the hook's ask message.
/// - Handles `requiresUserInteraction` and `requireCanUseTool` guards.
#[allow(unused_variables)]
pub async fn resolve_hook_permission_decision(
    hook_permission_result: Option<&Value>,
    tool: &dyn ToolDef,
    input: &Value,
    tool_use_context: &ToolUseContext,
    can_use_tool: &dyn Fn(&dyn ToolDef, &Value, &ToolUseContext) -> PermissionResult,
) -> ResolvedPermissionDecision {
    let behavior = hook_permission_result
        .and_then(|v| v.get("behavior"))
        .and_then(|v| v.as_str())
        .unwrap_or("");

    match behavior {
        "allow" => {
            let hook_input = hook_permission_result
                .and_then(|v| v.get("updatedInput"))
                .unwrap_or(input)
                .clone();

            // TS: Hook provided updatedInput for an interactive tool --
            // the hook IS the user interaction. Treat as non-interactive
            // for the rule-check path.
            let interaction_satisfied = tool_requires_user_interaction(tool)
                && hook_permission_result
                    .and_then(|v| v.get("updatedInput"))
                    .is_some();

            // TS: If the tool requires user interaction and it wasn't satisfied,
            // or if canUseTool is required, fall through to canUseTool.
            if (tool_requires_user_interaction(tool) && !interaction_satisfied)
                || tool_use_context.require_can_use_tool()
            {
                // TS: "Hook approved tool use for {tool.name}, but
                // canUseTool is required"
                let perm = can_use_tool(tool, &hook_input, tool_use_context);
                return map_permission_result(perm, hook_input, hook_permission_result);
            }

            // Hook allow skips the interactive prompt, but deny/ask rules
            // still apply.
            let rule_check = tool.check_permissions(&hook_input, tool_use_context);

            match rule_check {
                PermissionResult::Allow => {
                    // No rule override.
                    ResolvedPermissionDecision {
                        behavior: "allow".to_string(),
                        decision: hook_permission_result
                            .cloned()
                            .unwrap_or(serde_json::json!({"behavior": "allow"})),
                        input: hook_input,
                    }
                }
                PermissionResult::Deny { reason } => {
                    // Deny rule overrides hook approval.
                    ResolvedPermissionDecision {
                        behavior: "deny".to_string(),
                        decision: serde_json::json!({
                            "behavior": "deny",
                            "message": reason,
                        }),
                        input: hook_input,
                    }
                }
                PermissionResult::Ask { message } => {
                    // Ask rule requires prompt despite hook approval.
                    ResolvedPermissionDecision {
                        behavior: "ask".to_string(),
                        decision: serde_json::json!({
                            "behavior": "ask",
                            "message": message,
                        }),
                        input: hook_input,
                    }
                }
            }
        }
        "deny" => {
            // Hook deny is respected directly.
            ResolvedPermissionDecision {
                behavior: "deny".to_string(),
                decision: hook_permission_result
                    .cloned()
                    .unwrap_or(serde_json::json!({"behavior": "deny"})),
                input: input.clone(),
            }
        }
        // No hook decision or "ask" -- normal permission flow, possibly with
        // forceDecision so the dialog shows the hook's ask message.
        _ => {
            let force_decision = if behavior == "ask" {
                hook_permission_result.cloned()
            } else {
                None
            };

            let ask_input = if behavior == "ask" {
                hook_permission_result
                    .and_then(|v| v.get("updatedInput"))
                    .unwrap_or(input)
                    .clone()
            } else {
                input.clone()
            };

            let perm = can_use_tool(tool, &ask_input, tool_use_context);
            let mut resolved = map_permission_result(perm, ask_input, None);

            // If there was a forceDecision from the hook, include it.
            if let Some(force) = force_decision {
                if let Some(obj) = resolved.decision.as_object_mut() {
                    obj.insert("forceDecision".to_string(), force);
                }
            }

            resolved
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Map a `PermissionResult` from `canUseTool` into a `ResolvedPermissionDecision`.
fn map_permission_result(
    perm: PermissionResult,
    input: Value,
    hook_result: Option<&Value>,
) -> ResolvedPermissionDecision {
    match perm {
        PermissionResult::Allow => ResolvedPermissionDecision {
            behavior: "allow".to_string(),
            decision: hook_result
                .cloned()
                .unwrap_or(serde_json::json!({"behavior": "allow"})),
            input,
        },
        PermissionResult::Deny { reason } => ResolvedPermissionDecision {
            behavior: "deny".to_string(),
            decision: serde_json::json!({
                "behavior": "deny",
                "message": reason,
            }),
            input,
        },
        PermissionResult::Ask { message } => ResolvedPermissionDecision {
            behavior: "ask".to_string(),
            decision: serde_json::json!({
                "behavior": "ask",
                "message": message,
            }),
            input,
        },
    }
}

/// Check if a tool requires user interaction.
///
/// In the TS source, this calls `tool.requiresUserInteraction?.()`.
/// Our `ToolDef` trait doesn't have this method, so we check based
/// on tool capability.
fn tool_requires_user_interaction(tool: &dyn ToolDef) -> bool {
    // Tools with Write capability typically require user confirmation.
    matches!(tool.capability(), crate::tool_def::ToolCapability::Write)
}
