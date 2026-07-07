//! Permission check: rule-based permission pipeline.
//!
//! Pure functions that inspect rules against a tool permission context.
//! Translated from `permissions.ts`.

use std::collections::HashMap;

use super::permission_rule::{
    PermissionBehavior, PermissionRule, PermissionRuleSource, PermissionRuleValue,
};
use super::permission_setup_modes::{
    apply_permission_update, format_permission_source, PermissionUpdate as SetupPermissionUpdate,
    ToolPermissionContext,
};
use super::permission_types::{
    ExternalPermissionMode, PermissionDecisionReason, PermissionResult, PermissionUpdate,
    PermissionUpdateDestination,
};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Rule sources in priority order (matches the TS PERMISSION_RULE_SOURCES).
pub const PERMISSION_RULE_SOURCES: &[PermissionRuleSource] = &[
    PermissionRuleSource::PolicySettings,
    PermissionRuleSource::FlagSettings,
    PermissionRuleSource::UserSettings,
    PermissionRuleSource::ProjectSettings,
    PermissionRuleSource::LocalSettings,
    PermissionRuleSource::CliArg,
    PermissionRuleSource::Command,
    PermissionRuleSource::Session,
];

const BASH_TOOL_NAME: &str = "Bash";
#[allow(dead_code)]
const POWERSHELL_TOOL_NAME: &str = "PowerShell";
#[allow(dead_code)]
const AGENT_TOOL_NAME: &str = "Agent";

// ---------------------------------------------------------------------------
// Re-export rule parser (avoids circular imports)
// ---------------------------------------------------------------------------

use super::permission_rule_parser::{
    permission_rule_value_from_string, permission_rule_value_to_string,
};

// ---------------------------------------------------------------------------
// Display helpers
// ---------------------------------------------------------------------------

/// Returns a human-readable display string for a permission rule source.
pub fn permission_rule_source_display_string(source: &PermissionRuleSource) -> String {
    format_permission_source(source)
}

// ---------------------------------------------------------------------------
// Rule retrieval
// ---------------------------------------------------------------------------

