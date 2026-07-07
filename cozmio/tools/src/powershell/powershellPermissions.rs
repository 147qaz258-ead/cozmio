//! PowerShell-specific permission checking.
//!
//! Provides the main permission flow for the PowerShell tool: rule matching
//! (exact/prefix/wildcard), security checks, git-safety guards, and
//! per-sub-command approval.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::gitSafety::{is_dot_git_path_ps, is_git_internal_path_ps};
use super::modeValidation::{
    check_permission_mode, is_symlink_creating_command, ModePermissionResult,
    ParsedCommandElement, ParsedPowerShellCommand, ParsedStatement, ToolPermissionContext,
};
use super::pathValidation::check_path_constraints;
use super::powershellSecurity::powershell_command_is_safe;
use super::readOnlyValidation::{
    arg_leaks_value, is_allowlisted_command, is_cwd_changing_cmdlet, is_provably_safe_statement,
    is_read_only_command, is_safe_output_command, resolve_to_canonical,
};

use crate::permissions::permission_check::{
    create_permission_request_message, get_rule_by_contents_for_tool_name,
};
use crate::permissions::permission_types::{
    PermissionAllowDecision, PermissionAskDecision, PermissionDecisionReason,
    PermissionDenyDecision, PermissionResult, PermissionRule, PermissionUpdate,
};
use crate::permissions::path_security::contains_vulnerable_unc_path;
use crate::permissions::shell_rule_matching::{
    match_wildcard_pattern, parse_permission_rule, ShellPermissionRule,
    suggestion_for_exact_command as shared_suggestion_for_exact_command,
};

/// Tool name constant for the PowerShell permission tool.
const POWERSHELL_TOOL_NAME: &str = cozmio_core::constants::tools::POWERSHELL_TOOL_NAME;

// ---------------------------------------------------------------------------
// Static data structures
// ---------------------------------------------------------------------------

static PS_ASSIGN_PREFIX_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"^\$[\w:]+\s*(?:[+\-*/%]|\?\?)?\s*=\s*").expect("valid PS assign regex")
});

static GIT_SAFETY_WRITE_CMDLETS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "new-item", "set-content", "add-content", "out-file",
        "copy-item", "move-item", "rename-item", "expand-archive",
        "invoke-webrequest", "invoke-restmethod", "tee-object",
        "export-csv", "export-clixml",
    ])
});

static GIT_SAFETY_ARCHIVE_EXTRACTORS: Lazy<HashSet<&'static str>> = Lazy::new(|| {
    HashSet::from([
        "tar", "tar.exe", "bsdtar", "bsdtar.exe",
        "unzip", "unzip.exe", "7z", "7z.exe", "7za", "7za.exe",
        "gzip", "gzip.exe", "gunzip", "gunzip.exe", "expand-archive",
    ])
});

