//! Permission setup: mode-related logic.
//!
//! Predicates for detecting dangerous / overly-broad permission rules and
//! helpers that strip or restore such rules when entering or leaving
//! auto mode. Ported from `permissionSetup.ts`.

use std::collections::HashMap;

use super::permission_rule::{
    PermissionBehavior, PermissionRule, PermissionRuleSource, PermissionRuleValue,
};
use super::permission_rule_parser::{
    normalize_legacy_tool_name, permission_rule_value_from_string, permission_rule_value_to_string,
};
use crate::PermissionMode;

// Tool name constants (must match the canonical tool names used throughout
// the codebase).
const BASH_TOOL_NAME: &str = "Bash";
const POWERSHELL_TOOL_NAME: &str = "PowerShell";
const AGENT_TOOL_NAME: &str = "Agent";

// Re-export the dangerous-pattern lists from the sibling module.
// `CROSS_PLATFORM_CODE_EXEC` and `DANGEROUS_BASH_PATTERNS` are expected as
// `&[&str]` constants in `super::dangerous_patterns`.
use super::dangerous_patterns::CROSS_PLATFORM_CODE_EXEC;
use super::dangerous_patterns::DANGEROUS_BASH_PATTERNS;

// ---------------------------------------------------------------------------
// DangerousPermissionInfo
// ---------------------------------------------------------------------------

/// Structured information about a single dangerous permission rule.
#[derive(Debug, Clone)]
pub struct DangerousPermissionInfo {
    pub rule_value: PermissionRuleValue,
    pub source: PermissionRuleSource,
    /// Formatted for display, e.g. `"Bash(*)"` or `"Bash(python:*)"`.
    pub rule_display: String,
    /// Formatted source for display, e.g. a file path or `"--allowed-tools"`.
    pub source_display: String,
}

// ---------------------------------------------------------------------------
// Dangerous-permission predicates
// ---------------------------------------------------------------------------

/// Checks if a Bash permission rule is dangerous for auto mode.
///
/// A rule is dangerous if it would auto-allow commands that execute arbitrary
/// code, bypassing the classifier's safety evaluation.
///
/// Dangerous patterns:
/// 1. Tool-level allow (`Bash` with no `rule_content`) -- allows ALL commands
/// 2. Prefix rules for script interpreters (`python:*`, `node:*`, etc.)
/// 3. Wildcard rules matching interpreters (`python*`, `node*`, etc.)
pub fn is_dangerous_bash_permission(tool_name: &str, rule_content: Option<&str>) -> bool {
    if tool_name != BASH_TOOL_NAME {
        return false;
    }

    // Tool-level allow (Bash with no content, or Bash(*)) -- allows ALL commands
    match rule_content {
        None | Some("") => return true,
        _ => {}
    }

    let content = rule_content.unwrap().trim().to_lowercase();

    // Standalone wildcard (*) matches everything
    if content == "*" {
        return true;
    }

    for pattern in DANGEROUS_BASH_PATTERNS.iter() {
        let lower_pattern = pattern.to_lowercase();

        // Exact match to the pattern itself (e.g., "python" as a rule)
        if content == lower_pattern {
            return true;
        }
        // Prefix syntax: "python:*" allows any python command
        if content == format!("{}:*", lower_pattern) {
            return true;
        }
        // Wildcard at end: "python*" matches python, python3, etc.
        if content == format!("{}*", lower_pattern) {
            return true;
        }
        // Wildcard with space: "python *" would match "python script.py"
        if content == format!("{} *", lower_pattern) {
            return true;
        }
        // Patterns like "python -*" which would match "python -c 'code'"
        let prefix = format!("{} -", lower_pattern);
        if content.starts_with(&prefix) && content.ends_with('*') {
            return true;
        }
    }

    false
}

