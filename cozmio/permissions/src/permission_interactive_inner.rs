//! Inner permission pipeline: rule-based checks, bypass logic, and
//! passthrough-to-ask conversion.
//!
//! Contains `has_permissions_to_use_tool_inner` (steps 1-3 of the full
//! pipeline), `check_rule_based_permissions`, `delete_permission_rule`,
//! sandbox helpers, and the `get_updated_input` helper.

use super::permission_check::{
    create_permission_request_message, get_ask_rule_for_tool, get_deny_rule_for_tool,
    get_updated_input_or_fallback, tool_always_allowed_rule,
};
use super::permission_interactive::AbortError;
use super::permission_setup_modes::{
    apply_permission_update, PermissionUpdate, ToolPermissionContext,
};
use super::permission_types::{
    PermissionAskDecision, PermissionBehavior, PermissionDecision, PermissionDecisionReason,
    PermissionDenyDecision, PermissionResult, PermissionRule, PermissionRuleSource,
};
use crate::PermissionMode;

// ---------------------------------------------------------------------------
// Constants (shared with sibling modules)
// ---------------------------------------------------------------------------

pub(super) const BASH_TOOL_NAME: &str = "Bash";
pub(super) const POWERSHELL_TOOL_NAME: &str = "PowerShell";
pub(super) const AGENT_TOOL_NAME: &str = "Agent";
pub(super) const REPL_TOOL_NAME: &str = "REPL";

// ---------------------------------------------------------------------------
// Inner pipeline (steps 1-3)
// ---------------------------------------------------------------------------

pub(super) async fn has_permissions_to_use_tool_inner(
    tool: &dyn super::permission_interactive::PermissionTool,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
) -> Result<PermissionDecision, AbortError> {
    // Cast to PermissionCheckTool for rule lookup functions
    let check_tool: &dyn super::permission_check::PermissionCheckTool = tool;
    // 1a. Entire tool is denied
    if let Some(deny_rule) = get_deny_rule_for_tool(context, check_tool) {
        return Ok(PermissionDecision::Deny(PermissionDenyDecision {
            message: format!("Permission to use {} has been denied.", tool.name()),
            decision_reason: PermissionDecisionReason::Rule { rule: deny_rule },
            tool_use_id: None,
        }));
    }

    // 1b. Entire tool should always ask
    if let Some(ask_rule) = get_ask_rule_for_tool(context, check_tool) {
        // When autoAllowBashIfSandboxed is on, sandboxed commands skip the ask
        // rule and auto-allow via Bash's checkPermissions. Commands that won't
        // be sandboxed still need to respect the ask rule.
        let can_sandbox_auto_allow = tool.name() == BASH_TOOL_NAME
            && is_sandboxing_enabled()
            && is_auto_allow_bash_if_sandboxed_enabled()
            && should_use_sandbox(input);

        if !can_sandbox_auto_allow {
            return Ok(PermissionDecision::Ask(PermissionAskDecision {
                message: create_permission_request_message(tool.name(), None, true),
                decision_reason: Some(PermissionDecisionReason::Rule { rule: ask_rule }),
                ..Default::default()
            }));
        }
        // Fall through to let Bash's checkPermissions handle command-specific rules
    }

    // 1c. Tool-specific permission check
    // Try to parse the input through the tool's schema; if parsing fails,
    // fall through with the default passthrough result.
    let parsed_input = tool.input_schema_parse(input);
    let input_for_check = parsed_input.as_ref().unwrap_or(input);
    let tool_result: PermissionResult = tool.check_permissions(input_for_check, context).await;

    // 1d. Tool implementation denied
    if let PermissionResult::Deny(ref d) = tool_result {
        return Ok(PermissionDecision::Deny(d.clone()));
    }

    // 1e. Tool requires user interaction even in bypass mode
    if tool.requires_user_interaction() {
        if let PermissionResult::Ask(ref ask) = tool_result {
            return Ok(PermissionDecision::Ask(ask.clone()));
        }
    }

    // 1f. Content-specific ask rules from tool.checkPermissions
    if let PermissionResult::Ask(ref ask) = tool_result {
        if let Some(ref reason) = ask.decision_reason {
            if let PermissionDecisionReason::Rule { rule } = reason {
                if rule.rule_behavior == PermissionBehavior::Ask {
                    return Ok(PermissionDecision::Ask(ask.clone()));
                }
            }
        }
    }

    // 1g. Safety checks are bypass-immune
    if let PermissionResult::Ask(ref ask) = tool_result {
        if let Some(ref reason) = ask.decision_reason {
            if matches!(reason, PermissionDecisionReason::SafetyCheck { .. }) {
                return Ok(PermissionDecision::Ask(ask.clone()));
            }
        }
    }

    // 2a. Check bypass permissions mode
    let should_bypass = context.mode == PermissionMode::BypassPermissions
        || (context.mode == PermissionMode::Plan && context.is_bypass_permissions_mode_available);

    if should_bypass {
        let updated_input = get_updated_input(&tool_result, input);
        return Ok(PermissionDecision::Allow(
            super::permission_types::PermissionAllowDecision {
                updated_input: Some(updated_input),
                decision_reason: Some(PermissionDecisionReason::Mode {
                    mode: context.mode.clone(),
                }),
                ..Default::default()
            },
        ));
    }

    // 2b. Entire tool is always allowed
    if let Some(allow_rule) = tool_always_allowed_rule(context, check_tool) {
        let updated_input = get_updated_input(&tool_result, input);
        return Ok(PermissionDecision::Allow(
            super::permission_types::PermissionAllowDecision {
                updated_input: Some(updated_input),
                decision_reason: Some(PermissionDecisionReason::Rule { rule: allow_rule }),
                ..Default::default()
            },
        ));
    }

    // 3. Convert passthrough -> ask
    let result = match &tool_result {
        PermissionResult::Passthrough {
            message: _,
            decision_reason,
            ..
        } => PermissionDecision::Ask(PermissionAskDecision {
            message: create_permission_request_message(tool.name(), decision_reason.as_ref(), true),
            decision_reason: decision_reason.clone(),
            ..Default::default()
        }),
        PermissionResult::Ask(ask) => PermissionDecision::Ask(ask.clone()),
        PermissionResult::Allow(a) => PermissionDecision::Allow(a.clone()),
        PermissionResult::Deny(d) => PermissionDecision::Deny(d.clone()),
    };

    Ok(result)
}