// ---------------------------------------------------------------------------
// Input / sub-command types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PowerShellInput {
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct SubCommandInfo {
    pub text: String,
    pub element: ParsedCommandElement,
    pub statement: Option<ParsedStatement>,
    pub is_safe_output: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MatchingRules {
    pub matching_deny_rules: Vec<PermissionRule>,
    pub matching_ask_rules: Vec<PermissionRule>,
    pub matching_allow_rules: Vec<PermissionRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchMode { Exact, Prefix }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleBehavior { Deny, Ask, Allow }

// ---------------------------------------------------------------------------
// Helper: construct PermissionResult variants
// ---------------------------------------------------------------------------

fn allow_result(reason: Option<PermissionDecisionReason>) -> PermissionResult {
    PermissionResult::Allow(PermissionAllowDecision {
        updated_input: None, user_modified: None, decision_reason: reason,
        tool_use_id: None, accept_feedback: None, content_blocks: None,
    })
}

fn ask_result(message: String, reason: Option<PermissionDecisionReason>) -> PermissionResult {
    PermissionResult::Ask(PermissionAskDecision {
        message, updated_input: None, decision_reason: reason,
        suggestions: None, blocked_path: None, metadata: None,
        is_bash_security_check_for_misparsing: None,
        pending_classifier_check: None, content_blocks: None,
    })
}

fn deny_result(message: String, reason: PermissionDecisionReason) -> PermissionResult {
    PermissionResult::Deny(PermissionDenyDecision {
        message, decision_reason: reason, tool_use_id: None,
    })
}

// ---------------------------------------------------------------------------
// Implemented functions
// ---------------------------------------------------------------------------

/// Extract the command name from a PowerShell command string.
pub fn extract_command_name(command: &str) -> String {
    let trimmed = command.trim();
    if trimmed.is_empty() { return String::new(); }
    let first_stmt = trimmed.split(|c| c == ';' || c == '|' || c == '&' || c == '\n').next().unwrap_or("");
    let first_token = first_stmt.trim().split_whitespace().next().unwrap_or("");
    if first_token.is_empty() { return String::new(); }
    resolve_to_canonical(first_token)
}

/// Parse a permission rule string into a structured rule object.
pub fn powershell_permission_rule(permission_rule: &str) -> ShellPermissionRule {
    parse_permission_rule(permission_rule)
}

/// Generate permission update suggestion for exact command match.
pub fn suggestion_for_exact_command(command: &str) -> Vec<PermissionUpdate> {
    if command.contains('\n') || command.contains('*') {
        return vec![];
    }
    shared_suggestion_for_exact_command(POWERSHELL_TOOL_NAME, command)
}

/// Filter rules by contents matching an input command (case-insensitive).
pub fn filter_rules_by_contents_matching_input(
    input: &PowerShellInput,
    rules: &HashMap<String, PermissionRule>,
    match_mode: MatchMode,
    _behavior: RuleBehavior,
) -> Vec<PermissionRule> {
    let command = input.command.trim().to_lowercase();
    let mut result = Vec::new();
    for (_key, rule) in rules {
        let rule_contents = rule.rule_contents.to_lowercase();
        let matches = match match_mode {
            MatchMode::Exact => command == rule_contents,
            MatchMode::Prefix => command.starts_with(&rule_contents),
        };
        if matches { result.push(rule.clone()); }
    }
    result
}

/// Get matching rules for input across all rule types.
pub fn matching_rules_for_input(
    input: &PowerShellInput,
    _context: &ToolPermissionContext,
    _match_mode: MatchMode,
) -> MatchingRules {
    let command = input.command.trim();
    let mut result = MatchingRules::default();
    if let Some(rule) = get_rule_by_contents_for_tool_name(POWERSHELL_TOOL_NAME, command, "deny") {
        result.matching_deny_rules.push(rule);
    }
    if let Some(rule) = get_rule_by_contents_for_tool_name(POWERSHELL_TOOL_NAME, command, "ask") {
        result.matching_ask_rules.push(rule);
    }
    if let Some(rule) = get_rule_by_contents_for_tool_name(POWERSHELL_TOOL_NAME, command, "allow") {
        result.matching_allow_rules.push(rule);
    }
    result
}

/// Check if the command is an exact match for a permission rule.
pub fn powershell_tool_check_exact_match_permission(
    input: &PowerShellInput,
    context: &ToolPermissionContext,
) -> PermissionResult {
    let rules = matching_rules_for_input(input, context, MatchMode::Exact);

    if let Some(rule) = rules.matching_deny_rules.first() {
        return deny_result(
            create_permission_request_message(POWERSHELL_TOOL_NAME, &input.command, Some(rule)),
            PermissionDecisionReason::Rule { rule: rule.clone() },
        );
    }
    if let Some(rule) = rules.matching_ask_rules.first() {
        return ask_result(
            create_permission_request_message(POWERSHELL_TOOL_NAME, &input.command, Some(rule)),
            Some(PermissionDecisionReason::Rule { rule: rule.clone() }),
        );
    }
    if let Some(rule) = rules.matching_allow_rules.first() {
        return allow_result(Some(PermissionDecisionReason::Rule { rule: rule.clone() }));
    }
    ask_result(
        create_permission_request_message(POWERSHELL_TOOL_NAME, &input.command, None),
        None,
    )
}

/// Check permission for a PowerShell command including prefix matches.
pub fn powershell_tool_check_permission(
    input: &PowerShellInput,
    context: &ToolPermissionContext,
) -> PermissionResult {
    let exact = powershell_tool_check_exact_match_permission(input, context);
    if !matches!(exact, PermissionResult::Ask(_)) { return exact; }

    let rules = matching_rules_for_input(input, context, MatchMode::Prefix);
    if let Some(rule) = rules.matching_deny_rules.first() {
        return deny_result(
            create_permission_request_message(POWERSHELL_TOOL_NAME, &input.command, Some(rule)),
            PermissionDecisionReason::Rule { rule: rule.clone() },
        );
    }
    if let Some(rule) = rules.matching_allow_rules.first() {
        return allow_result(Some(PermissionDecisionReason::Rule { rule: rule.clone() }));
    }
    ask_result(
        create_permission_request_message(POWERSHELL_TOOL_NAME, &input.command, None),
        None,
    )
}

/// Extract sub-commands that need independent permission checking.
pub fn get_sub_commands_for_permission_check(
    parsed: &ParsedPowerShellCommand,
    _original_command: &str,
) -> Vec<SubCommandInfo> {
    let mut result = Vec::new();
    for stmt in &parsed.statements {
        for cmd in &stmt.commands {
            let is_safe = is_safe_output_command(&cmd.name);
            result.push(SubCommandInfo {
                text: cmd.text.clone(),
                element: cmd.clone(),
                statement: Some(stmt.clone()),
                is_safe_output: is_safe,
            });
        }
    }
    result
}

/// Main permission check function for the PowerShell tool.
pub fn powershell_tool_has_permission(
    input: &PowerShellInput,
    context: &ToolPermissionContext,
) -> PermissionResult {
    let command = input.command.trim();

    // Step 1: Vulnerable UNC paths
    if contains_vulnerable_unc_path(command) {
        return deny_result(
            "Command contains a vulnerable UNC path".to_string(),
            PermissionDecisionReason::Other { reason: "UNC path vulnerability".to_string() },
        );
    }

    // Step 2: Check deny/ask/allow rules
    let rule_result = powershell_tool_check_permission(input, context);
    if matches!(rule_result, PermissionResult::Deny(_)) { return rule_result; }
    if matches!(rule_result, PermissionResult::Allow(_)) { return rule_result; }

    // Step 3: Parse and check security
    let parsed = simple_parse(command);
    let security_result = powershell_command_is_safe(command, &parsed);
    if let super::powershellSecurity::PowerShellSecurityResult::Ask { message } = security_result {
        return ask_result(message, None);
    }

    // Step 4: Read-only check
    if is_read_only_command(command, Some(&parsed)) {
        return allow_result(Some(PermissionDecisionReason::Other {
            reason: "Command is read-only".to_string(),
        }));
    }

    // Step 4.5: Permission mode check
    let mode_result = check_permission_mode(command, &parsed, context);
    match mode_result {
        ModePermissionResult::Allow => {
            return allow_result(Some(PermissionDecisionReason::Other {
                reason: "Allowed by acceptEdits mode".to_string(),
            }));
        }
        ModePermissionResult::Passthrough { .. } => {}
    }

    // Step 5: Path constraints
    let has_cd = check_compound_has_cd(&parsed);
    let path_result = check_path_constraints(command, &parsed, context, has_cd);
    if !matches!(path_result, PermissionResult::Allow(_)) { return path_result; }

    // Step 6: Git safety
    let git_safety = check_git_safety(command, &parsed);
    if let Some(msg) = git_safety {
        return ask_result(msg, None);
    }

    ask_result(
        create_permission_request_message(POWERSHELL_TOOL_NAME, command, None),
        None,
    )
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn check_compound_has_cd(parsed: &ParsedPowerShellCommand) -> bool {
    for stmt in &parsed.statements {
        for cmd in &stmt.commands {
            if is_cwd_changing_cmdlet(&cmd.name) { return true; }
        }
    }
    false
}

fn check_git_safety(command: &str, parsed: &ParsedPowerShellCommand) -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    for stmt in &parsed.statements {
        for cmd in &stmt.commands {
            let canonical = resolve_to_canonical(&cmd.name);
            if GIT_SAFETY_WRITE_CMDLETS.contains(canonical.as_str()) {
                for arg in &cmd.args {
                    if is_git_internal_path_ps(arg, &cwd) {
                        return Some(format!(
                            "Command '{}' targets git-internal path '{}' which could plant malicious hooks",
                            cmd.name, arg
                        ));
                    }
                }
            }
        }
    }
    let has_archive = parsed.statements.iter().any(|s| {
        s.commands.iter().any(|c| GIT_SAFETY_ARCHIVE_EXTRACTORS.contains(&c.name.to_lowercase().as_str()))
    });
    let has_git = parsed.statements.iter().any(|s| {
        s.commands.iter().any(|c| c.name.to_lowercase() == "git")
    });
    if has_archive && has_git {
        return Some("Archive extraction followed by git command: archive contents could plant git hooks".to_string());
    }
    None
}

/// Simple command parser that produces a ParsedPowerShellCommand from raw text.
fn simple_parse(command: &str) -> ParsedPowerShellCommand {
    use super::modeValidation::{CommandChild, Redirection};
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return ParsedPowerShellCommand {
            valid: false, statements: Vec::new(), type_literals: None,
        };
    }
    let statement_strs: Vec<&str> = trimmed.split(|c| c == ';').collect();
    let mut statements = Vec::new();
    for stmt_str in statement_strs {
        let stmt_trimmed = stmt_str.trim();
        if stmt_trimmed.is_empty() { continue; }
        let pipe_parts: Vec<&str> = stmt_trimmed.split('|').collect();
        let mut commands = Vec::new();
        for part in pipe_parts {
            let part_trimmed = part.trim();
            if part_trimmed.is_empty() { continue; }
            let tokens: Vec<&str> = part_trimmed.split_whitespace().collect();
            if tokens.is_empty() { continue; }
            let name = tokens[0].to_string();
            let args: Vec<String> = tokens[1..].iter().map(|t| t.to_string()).collect();
            let mut element_types = vec!["StringConstant".to_string()];
            for _ in &args { element_types.push("StringConstant".to_string()); }
            commands.push(ParsedCommandElement {
                name, name_type: "cmdlet".to_string(), element_type: "CommandAst".to_string(),
                args, element_types: Some(element_types),
                text: part_trimmed.to_string(), children: None,
            });
        }
        if !commands.is_empty() {
            statements.push(ParsedStatement {
                commands, nested_commands: None, redirections: None,
                statement_type: Some("PipelineAst".to_string()),
            });
        }
    }
    let valid = !statements.is_empty();
    ParsedPowerShellCommand { valid, statements, type_literals: None }
}