/// Checks if a PowerShell permission rule is dangerous for auto mode.
///
/// PowerShell is case-insensitive, so rule content is lowercased before matching.
pub fn is_dangerous_power_shell_permission(tool_name: &str, rule_content: Option<&str>) -> bool {
    if tool_name != POWERSHELL_TOOL_NAME {
        return false;
    }

    // Tool-level allow
    match rule_content {
        None | Some("") => return true,
        _ => {}
    }

    let content = rule_content.unwrap().trim().to_lowercase();

    if content == "*" {
        return true;
    }

    // PS-specific cmdlet names (shared cross-platform patterns + PS-specific)
    let ps_patterns: Vec<&str> = {
        let mut v: Vec<&str> = CROSS_PLATFORM_CODE_EXEC.to_vec();
        let ps_specific: &[&str] = &[
            "pwsh",
            "powershell",
            "cmd",
            "wsl",
            "iex",
            "invoke-expression",
            "icm",
            "invoke-command",
            "start-process",
            "saps",
            "start",
            "start-job",
            "sajb",
            "start-threadjob",
            "register-objectevent",
            "register-engineevent",
            "register-wmievent",
            "register-scheduledjob",
            "new-pssession",
            "nsn",
            "enter-pssession",
            "etsn",
            "add-type",
            "new-object",
        ];
        v.extend_from_slice(ps_specific);
        v
    };

    for pattern in &ps_patterns {
        if content == *pattern {
            return true;
        }
        if content == format!("{}:*", pattern) {
            return true;
        }
        if content == format!("{}*", pattern) {
            return true;
        }
        if content == format!("{} *", pattern) {
            return true;
        }
        let prefix = format!("{} -", pattern);
        if content.starts_with(&prefix) && content.ends_with('*') {
            return true;
        }
        // .exe handling -- goes on the FIRST word
        let exe = match pattern.find(' ') {
            Some(sp) => format!("{}.exe{}", &pattern[..sp], &pattern[sp..]),
            None => format!("{}.exe", pattern),
        };
        if content == exe {
            return true;
        }
        if content == format!("{}:*", exe) {
            return true;
        }
        if content == format!("{}*", exe) {
            return true;
        }
        if content == format!("{} *", exe) {
            return true;
        }
        let exe_prefix = format!("{} -", exe);
        if content.starts_with(&exe_prefix) && content.ends_with('*') {
            return true;
        }
    }

    false
}

/// Checks if an Agent (sub-agent) permission rule is dangerous for auto mode.
///
/// Any Agent allow rule would auto-approve sub-agent spawns before the auto
/// mode classifier can evaluate the sub-agent's prompt, defeating delegation
/// attack prevention.
pub fn is_dangerous_task_permission(tool_name: &str, _rule_content: Option<&str>) -> bool {
    normalize_legacy_tool_name(tool_name) == AGENT_TOOL_NAME
}

/// Checks if a permission rule is dangerous for auto mode.
///
/// A rule is dangerous if it would auto-allow actions before the auto mode
/// classifier can evaluate them, bypassing safety checks.
fn is_dangerous_classifier_permission(
    tool_name: &str,
    rule_content: Option<&str>,
    user_type: Option<&str>,
) -> bool {
    // Ant-only: Tmux send-keys executes arbitrary shell, bypassing classifier
    if user_type == Some("ant") && tool_name == "Tmux" {
        return true;
    }
    is_dangerous_bash_permission(tool_name, rule_content)
        || is_dangerous_power_shell_permission(tool_name, rule_content)
        || is_dangerous_task_permission(tool_name, rule_content)
}

/// Finds all dangerous permissions from rules loaded from disk and CLI
/// arguments. Returns structured info about each dangerous permission found.
pub fn find_dangerous_classifier_permissions(
    rules: &[PermissionRule],
    cli_allowed_tools: &[String],
    user_type: Option<&str>,
) -> Vec<DangerousPermissionInfo> {
    let mut dangerous: Vec<DangerousPermissionInfo> = Vec::new();

    // Check rules loaded from settings
    for rule in rules {
        if rule.rule_behavior == PermissionBehavior::Allow
            && is_dangerous_classifier_permission(
                &rule.rule_value.tool_name,
                rule.rule_value.rule_content.as_deref(),
                user_type,
            )
        {
            let rule_string = match &rule.rule_value.rule_content {
                Some(rc) => format!("{}({})", rule.rule_value.tool_name, rc),
                None => format!("{}(*)", rule.rule_value.tool_name),
            };
            dangerous.push(DangerousPermissionInfo {
                rule_value: rule.rule_value.clone(),
                source: rule.source.clone(),
                rule_display: rule_string,
                source_display: format_permission_source(&rule.source),
            });
        }
    }

    // Check CLI --allowed-tools arguments
    for tool_spec in cli_allowed_tools {
        if let Some((tool_name, rule_content)) = parse_tool_spec(tool_spec) {
            if is_dangerous_classifier_permission(&tool_name, rule_content.as_deref(), user_type) {
                dangerous.push(DangerousPermissionInfo {
                    rule_value: PermissionRuleValue {
                        tool_name,
                        rule_content,
                    },
                    source: PermissionRuleSource::CliArg,
                    rule_display: tool_spec.clone(),
                    source_display: "--allowed-tools".to_string(),
                });
            }
        }
    }

    dangerous
}