/// Returns all allow rules from the context, parsed into `PermissionRule` structs.
pub fn get_allow_rules(context: &ToolPermissionContext) -> Vec<PermissionRule> {
    PERMISSION_RULE_SOURCES
        .iter()
        .flat_map(|source| {
            context
                .always_allow_rules
                .get(source)
                .map(|rules| rules.as_slice())
                .unwrap_or(&[])
                .iter()
                .map(|rule_string| PermissionRule {
                    source: source.clone(),
                    rule_behavior: PermissionBehavior::Allow,
                    rule_value: permission_rule_value_from_string(rule_string),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Returns all deny rules from the context.
pub fn get_deny_rules(context: &ToolPermissionContext) -> Vec<PermissionRule> {
    PERMISSION_RULE_SOURCES
        .iter()
        .flat_map(|source| {
            context
                .always_deny_rules
                .get(source)
                .map(|rules| rules.as_slice())
                .unwrap_or(&[])
                .iter()
                .map(|rule_string| PermissionRule {
                    source: source.clone(),
                    rule_behavior: PermissionBehavior::Deny,
                    rule_value: permission_rule_value_from_string(rule_string),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Returns all ask rules from the context.
pub fn get_ask_rules(context: &ToolPermissionContext) -> Vec<PermissionRule> {
    PERMISSION_RULE_SOURCES
        .iter()
        .flat_map(|source| {
            context
                .always_ask_rules
                .get(source)
                .map(|rules| rules.as_slice())
                .unwrap_or(&[])
                .iter()
                .map(|rule_string| PermissionRule {
                    source: source.clone(),
                    rule_behavior: PermissionBehavior::Ask,
                    rule_value: permission_rule_value_from_string(rule_string),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Tool matching
// ---------------------------------------------------------------------------

/// Lightweight tool descriptor for permission matching.
pub trait PermissionCheckTool {
    /// The canonical tool name.
    fn name(&self) -> &str;
    /// MCP server info string (e.g. "mcp__server1__tool1"), or None for builtins.
    fn mcp_info(&self) -> Option<&str>;
}

/// Check if the entire tool matches a rule (no rule_content on the rule).
///
/// For example, this matches `"Bash"` but not `"Bash(prefix:*)"` for BashTool.
/// Also matches MCP tools with a server name.
pub fn tool_matches_rule(tool: &dyn PermissionCheckTool, rule: &PermissionRule) -> bool {
    // Rule must not have content to match the entire tool
    if rule.rule_value.rule_content.is_some() {
        return false;
    }

    let name_for_rule_match = get_tool_name_for_permission_check(tool);

    // Direct tool name match
    if rule.rule_value.tool_name == name_for_rule_match {
        return true;
    }

    // MCP server-level permission: rule "mcp__server1" matches tool "mcp__server1__tool1"
    let rule_info = mcp_info_from_string(&rule.rule_value.tool_name);
    let tool_info = mcp_info_from_string(&name_for_rule_match);

    match (rule_info, tool_info) {
        (Some(ri), Some(ti)) => {
            (ri.tool_name.is_none() || ri.tool_name.as_deref() == Some("*"))
                && ri.server_name == ti.server_name
        }
        _ => false,
    }
}

/// Returns the tool name to use for permission checks.
/// For MCP tools, this is the fully qualified `mcp__server__tool` name.
pub fn get_tool_name_for_permission_check(tool: &dyn PermissionCheckTool) -> String {
    match tool.mcp_info() {
        Some(info) => info.to_string(),
        None => tool.name().to_string(),
    }
}

// ---------------------------------------------------------------------------
// Rule lookups
// ---------------------------------------------------------------------------

/// Check if the entire tool is listed in the always-allow rules.
pub fn tool_always_allowed_rule(
    context: &ToolPermissionContext,
    tool: &dyn PermissionCheckTool,
) -> Option<PermissionRule> {
    get_allow_rules(context)
        .into_iter()
        .find(|rule| tool_matches_rule(tool, rule))
}

/// Check if the tool is listed in the always-deny rules.
pub fn get_deny_rule_for_tool(
    context: &ToolPermissionContext,
    tool: &dyn PermissionCheckTool,
) -> Option<PermissionRule> {
    get_deny_rules(context)
        .into_iter()
        .find(|rule| tool_matches_rule(tool, rule))
}

/// Check if the tool is listed in the always-ask rules.
pub fn get_ask_rule_for_tool(
    context: &ToolPermissionContext,
    tool: &dyn PermissionCheckTool,
) -> Option<PermissionRule> {
    get_ask_rules(context)
        .into_iter()
        .find(|rule| tool_matches_rule(tool, rule))
}

/// Check if a specific agent is denied via Agent(agentType) syntax.
pub fn get_deny_rule_for_agent(
    context: &ToolPermissionContext,
    agent_tool_name: &str,
    agent_type: &str,
) -> Option<PermissionRule> {
    get_deny_rules(context).into_iter().find(|rule| {
        rule.rule_value.tool_name == agent_tool_name
            && rule.rule_value.rule_content.as_deref() == Some(agent_type)
    })
}

/// Filter agents to exclude those that are denied via Agent(agentType) syntax.
pub fn filter_denied_agents<T: AsRef<str>>(
    agent_types: &[T],
    context: &ToolPermissionContext,
    agent_tool_name: &str,
) -> Vec<String> {
    let denied: std::collections::HashSet<String> = get_deny_rules(context)
        .into_iter()
        .filter_map(|rule| {
            if rule.rule_value.tool_name == agent_tool_name
                && rule.rule_value.rule_content.is_some()
            {
                rule.rule_value.rule_content
            } else {
                None
            }
        })
        .collect();

    agent_types
        .iter()
        .map(|a| a.as_ref().to_string())
        .filter(|a| !denied.contains(a))
        .collect()
}

// ---------------------------------------------------------------------------
// Rule-by-contents lookup
// ---------------------------------------------------------------------------

/// Map of rule contents to the associated rule for a given tool name and behavior.
pub fn get_rule_by_contents_for_tool_name(
    context: &ToolPermissionContext,
    tool_name: &str,
    behavior: PermissionBehavior,
) -> HashMap<String, PermissionRule> {
    let rules = match behavior {
        PermissionBehavior::Allow => get_allow_rules(context),
        PermissionBehavior::Deny => get_deny_rules(context),
        PermissionBehavior::Ask => get_ask_rules(context),
    };

    let mut result = HashMap::new();
    for rule in rules {
        if rule.rule_value.tool_name == tool_name
            && rule.rule_value.rule_content.is_some()
            && rule.rule_behavior == behavior
        {
            if let Some(ref content) = rule.rule_value.rule_content {
                result.insert(content.clone(), rule);
            }
        }
    }
    result
}

// ---------------------------------------------------------------------------
// Permission request message
// ---------------------------------------------------------------------------

/// Creates a permission request message that explains the permission request.
pub fn create_permission_request_message(
    tool_name: &str,
    decision_reason: Option<&PermissionDecisionReason>,
    classifier_enabled: bool,
) -> String {
    if let Some(reason) = decision_reason {
        match reason {
            PermissionDecisionReason::Classifier {
                classifier, reason, ..
            } => {
                if classifier_enabled {
                    return format!(
                        "Classifier '{}' requires approval for this {} command: {}",
                        classifier, tool_name, reason
                    );
                }
            }
            PermissionDecisionReason::Hook {
                hook_name, reason, ..
            } => {
                return if let Some(r) = reason {
                    format!("Hook '{}' blocked this action: {}", hook_name, r)
                } else {
                    format!(
                        "Hook '{}' requires approval for this {} command",
                        hook_name, tool_name
                    )
                };
            }
            PermissionDecisionReason::Rule { rule } => {
                let rule_string = permission_rule_value_to_string(&rule.rule_value);
                let source_string = permission_rule_source_display_string(&rule.source);
                return format!(
                    "Permission rule '{}' from {} requires approval for this {} command",
                    rule_string, source_string, tool_name
                );
            }
            PermissionDecisionReason::SubcommandResults { reasons } => {
                let needs_approval: Vec<String> = reasons
                    .iter()
                    .filter(|(_, result)| {
                        matches!(
                            result,
                            PermissionResult::Ask(_) | PermissionResult::Passthrough { .. }
                        )
                    })
                    .map(|(cmd, _)| {
                        if tool_name == BASH_TOOL_NAME {
                            extract_command_without_redirections(cmd)
                        } else {
                            cmd.clone()
                        }
                    })
                    .collect();

                if !needs_approval.is_empty() {
                    let n = needs_approval.len();
                    let parts = needs_approval.join(", ");
                    let verb = if n == 1 { "requires" } else { "require" };
                    return format!(
                        "This {} command contains multiple operations. The following {} {}: {}",
                        tool_name, n, verb, parts
                    );
                }
                return format!(
                    "This {} command contains multiple operations that require approval",
                    tool_name
                );
            }
            PermissionDecisionReason::PermissionPromptTool {
                permission_prompt_tool_name,
                ..
            } => {
                return format!(
                    "Tool '{}' requires approval for this {} command",
                    permission_prompt_tool_name, tool_name
                );
            }
            PermissionDecisionReason::SandboxOverride { .. } => {
                return "Run outside of the sandbox".to_string();
            }
            PermissionDecisionReason::WorkingDir { reason } => {
                return reason.clone();
            }
            PermissionDecisionReason::SafetyCheck { reason, .. }
            | PermissionDecisionReason::Other { reason } => {
                return reason.clone();
            }
            PermissionDecisionReason::Mode { mode } => {
                let mode_title = permission_mode_title(mode);
                return format!(
                    "Current permission mode ({}) requires approval for this {} command",
                    mode_title, tool_name
                );
            }
            PermissionDecisionReason::AsyncAgent { reason } => {
                return reason.clone();
            }
        }
    }

    format!(
        "Claude requested permissions to use {}, but you haven't granted it yet.",
        tool_name
    )
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Extract command without output redirections for display.
fn extract_command_without_redirections(cmd: &str) -> String {
    // Simplified: strip trailing > or >> redirects
    let re = regex::Regex::new(r"\s*(?:>>|>)\s*\S+\s*$")
        .unwrap_or_else(|_| regex::Regex::new(r"$").unwrap());
    let stripped = re.replace(cmd, "").to_string();
    if stripped != cmd {
        stripped
    } else {
        cmd.to_string()
    }
}

/// Display title for a permission mode.
fn permission_mode_title(mode: &crate::PermissionMode) -> &'static str {
    match mode {
        crate::PermissionMode::Default => "Default",
        crate::PermissionMode::Plan => "Plan",
        crate::PermissionMode::AcceptEdits => "Accept Edits",
        crate::PermissionMode::BypassPermissions => "Bypass Permissions",
        crate::PermissionMode::DontAsk => "Don't Ask",
        crate::PermissionMode::Auto => "Auto",
        crate::PermissionMode::Bubble => "Bubble",
    }
}

/// Extract updated_input from a permission result, falling back to original.
pub fn get_updated_input_or_fallback(
    permission_result: &PermissionResult,
    fallback: &serde_json::Value,
) -> serde_json::Value {
    match permission_result {
        PermissionResult::Allow(a) => a.updated_input.as_ref().unwrap_or(fallback).clone(),
        _ => fallback.clone(),
    }
}

// ---------------------------------------------------------------------------
// MCP info parsing
// ---------------------------------------------------------------------------

/// Parsed MCP tool/server info.
struct McpInfo {
    server_name: String,
    tool_name: Option<String>,
}

/// Convert a PermissionUpdateDestination to a PermissionRuleSource for use
/// with the setup_modes PermissionUpdate.
fn destination_to_source(dest: &PermissionUpdateDestination) -> Option<PermissionRuleSource> {
    match dest {
        PermissionUpdateDestination::UserSettings => Some(PermissionRuleSource::UserSettings),
        PermissionUpdateDestination::ProjectSettings => Some(PermissionRuleSource::ProjectSettings),
        PermissionUpdateDestination::LocalSettings => Some(PermissionRuleSource::LocalSettings),
        PermissionUpdateDestination::Session => Some(PermissionRuleSource::Session),
        PermissionUpdateDestination::CliArg => Some(PermissionRuleSource::CliArg),
    }
}

/// Convert a PermissionUpdate (from permission_types) to a SetupPermissionUpdate
/// (from permission_setup_modes) so it can be applied to a ToolPermissionContext.
fn permission_update_to_setup(update: &PermissionUpdate) -> Option<SetupPermissionUpdate> {
    match update {
        PermissionUpdate::AddRules {
            destination,
            rules,
            behavior,
        } => Some(SetupPermissionUpdate::AddRules {
            rules: rules.clone(),
            behavior: *behavior,
            destination: destination_to_source(destination)?,
        }),
        PermissionUpdate::ReplaceRules {
            destination,
            rules,
            behavior,
        } => Some(SetupPermissionUpdate::ReplaceRules {
            rules: rules.clone(),
            behavior: *behavior,
            destination: destination_to_source(destination)?,
        }),
        PermissionUpdate::RemoveRules {
            destination,
            rules,
            behavior,
        } => Some(SetupPermissionUpdate::RemoveRules {
            rules: rules.clone(),
            behavior: *behavior,
            destination: destination_to_source(destination)?,
        }),
        PermissionUpdate::SetMode { destination, mode } => {
            let ext_mode = match mode {
                ExternalPermissionMode::Default => crate::PermissionMode::Default,
                ExternalPermissionMode::Plan => crate::PermissionMode::Plan,
                ExternalPermissionMode::AcceptEdits => crate::PermissionMode::AcceptEdits,
                ExternalPermissionMode::BypassPermissions => {
                    crate::PermissionMode::BypassPermissions
                }
                ExternalPermissionMode::DontAsk => crate::PermissionMode::DontAsk,
            };
            Some(SetupPermissionUpdate::SetMode {
                mode: ext_mode,
                destination: destination_to_source(destination)?,
            })
        }
        PermissionUpdate::AddDirectories {
            destination,
            directories,
        } => Some(SetupPermissionUpdate::AddDirectories {
            directories: directories.clone(),
            destination: destination_to_source(destination)?,
        }),
        PermissionUpdate::RemoveDirectories {
            destination,
            directories,
        } => Some(SetupPermissionUpdate::RemoveDirectories {
            directories: directories.clone(),
            destination: destination_to_source(destination)?,
        }),
    }
}

/// Parse an MCP info string like "mcp__server1__tool1" into its components.
fn mcp_info_from_string(name: &str) -> Option<McpInfo> {
    if !name.starts_with("mcp__") {
        return None;
    }
    let rest = &name[5..]; // strip "mcp__"
    let parts: Vec<&str> = rest.splitn(2, "__").collect();
    if parts.len() < 2 {
        // "mcp__server1" — server-level rule
        let server = parts.first()?;
        return Some(McpInfo {
            server_name: server.to_string(),
            tool_name: None,
        });
    }
    let server = parts.first()?;
    Some(McpInfo {
        server_name: server.to_string(),
        tool_name: Some(parts[1].to_string()),
    })
}

// ---------------------------------------------------------------------------
// Convert rules to updates
// ---------------------------------------------------------------------------

/// Convert a list of permission rules into a list of permission updates,
/// grouped by source and behavior.
pub fn convert_rules_to_updates(
    rules: &[PermissionRule],
    update_type: RuleUpdateType,
) -> Vec<PermissionUpdate> {
    let mut grouped: HashMap<String, Vec<PermissionRuleValue>> = HashMap::new();
    for rule in rules {
        let key = format!(
            "{:?}:{}",
            rule.source,
            match rule.rule_behavior {
                PermissionBehavior::Allow => "allow",
                PermissionBehavior::Deny => "deny",
                PermissionBehavior::Ask => "ask",
            }
        );
        grouped
            .entry(key)
            .or_default()
            .push(rule.rule_value.clone());
    }

    let mut updates = Vec::new();
    for (key, rule_values) in grouped {
        let parts: Vec<&str> = key.splitn(2, ':').collect();
        if parts.len() != 2 {
            continue;
        }
        let source: PermissionRuleSource = serde_json::from_str(&format!("\"{}\"", parts[0]))
            .unwrap_or(PermissionRuleSource::Session);
        let behavior: PermissionBehavior = match parts[1] {
            "allow" => PermissionBehavior::Allow,
            "deny" => PermissionBehavior::Deny,
            "ask" => PermissionBehavior::Ask,
            _ => continue,
        };
        let dest = match source_to_destination(&source) {
            Some(d) => d,
            None => continue,
        };
        match update_type {
            RuleUpdateType::AddRules => updates.push(PermissionUpdate::AddRules {
                destination: dest,
                rules: rule_values,
                behavior,
            }),
            RuleUpdateType::ReplaceRules => updates.push(PermissionUpdate::ReplaceRules {
                destination: dest,
                rules: rule_values,
                behavior,
            }),
        }
    }
    updates
}

/// Type of rule update operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleUpdateType {
    AddRules,
    ReplaceRules,
}

fn source_to_destination(source: &PermissionRuleSource) -> Option<PermissionUpdateDestination> {
    match source {
        PermissionRuleSource::UserSettings => Some(PermissionUpdateDestination::UserSettings),
        PermissionRuleSource::ProjectSettings => Some(PermissionUpdateDestination::ProjectSettings),
        PermissionRuleSource::LocalSettings => Some(PermissionUpdateDestination::LocalSettings),
        PermissionRuleSource::Session => Some(PermissionUpdateDestination::Session),
        PermissionRuleSource::CliArg => Some(PermissionUpdateDestination::CliArg),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Apply rules to context
// ---------------------------------------------------------------------------

/// Apply permission rules to context (additive -- for initial setup).
pub fn apply_permission_rules_to_permission_context(
    tool_permission_context: &ToolPermissionContext,
    rules: &[PermissionRule],
) -> ToolPermissionContext {
    let updates = convert_rules_to_updates(rules, RuleUpdateType::AddRules);
    apply_permission_updates(tool_permission_context, &updates)
}

/// Apply multiple permission updates to a context.
pub fn apply_permission_updates(
    context: &ToolPermissionContext,
    updates: &[PermissionUpdate],
) -> ToolPermissionContext {
    let mut ctx = context.clone();
    for update in updates {
        if let Some(setup_update) = permission_update_to_setup(update) {
            ctx = apply_permission_update(&ctx, &setup_update);
        }
    }
    ctx
}

// ---------------------------------------------------------------------------
// Sync permission rules from disk
// ---------------------------------------------------------------------------

/// Whether managed-only permission rules are enforced.
pub fn should_allow_managed_permission_rules_only() -> bool {
    // Check policy settings for managed-only flag
    std::env::var("CLAUDE_CODE_MANAGED_PERMISSION_RULES_ONLY")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Sync permission rules from disk (replacement -- for settings changes).
pub fn sync_permission_rules_from_disk(
    tool_permission_context: &ToolPermissionContext,
    rules: &[PermissionRule],
) -> ToolPermissionContext {
    let mut context = tool_permission_context.clone();

    let should_clear_non_policy = should_allow_managed_permission_rules_only();

    if should_clear_non_policy {
        let sources_to_clear = [
            PermissionUpdateDestination::UserSettings,
            PermissionUpdateDestination::ProjectSettings,
            PermissionUpdateDestination::LocalSettings,
            PermissionUpdateDestination::CliArg,
            PermissionUpdateDestination::Session,
        ];
        let behaviors = [
            PermissionBehavior::Allow,
            PermissionBehavior::Deny,
            PermissionBehavior::Ask,
        ];
        for source in &sources_to_clear {
            for behavior in &behaviors {
                context = apply_permission_update(
                    &context,
                    &SetupPermissionUpdate::ReplaceRules {
                        rules: vec![],
                        behavior: *behavior,
                        destination: destination_to_source(source)
                            .unwrap_or(PermissionRuleSource::Session),
                    },
                );
            }
        }
    }

    // Clear all disk-based source:behavior combos before applying new rules
    let disk_sources = [
        PermissionUpdateDestination::UserSettings,
        PermissionUpdateDestination::ProjectSettings,
        PermissionUpdateDestination::LocalSettings,
    ];
    let behaviors = [
        PermissionBehavior::Allow,
        PermissionBehavior::Deny,
        PermissionBehavior::Ask,
    ];
    for disk_source in &disk_sources {
        for behavior in &behaviors {
            context = apply_permission_update(
                &context,
                &SetupPermissionUpdate::ReplaceRules {
                    rules: vec![],
                    behavior: *behavior,
                    destination: destination_to_source(disk_source)
                        .unwrap_or(PermissionRuleSource::Session),
                },
            );
        }
    }

    let updates = convert_rules_to_updates(rules, RuleUpdateType::ReplaceRules);
    apply_permission_updates(&context, &updates)
}