// ---------------------------------------------------------------------------
// check_rule_based_permissions
// ---------------------------------------------------------------------------

/// Check only the rule-based steps of the permission pipeline -- the subset
/// that `bypassPermissions` mode respects (everything before step 2a).
///
/// Returns a deny/ask decision if a rule blocks the tool, or `None` if no
/// rule objects.
///
/// Unlike `has_permissions_to_use_tool`, this does NOT run the auto mode
/// classifier, mode-based transforms (dontAsk/auto/asyncAgent),
/// PermissionRequest hooks, or bypassPermissions / always-allowed checks.
///
/// Caller must pre-check `tool.requires_user_interaction()` -- step 1e is
/// not replicated.
pub async fn check_rule_based_permissions(
    tool: &dyn super::permission_interactive::PermissionTool,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
) -> Option<PermissionDecision> {
    let check_tool: &dyn super::permission_check::PermissionCheckTool = tool;
    // 1a. Entire tool is denied by rule
    if let Some(deny_rule) = get_deny_rule_for_tool(context, check_tool) {
        return Some(PermissionDecision::Deny(PermissionDenyDecision {
            message: format!("Permission to use {} has been denied.", tool.name()),
            decision_reason: PermissionDecisionReason::Rule { rule: deny_rule },
            tool_use_id: None,
        }));
    }

    // 1b. Entire tool has an ask rule
    if let Some(ask_rule) = get_ask_rule_for_tool(context, check_tool) {
        let can_sandbox_auto_allow = tool.name() == BASH_TOOL_NAME
            && is_sandboxing_enabled()
            && is_auto_allow_bash_if_sandboxed_enabled()
            && should_use_sandbox(input);

        if !can_sandbox_auto_allow {
            return Some(PermissionDecision::Ask(PermissionAskDecision {
                message: create_permission_request_message(tool.name(), None, true),
                decision_reason: Some(PermissionDecisionReason::Rule { rule: ask_rule }),
                ..Default::default()
            }));
        }
    }

    // 1c. Tool-specific permission check
    let parsed_input = tool.input_schema_parse(input);
    let input_for_check = parsed_input.as_ref().unwrap_or(input);
    let tool_result: PermissionResult = tool.check_permissions(input_for_check, context).await;

    // 1d. Tool implementation denied
    if let PermissionResult::Deny(ref d) = tool_result {
        return Some(PermissionDecision::Deny(d.clone()));
    }

    // 1f. Content-specific ask rules from tool.checkPermissions
    if let PermissionResult::Ask(ref ask) = tool_result {
        if let Some(ref reason) = ask.decision_reason {
            if let PermissionDecisionReason::Rule { rule } = reason {
                if rule.rule_behavior == PermissionBehavior::Ask {
                    return Some(PermissionDecision::Ask(ask.clone()));
                }
            }
        }
    }

    // 1g. Safety checks are bypass-immune
    if let PermissionResult::Ask(ref ask) = tool_result {
        if let Some(ref reason) = ask.decision_reason {
            if matches!(reason, PermissionDecisionReason::SafetyCheck { .. }) {
                return Some(PermissionDecision::Ask(ask.clone()));
            }
        }
    }

    None
}