// ---------------------------------------------------------------------------
// Overly-broad predicates
// ---------------------------------------------------------------------------

/// Checks if a Bash allow rule is overly broad (equivalent to YOLO mode).
///
/// Matches: `Bash`, `Bash(*)`, `Bash()` -- all parse to no `rule_content`.
pub fn is_overly_broad_bash_allow_rule(rule_value: &PermissionRuleValue) -> bool {
    rule_value.tool_name == BASH_TOOL_NAME && rule_value.rule_content.is_none()
}

/// PowerShell equivalent of `is_overly_broad_bash_allow_rule`.
pub fn is_overly_broad_power_shell_allow_rule(rule_value: &PermissionRuleValue) -> bool {
    rule_value.tool_name == POWERSHELL_TOOL_NAME && rule_value.rule_content.is_none()
}

/// Finds all overly broad Bash allow rules from settings and CLI arguments.
pub fn find_overly_broad_bash_permissions(
    rules: &[PermissionRule],
    cli_allowed_tools: &[String],
) -> Vec<DangerousPermissionInfo> {
    let mut overly_broad: Vec<DangerousPermissionInfo> = Vec::new();

    for rule in rules {
        if rule.rule_behavior == PermissionBehavior::Allow
            && is_overly_broad_bash_allow_rule(&rule.rule_value)
        {
            overly_broad.push(DangerousPermissionInfo {
                rule_value: rule.rule_value.clone(),
                source: rule.source.clone(),
                rule_display: format!("{}(*)", BASH_TOOL_NAME),
                source_display: format_permission_source(&rule.source),
            });
        }
    }

    for tool_spec in cli_allowed_tools {
        let parsed = permission_rule_value_from_string(tool_spec);
        if is_overly_broad_bash_allow_rule(&parsed) {
            overly_broad.push(DangerousPermissionInfo {
                rule_value: parsed,
                source: PermissionRuleSource::CliArg,
                rule_display: format!("{}(*)", BASH_TOOL_NAME),
                source_display: "--allowed-tools".to_string(),
            });
        }
    }

    overly_broad
}

/// PowerShell equivalent of `find_overly_broad_bash_permissions`.
pub fn find_overly_broad_power_shell_permissions(
    rules: &[PermissionRule],
    cli_allowed_tools: &[String],
) -> Vec<DangerousPermissionInfo> {
    let mut overly_broad: Vec<DangerousPermissionInfo> = Vec::new();

    for rule in rules {
        if rule.rule_behavior == PermissionBehavior::Allow
            && is_overly_broad_power_shell_allow_rule(&rule.rule_value)
        {
            overly_broad.push(DangerousPermissionInfo {
                rule_value: rule.rule_value.clone(),
                source: rule.source.clone(),
                rule_display: format!("{}(*)", POWERSHELL_TOOL_NAME),
                source_display: format_permission_source(&rule.source),
            });
        }
    }

    for tool_spec in cli_allowed_tools {
        let parsed = permission_rule_value_from_string(tool_spec);
        if is_overly_broad_power_shell_allow_rule(&parsed) {
            overly_broad.push(DangerousPermissionInfo {
                rule_value: parsed,
                source: PermissionRuleSource::CliArg,
                rule_display: format!("{}(*)", POWERSHELL_TOOL_NAME),
                source_display: "--allowed-tools".to_string(),
            });
        }
    }

    overly_broad
}

