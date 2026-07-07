//! Detection of shadowed (unreachable) permission rules.
//!
//! Identifies permission rules that can never take effect because another
//! rule with higher precedence covers the same tool. Two kinds of shadowing
//! are detected:
//!
//! - **Deny-shadowing**: a tool-wide deny rule blocks a specific allow rule.
//! - **Ask-shadowing**: a tool-wide ask rule shadows a specific allow rule
//!   (the user will always be prompted first).

use super::shadowed_rule_types::*;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Tool name for the Bash tool, used in sandbox-auto-allow logic.
const BASH_TOOL_NAME: &str = "Bash";

// ---------------------------------------------------------------------------
// Shadow result (internal)
// ---------------------------------------------------------------------------

/// Outcome of checking whether a single rule is shadowed.
#[derive(Debug, Clone)]
enum ShadowResult {
    NotShadowed,
    Shadowed {
        shadowed_by: ShadowPermissionRule,
        shadow_type: ShadowType,
    },
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Check if a permission rule source is shared (visible to other users).
pub fn is_shared_setting_source(source: &PermissionRuleSource) -> bool {
    matches!(
        source,
        PermissionRuleSource::ProjectSettings
            | PermissionRuleSource::PolicySettings
            | PermissionRuleSource::Command
    )
}

fn format_source(source: &PermissionRuleSource) -> String {
    source.display_string()
}

fn generate_fix_suggestion(
    shadow_type: ShadowType,
    shadowing_rule: &ShadowPermissionRule,
    shadowed_rule: &ShadowPermissionRule,
) -> String {
    let shadowing_src = format_source(&shadowing_rule.source);
    let shadowed_src = format_source(&shadowed_rule.source);
    let tool = &shadowing_rule.rule_value.tool_name;
    let action = match shadow_type {
        ShadowType::Deny => "deny",
        ShadowType::Ask => "ask",
    };
    format!(
        "Remove the \"{}\" {} rule from {}, or remove the specific allow rule from {}",
        tool, action, shadowing_src, shadowed_src
    )
}

// ---------------------------------------------------------------------------
// Core shadow checks
// ---------------------------------------------------------------------------

/// Check if a specific allow rule is shadowed by an ask rule.
///
/// An allow rule is unreachable when there is a tool-wide ask rule for the
/// same tool. The ask rule takes precedence, making the specific allow rule
/// unreachable because the user will always be prompted first.
///
/// Exception: For Bash with sandbox auto-allow enabled, tool-wide ask rules
/// from personal settings don't shadow specific allow rules because sandboxed
/// commands are auto-allowed. Shared settings always warn because other team
/// members may not have sandbox enabled.
fn is_allow_rule_shadowed_by_ask_rule(
    allow_rule: &ShadowPermissionRule,
    ask_rules: &[&ShadowPermissionRule],
    options: &DetectUnreachableRulesOptions,
) -> ShadowResult {
    let tool_name = &allow_rule.rule_value.tool_name;
    let rule_content = &allow_rule.rule_value.rule_content;

    // Tool-wide allow rules cannot be shadowed by ask rules.
    if rule_content.is_none() {
        return ShadowResult::NotShadowed;
    }

    // Find any tool-wide ask rule for the same tool.
    let Some(shadowing) = ask_rules
        .iter()
        .find(|r| r.rule_value.tool_name == *tool_name && r.rule_value.rule_content.is_none())
    else {
        return ShadowResult::NotShadowed;
    };

    // Bash + sandbox: personal ask rules don't shadow (sandbox auto-allows).
    if tool_name == BASH_TOOL_NAME && options.sandbox_auto_allow_enabled {
        if !is_shared_setting_source(&shadowing.source) {
            return ShadowResult::NotShadowed;
        }
    }

    ShadowResult::Shadowed {
        shadowed_by: (*shadowing).clone(),
        shadow_type: ShadowType::Ask,
    }
}

/// Check if an allow rule is shadowed (completely blocked) by a deny rule.
///
/// Deny rules are checked first in the permission evaluation order, so the
/// allow rule will never be reached. This is more severe than ask-shadowing.
fn is_allow_rule_shadowed_by_deny_rule(
    allow_rule: &ShadowPermissionRule,
    deny_rules: &[&ShadowPermissionRule],
) -> ShadowResult {
    let tool_name = &allow_rule.rule_value.tool_name;
    let rule_content = &allow_rule.rule_value.rule_content;

    // Tool-wide allow rules are not "shadowed" by tool-wide deny rules.
    if rule_content.is_none() {
        return ShadowResult::NotShadowed;
    }

    let Some(shadowing) = deny_rules
        .iter()
        .find(|r| r.rule_value.tool_name == *tool_name && r.rule_value.rule_content.is_none())
    else {
        return ShadowResult::NotShadowed;
    };

    ShadowResult::Shadowed {
        shadowed_by: (*shadowing).clone(),
        shadow_type: ShadowType::Deny,
    }
}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Detect all unreachable permission rules in the given context.
///
/// Currently detects:
/// - Allow rules shadowed by tool-wide deny rules (completely blocked)
/// - Allow rules shadowed by tool-wide ask rules (will always prompt)
pub fn detect_unreachable_rules(
    context: &ToolPermissionContext,
    options: &DetectUnreachableRulesOptions,
) -> Vec<UnreachableRule> {
    let mut results = Vec::new();

    let allow_rules = context.get_allow_rules();
    let ask_rules = context.get_ask_rules();
    let deny_rules = context.get_deny_rules();

    for allow_rule in &allow_rules {
        // Check deny shadowing first (more severe).
        if let ShadowResult::Shadowed {
            shadowed_by,
            shadow_type,
        } = is_allow_rule_shadowed_by_deny_rule(allow_rule, &deny_rules)
        {
            let src = format_source(&shadowed_by.source);
            results.push(UnreachableRule {
                rule: (*allow_rule).clone(),
                reason: format!(
                    "Blocked by \"{}\" deny rule (from {})",
                    shadowed_by.rule_value.tool_name, src
                ),
                shadowed_by: shadowed_by.clone(),
                shadow_type,
                fix: generate_fix_suggestion(ShadowType::Deny, &shadowed_by, allow_rule),
            });
            continue; // Don't also report ask-shadowing if deny-shadowed.
        }

        // Check ask shadowing.
        if let ShadowResult::Shadowed {
            shadowed_by,
            shadow_type,
        } = is_allow_rule_shadowed_by_ask_rule(allow_rule, &ask_rules, options)
        {
            let src = format_source(&shadowed_by.source);
            results.push(UnreachableRule {
                rule: (*allow_rule).clone(),
                reason: format!(
                    "Shadowed by \"{}\" ask rule (from {})",
                    shadowed_by.rule_value.tool_name, src
                ),
                shadowed_by: shadowed_by.clone(),
                shadow_type,
                fix: generate_fix_suggestion(ShadowType::Ask, &shadowed_by, allow_rule),
            });
        }
    }

    results
}