// ---------------------------------------------------------------------------
// delete_permission_rule
// ---------------------------------------------------------------------------

/// Delete a permission rule from the context and (for disk-backed sources)
/// from the settings file.
///
/// Returns the updated context. The caller is responsible for persisting
/// changes to disk via `permissions_loader` for editable sources.
pub fn delete_permission_rule(
    context: &ToolPermissionContext,
    rule: &PermissionRule,
) -> Result<ToolPermissionContext, String> {
    match rule.source {
        PermissionRuleSource::PolicySettings
        | PermissionRuleSource::FlagSettings
        | PermissionRuleSource::Command => {
            return Err("Cannot delete permission rules from read-only settings".to_string());
        }
        _ => {}
    }

    let updated_context = apply_permission_update(
        context,
        &PermissionUpdate::RemoveRules {
            rules: vec![rule.rule_value.clone()],
            behavior: rule.rule_behavior,
            destination: rule.source.clone(),
        },
    );

    // Disk persistence is handled by the caller via the permissions_loader.
    Ok(updated_context)
}

// ---------------------------------------------------------------------------
// Sandbox helpers
// ---------------------------------------------------------------------------

/// Whether sandbox auto-allow is enabled for Bash.
pub(super) fn is_auto_allow_bash_if_sandboxed_enabled() -> bool {
    std::env::var("CLAUDE_CODE_AUTO_ALLOW_BASH_IF_SANDBOXED")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Whether sandboxing is enabled.
pub(super) fn is_sandboxing_enabled() -> bool {
    std::env::var("CLAUDE_CODE_SANDBOX")
        .map(|v| !v.is_empty() && v != "0" && !v.eq_ignore_ascii_case("false"))
        .unwrap_or(false)
}

/// Whether a given Bash command input should use the sandbox.
pub(super) fn should_use_sandbox(_input: &serde_json::Value) -> bool {
    // Simplified: if sandboxing is enabled, commands should be sandboxed.
    // A full implementation would check for excluded commands and
    // dangerouslyDisableSandbox flags in the input.
    is_sandboxing_enabled()
}

/// Whether PowerShell auto mode is enabled.
pub fn is_powershell_auto_mode_enabled() -> bool {
    std::env::var("POWERSHELL_AUTO_MODE")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Extract updated_input from a permission result, falling back to the
/// original input.
fn get_updated_input(
    permission_result: &PermissionResult,
    fallback: &serde_json::Value,
) -> serde_json::Value {
    get_updated_input_or_fallback(permission_result, fallback)
}