// ---------------------------------------------------------------------------
// Permission update destination check
// ---------------------------------------------------------------------------

/// Type guard: checks if a `PermissionRuleSource` is a valid
/// `PermissionUpdateDestination`.
///
/// Sources like `FlagSettings`, `PolicySettings`, and `Command` are not valid
/// destinations.
pub fn is_permission_update_destination(source: &PermissionRuleSource) -> bool {
    matches!(
        source,
        PermissionRuleSource::UserSettings
            | PermissionRuleSource::ProjectSettings
            | PermissionRuleSource::LocalSettings
            | PermissionRuleSource::Session
            | PermissionRuleSource::CliArg
    )
}

// ---------------------------------------------------------------------------
// Strip / restore / remove dangerous permissions
// ---------------------------------------------------------------------------

/// Removes dangerous permissions from the in-memory context and optionally
/// persists the removal to settings files on disk.
pub fn remove_dangerous_permissions(
    context: &ToolPermissionContext,
    dangerous_permissions: &[DangerousPermissionInfo],
) -> ToolPermissionContext {
    // Group dangerous rules by their source (destination for updates)
    let mut rules_by_source: HashMap<PermissionRuleSource, Vec<PermissionRuleValue>> =
        HashMap::new();
    for perm in dangerous_permissions {
        // Skip sources that can't be persisted
        if !is_permission_update_destination(&perm.source) {
            continue;
        }
        rules_by_source
            .entry(perm.source.clone())
            .or_default()
            .push(perm.rule_value.clone());
    }

    let mut updated_context = context.clone();
    for (destination, rules) in &rules_by_source {
        updated_context = apply_permission_update(
            &updated_context,
            &PermissionUpdate::RemoveRules {
                rules: rules.clone(),
                behavior: PermissionBehavior::Allow,
                destination: destination.clone(),
            },
        );
    }

    updated_context
}

/// Prepares a `ToolPermissionContext` for auto mode by stripping dangerous
/// permissions that would bypass the classifier.
///
/// Returns the cleaned context (with mode unchanged -- caller sets the mode).
pub fn strip_dangerous_permissions_for_auto_mode(
    context: &ToolPermissionContext,
    user_type: Option<&str>,
) -> ToolPermissionContext {
    let mut rules: Vec<PermissionRule> = Vec::new();
    for (source, rule_strings) in &context.always_allow_rules {
        for rule_string in rule_strings {
            let rule_value = permission_rule_value_from_string(rule_string);
            rules.push(PermissionRule {
                source: source.clone(),
                rule_behavior: PermissionBehavior::Allow,
                rule_value,
            });
        }
    }

    let dangerous_permissions = find_dangerous_classifier_permissions(&rules, &[], user_type);
    if dangerous_permissions.is_empty() {
        let mut ctx = context.clone();
        if ctx.stripped_dangerous_rules.is_none() {
            ctx.stripped_dangerous_rules = Some(HashMap::new());
        }
        return ctx;
    }

    for permission in &dangerous_permissions {
        tracing::debug!(
            "Ignoring dangerous permission {} from {} (bypasses classifier)",
            permission.rule_display,
            permission.source_display,
        );
    }

    // Mirror remove_dangerous_permissions' source filter so stash == what was actually removed
    let mut stripped: HashMap<PermissionRuleSource, Vec<String>> = HashMap::new();
    for perm in &dangerous_permissions {
        if !is_permission_update_destination(&perm.source) {
            continue;
        }
        stripped
            .entry(perm.source.clone())
            .or_default()
            .push(permission_rule_value_to_string(&perm.rule_value));
    }

    let mut ctx = remove_dangerous_permissions(context, &dangerous_permissions);
    ctx.stripped_dangerous_rules = Some(stripped);
    ctx
}

/// Restores dangerous allow rules previously stashed by
/// `strip_dangerous_permissions_for_auto_mode`.
///
/// Called when leaving auto mode so that the user's `Bash(python:*)`,
/// `Agent(*)`, etc. rules work again in default mode. Clears the stash so a
/// second exit is a no-op.
pub fn restore_dangerous_permissions(context: &ToolPermissionContext) -> ToolPermissionContext {
    let stash = match &context.stripped_dangerous_rules {
        Some(s) => s,
        None => return context.clone(),
    };

    let mut result = context.clone();
    for (source, rule_strings) in stash {
        if rule_strings.is_empty() {
            continue;
        }
        let rules: Vec<PermissionRuleValue> = rule_strings
            .iter()
            .map(|s| permission_rule_value_from_string(s))
            .collect();
        result = apply_permission_update(
            &result,
            &PermissionUpdate::AddRules {
                rules,
                behavior: PermissionBehavior::Allow,
                destination: source.clone(),
            },
        );
    }
    result.stripped_dangerous_rules = None;
    result
}

// ---------------------------------------------------------------------------
// Format helpers
// ---------------------------------------------------------------------------

/// Formats a permission rule source for display.
///
/// For settings sources, shows the relative path to the settings file when
/// it is shorter than the absolute path.
pub fn format_permission_source(source: &PermissionRuleSource) -> String {
    // In the TypeScript original, this checks SETTING_SOURCES and looks up
    // the file path for that source. We delegate to the SettingsProvider
    // trait when available, otherwise just return the source name.
    match source {
        PermissionRuleSource::UserSettings => "userSettings".to_string(),
        PermissionRuleSource::ProjectSettings => "projectSettings".to_string(),
        PermissionRuleSource::LocalSettings => "localSettings".to_string(),
        PermissionRuleSource::Session => "session".to_string(),
        PermissionRuleSource::CliArg => "cliArg".to_string(),
        PermissionRuleSource::FlagSettings => "flagSettings".to_string(),
        PermissionRuleSource::PolicySettings => "policySettings".to_string(),
        PermissionRuleSource::Command => "command".to_string(),
    }
}

// ---------------------------------------------------------------------------
// Internal: tool-spec parsing
// ---------------------------------------------------------------------------

/// Parse a tool spec like `"Bash"` or `"Bash(pattern)"` or `"Agent(type)"`.
fn parse_tool_spec(tool_spec: &str) -> Option<(String, Option<String>)> {
    let open = tool_spec.find('(')?;
    let close = tool_spec.rfind(')')?;
    if close <= open {
        return None;
    }
    let tool_name = tool_spec[..open].trim().to_string();
    let content = tool_spec[open + 1..close].trim().to_string();
    let rule_content = if content.is_empty() || content == "*" {
        None
    } else {
        Some(content)
    };
    Some((tool_name, rule_content))
}

// ---------------------------------------------------------------------------
// Types needed by this module (should match the crate-wide definitions)
// ---------------------------------------------------------------------------

/// Rules organized by source. `key = source name, value = list of rule strings`.
pub type ToolPermissionRulesBySource = HashMap<PermissionRuleSource, Vec<String>>;

/// Permission update operations (mirrors the TS discriminated union).
#[derive(Debug, Clone)]
pub enum PermissionUpdate {
    AddRules {
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
        destination: PermissionRuleSource,
    },
    ReplaceRules {
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
        destination: PermissionRuleSource,
    },
    RemoveRules {
        rules: Vec<PermissionRuleValue>,
        behavior: PermissionBehavior,
        destination: PermissionRuleSource,
    },
    SetMode {
        mode: PermissionMode,
        destination: PermissionRuleSource,
    },
    AddDirectories {
        directories: Vec<String>,
        destination: PermissionRuleSource,
    },
    RemoveDirectories {
        directories: Vec<String>,
        destination: PermissionRuleSource,
    },
}

/// Full tool permission context (expanded from the minimal version in
/// `getNextPermissionMode.rs`).
#[derive(Debug, Clone)]
pub struct ToolPermissionContext {
    pub mode: PermissionMode,
    pub additional_working_directories: HashMap<String, AdditionalWorkingDirectory>,
    pub always_allow_rules: ToolPermissionRulesBySource,
    pub always_deny_rules: ToolPermissionRulesBySource,
    pub always_ask_rules: ToolPermissionRulesBySource,
    pub is_bypass_permissions_mode_available: bool,
    pub is_auto_mode_available: bool,
    /// Mode that was active before entering plan mode.
    pub pre_plan_mode: Option<PermissionMode>,
    /// Rules stripped when entering auto mode; restored on exit.
    pub stripped_dangerous_rules: Option<HashMap<PermissionRuleSource, Vec<String>>>,
    /// `USER_TYPE` env var (e.g. `"ant"`). `None` when unset.
    pub user_type: Option<String>,
    /// Whether permission prompts should be avoided (headless / background agents).
    pub should_avoid_permission_prompts: bool,
}

/// A working directory added via settings or `--add-dir`.
#[derive(Debug, Clone)]
pub struct AdditionalWorkingDirectory {
    pub path: String,
    pub source: PermissionRuleSource,
}

/// Apply a single permission update to the context, returning the new context.
pub fn apply_permission_update(
    context: &ToolPermissionContext,
    update: &PermissionUpdate,
) -> ToolPermissionContext {
    match update {
        PermissionUpdate::SetMode { mode, .. } => {
            let mut ctx = context.clone();
            ctx.mode = mode.clone();
            ctx
        }
        PermissionUpdate::AddRules {
            rules,
            behavior,
            destination,
        } => {
            let rule_kind = rule_kind_for_behavior(behavior);
            let mut ctx = context.clone();
            let rule_strings: Vec<String> =
                rules.iter().map(permission_rule_value_to_string).collect();
            let map = match rule_kind {
                RuleKind::Allow => &mut ctx.always_allow_rules,
                RuleKind::Deny => &mut ctx.always_deny_rules,
                RuleKind::Ask => &mut ctx.always_ask_rules,
            };
            let existing = map.entry(destination.clone()).or_default();
            existing.extend(rule_strings);
            ctx
        }
        PermissionUpdate::ReplaceRules {
            rules,
            behavior,
            destination,
        } => {
            let rule_kind = rule_kind_for_behavior(behavior);
            let mut ctx = context.clone();
            let rule_strings: Vec<String> =
                rules.iter().map(permission_rule_value_to_string).collect();
            let map = match rule_kind {
                RuleKind::Allow => &mut ctx.always_allow_rules,
                RuleKind::Deny => &mut ctx.always_deny_rules,
                RuleKind::Ask => &mut ctx.always_ask_rules,
            };
            map.insert(destination.clone(), rule_strings);
            ctx
        }
        PermissionUpdate::RemoveRules {
            rules,
            behavior,
            destination,
        } => {
            let rule_kind = rule_kind_for_behavior(behavior);
            let mut ctx = context.clone();
            let rule_strings: Vec<String> =
                rules.iter().map(permission_rule_value_to_string).collect();
            let to_remove: std::collections::HashSet<String> = rule_strings.into_iter().collect();
            let map = match rule_kind {
                RuleKind::Allow => &mut ctx.always_allow_rules,
                RuleKind::Deny => &mut ctx.always_deny_rules,
                RuleKind::Ask => &mut ctx.always_ask_rules,
            };
            if let Some(existing) = map.get_mut(destination) {
                existing.retain(|r| !to_remove.contains(r));
            }
            ctx
        }
        PermissionUpdate::AddDirectories {
            directories,
            destination,
        } => {
            let mut ctx = context.clone();
            for dir in directories {
                ctx.additional_working_directories.insert(
                    dir.clone(),
                    AdditionalWorkingDirectory {
                        path: dir.clone(),
                        source: destination.clone(),
                    },
                );
            }
            ctx
        }
        PermissionUpdate::RemoveDirectories { directories, .. } => {
            let mut ctx = context.clone();
            for dir in directories {
                ctx.additional_working_directories.remove(dir);
            }
            ctx
        }
    }
}

#[derive(Clone, Copy)]
enum RuleKind {
    Allow,
    Deny,
    Ask,
}

fn rule_kind_for_behavior(behavior: &PermissionBehavior) -> RuleKind {
    match behavior {
        PermissionBehavior::Allow => RuleKind::Allow,
        PermissionBehavior::Deny => RuleKind::Deny,
        PermissionBehavior::Ask => RuleKind::Ask,
    }
}
