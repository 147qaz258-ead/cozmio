//! PowerShell-specific path validation for command arguments.
//!
//! Extracts file paths from PowerShell commands using the AST parser
//! and validates they stay within allowed project directories.
//! Follows the same patterns as BashTool/pathValidation.

use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;

use crate::permissions::permission_types::{
    PermissionAllowDecision, PermissionAskDecision, PermissionDecisionReason,
    PermissionDenyDecision, PermissionResult, PermissionRule,
};
use crate::permissions::path_validation::{
    FileOperationType, PathCheckResult, ResolvedPathCheckResult,
    format_directory_list, get_glob_base_directory, is_path_allowed,
};
use crate::permissions::path_security::{
    is_dangerous_removal_path,
};

use super::cmdletPathConfig::{CmdletPathConfig, CMDLET_PATH_CONFIG, SAFE_PATH_ELEMENT_TYPES};
use super::commonParameters::{COMMON_SWITCHES, COMMON_VALUE_PARAMS};
use super::modeValidation::{
    ParsedCommandElement, ParsedPowerShellCommand, ParsedStatement, ToolPermissionContext,
};
use super::readOnlyValidation::resolve_to_canonical;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const MAX_DIRS_TO_LIST: usize = 5;

// ---------------------------------------------------------------------------
// Implemented functions
// ---------------------------------------------------------------------------

/// Checks if a lowercase parameter name (with leading dash) matches any entry
/// in the given param list, accounting for PowerShell's prefix-matching behavior
/// (e.g., -Lit matches -LiteralPath).
pub fn matches_param(param_lower: &str, param_list: &[&str]) -> bool {
    for p in param_list {
        let p_lower = p.to_lowercase();
        if p_lower == param_lower {
            return true;
        }
        if param_lower.len() > 1 && p_lower.starts_with(param_lower) {
            return true;
        }
    }
    false
}

/// Returns true if a colon-syntax value contains expression constructs that
/// mask the real runtime path (arrays, subexpressions, variables, backtick escapes).
pub fn has_complex_colon_value(raw_value: &str) -> bool {
    raw_value.contains(',')
        || raw_value.starts_with('(')
        || raw_value.starts_with('[')
        || raw_value.contains('`')
        || raw_value.contains("@(")
        || raw_value.starts_with("@{")
        || raw_value.contains('$')
}

/// Formats a list of directory paths for display, truncating if there are
/// more than `MAX_DIRS_TO_LIST`. Delegates to shared implementation.
pub fn format_directory_list_ps(directories: &[String]) -> String {
    format_directory_list(directories)
}

/// Expands tilde (~) at the start of a path to the user's home directory.
pub fn expand_tilde(file_path: &str) -> String {
    if file_path == "~" || file_path.starts_with("~/") || file_path.starts_with("~\\") {
        if let Some(home) = std::env::var("HOME")
            .or_else(|_| std::env::var("USERPROFILE"))
            .ok()
        {
            return format!("{}{}", home, &file_path[1..]);
        }
    }
    file_path.to_string()
}

/// Checks the raw user-provided path (pre-realpath) for dangerous removal targets.
pub fn is_dangerous_removal_raw_path(file_path: &str) -> bool {
    let stripped = file_path.trim_matches(|c| c == '\'' || c == '"');
    let expanded = expand_tilde(stripped).replace('\\', "/");
    is_dangerous_removal_path(&expanded)
}

/// Returns a deny PermissionResult for removal of a protected system path.
pub fn dangerous_removal_deny(path: &str) -> PermissionResult {
    PermissionResult::Deny(PermissionDenyDecision {
        message: format!("Remove-Item on system path '{}' is blocked. This path is protected from removal.", path),
        decision_reason: PermissionDecisionReason::Other {
            reason: "Removal targets a protected system path".to_string(),
        },
        tool_use_id: None,
    })
}

/// Checks if a resolved path is allowed for the given operation type.
pub fn check_is_path_allowed(
    resolved_path: &str,
    context: &ToolPermissionContext,
    operation_type: FileOperationType,
    precomputed_paths_to_check: Option<&[String]>,
) -> PathCheckResult {
    is_path_allowed(resolved_path, context, operation_type, precomputed_paths_to_check)
}

/// Best-effort deny check for paths obscured by :: or backtick syntax.
/// Only checks deny rules -- never auto-allows.
pub fn check_deny_rule_for_guessed_path(
    _stripped_path: &str,
    _cwd: &str,
    _tool_permission_context: &ToolPermissionContext,
    _operation_type: FileOperationType,
) -> Option<(String, PermissionRule)> {
    // Simplified: full deny rule matching requires filesystem_pattern module
    // integration. Returns None (no deny match) for now.
    None
}

/// Validates a file system path, handling tilde expansion.
pub fn validate_path(
    file_path: &str,
    cwd: &str,
    tool_permission_context: &ToolPermissionContext,
    operation_type: FileOperationType,
) -> ResolvedPathCheckResult {
    let expanded = expand_tilde(file_path);
    let abs = if Path::new(&expanded).is_absolute() {
        expanded
    } else {
        Path::new(cwd).join(&expanded).to_string_lossy().to_string()
    };
    let (resolved_path, is_canonical) = crate::permissions::path_security::safe_resolve_path(&abs);
    let precomputed = if is_canonical {
        Some(vec![resolved_path.clone()])
    } else {
        None
    };
    let result = is_path_allowed(
        &resolved_path,
        tool_permission_context,
        operation_type,
        precomputed.as_deref(),
    );
    ResolvedPathCheckResult {
        allowed: result.allowed,
        resolved_path,
        decision_reason: result.decision_reason,
    }
}

/// Extracts the base directory from a glob pattern for validation.
pub fn get_glob_base_directory_ps(file_path: &str) -> String {
    get_glob_base_directory(file_path)
}

/// Result of extracting paths from a parsed command.
#[derive(Debug, Clone)]
pub struct ExtractedPaths {
    pub paths: Vec<String>,
    pub operation_type: FileOperationType,
    pub has_unvalidatable_path_arg: bool,
    pub optional_write: bool,
}

/// Extract file paths from a parsed PowerShell command element.
pub fn extract_paths_from_command(cmd: &ParsedCommandElement) -> ExtractedPaths {
    let canonical = resolve_to_canonical(&cmd.name);
    let config = CMDLET_PATH_CONFIG.get(canonical.as_str());

    let (config, operation_type) = match config {
        Some(c) => (c, c.operation_type),
        None => return ExtractedPaths {
            paths: Vec::new(),
            operation_type: FileOperationType::Read,
            has_unvalidatable_path_arg: false,
            optional_write: false,
        },
    };

    let mut paths = Vec::new();
    let mut has_unvalidatable_path_arg = false;
    let optional_write = config.optional_write.unwrap_or(false);
    let positional_skip = config.positional_skip.unwrap_or(0);

    let all_path_params: Vec<&str> = config.path_params.iter().copied().collect();
    let all_known_switches: Vec<&str> = config.known_switches.iter()
        .chain(COMMON_SWITCHES.iter())
        .copied()
        .collect();
    let all_known_value_params: Vec<&str> = config.known_value_params.iter()
        .chain(COMMON_VALUE_PARAMS.iter())
        .copied()
        .collect();

    let mut positional_count = 0usize;
    let mut i = 0usize;
    while i < cmd.args.len() {
        let arg = &cmd.args[i];
        let arg_type = cmd.element_types.as_ref().and_then(|ets| ets.get(i + 1));

        if let Some(at) = arg_type {
            if !SAFE_PATH_ELEMENT_TYPES.contains(at.as_str()) {
                has_unvalidatable_path_arg = true;
                i += 1;
                continue;
            }
        }

        if arg.is_empty() { i += 1; continue; }

        let first = arg.chars().next().unwrap();
        if first == '-' || first == '/' || first == '\u{2013}' || first == '\u{2014}' || first == '\u{2015}' {
            let normalized = if first != '-' {
                format!("-{}", &arg[first.len_utf8()..])
            } else {
                arg.clone()
            };
            let lower = normalized.to_lowercase();
            let clean_lower = lower.replace('`', "");

            let (param_part, colon_value) = if let Some(ci) = clean_lower.find(':') {
                (clean_lower[..ci].to_string(), Some(clean_lower[ci + 1..].to_string()))
            } else {
                (clean_lower.clone(), None)
            };

            if matches_param(&param_part, &all_path_params) {
                if let Some(val) = colon_value {
                    if has_complex_colon_value(&val) {
                        has_unvalidatable_path_arg = true;
                    } else {
                        paths.push(expand_tilde(&val));
                    }
                } else if let Some(next) = cmd.args.get(i + 1) {
                    paths.push(expand_tilde(next));
                    i += 1;
                }
            } else if matches_param(&param_part, &all_known_switches) {
                // Switch param, no value consumed
            } else if matches_param(&param_part, &all_known_value_params) {
                if colon_value.is_none() { i += 1; }
            } else if let Some(ref leaf_params) = config.leaf_only_path_params {
                if matches_param(&param_part, leaf_params) {
                    if let Some(val) = colon_value {
                        if val.contains('/') || val.contains('\\') || val.contains("..") || val.contains('.') {
                            has_unvalidatable_path_arg = true;
                        } else {
                            paths.push(expand_tilde(&val));
                        }
                    } else if let Some(next) = cmd.args.get(i + 1) {
                        if next.contains('/') || next.contains('\\') || next.contains("..") {
                            has_unvalidatable_path_arg = true;
                        } else {
                            paths.push(expand_tilde(next));
                        }
                        i += 1;
                    }
                } else {
                    has_unvalidatable_path_arg = true;
                }
            } else {
                has_unvalidatable_path_arg = true;
            }
        } else {
            positional_count += 1;
            if positional_count > positional_skip {
                if positional_count == positional_skip + 1 && !all_path_params.is_empty() {
                    paths.push(expand_tilde(arg));
                } else {
                    has_unvalidatable_path_arg = true;
                }
            }
        }
        i += 1;
    }

    ExtractedPaths {
        paths,
        operation_type,
        has_unvalidatable_path_arg,
        optional_write,
    }
}

/// Checks path constraints for PowerShell commands.
pub fn check_path_constraints(
    input: &str,
    parsed: &ParsedPowerShellCommand,
    tool_permission_context: &ToolPermissionContext,
    compound_command_has_cd: bool,
) -> PermissionResult {
    if !parsed.valid {
        return PermissionResult::Ask(PermissionAskDecision {
            message: "Cannot validate paths for unparsed command".to_string(),
            updated_input: None,
            decision_reason: None,
            suggestions: None,
            blocked_path: None,
            metadata: None,
            is_bash_security_check_for_misparsing: None,
            pending_classifier_check: None,
            content_blocks: None,
        });
    }

    for stmt in &parsed.statements {
        let result = check_path_constraints_for_statement(
            stmt, tool_permission_context, compound_command_has_cd,
        );
        if !matches!(result, PermissionResult::Allow(_)) {
            return result;
        }
    }
    PermissionResult::Allow(PermissionAllowDecision {
        updated_input: None,
        user_modified: None,
        decision_reason: None,
        tool_use_id: None,
        accept_feedback: None,
        content_blocks: None,
    })
}

/// Checks path constraints for a single statement within a parsed command.
pub fn check_path_constraints_for_statement(
    statement: &ParsedStatement,
    tool_permission_context: &ToolPermissionContext,
    compound_command_has_cd: bool,
) -> PermissionResult {
    for cmd in &statement.commands {
        let canonical = resolve_to_canonical(&cmd.name);

        // Check for dangerous removal paths
        if canonical == "remove-item" {
            let extracted = extract_paths_from_command(cmd);
            for path in &extracted.paths {
                if is_dangerous_removal_raw_path(path) {
                    return dangerous_removal_deny(path);
                }
            }
        }

        let extracted = extract_paths_from_command(cmd);

        if extracted.has_unvalidatable_path_arg {
            return PermissionResult::Ask(PermissionAskDecision {
                message: format!("Command '{}' has arguments that cannot be statically validated for path safety", cmd.name),
                updated_input: None,
                decision_reason: None,
                suggestions: None,
                blocked_path: None,
                metadata: None,
                is_bash_security_check_for_misparsing: None,
                pending_classifier_check: None,
                content_blocks: None,
            });
        }

        if compound_command_has_cd {
            for path in &extracted.paths {
                if !Path::new(path).is_absolute() {
                    return PermissionResult::Ask(PermissionAskDecision {
                        message: "Compound command contains cd with write -- path validation uses stale cwd".to_string(),
                        updated_input: None,
                        decision_reason: None,
                        suggestions: None,
                        blocked_path: None,
                        metadata: None,
                        is_bash_security_check_for_misparsing: None,
                        pending_classifier_check: None,
                        content_blocks: None,
                    });
                }
            }
        }

        for path in &extracted.paths {
            let cwd = std::env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| ".".to_string());
            let result = validate_path(path, &cwd, tool_permission_context, extracted.operation_type);
            if !result.allowed {
                return PermissionResult::Ask(PermissionAskDecision {
                    message: format!("Path '{}' is not allowed for {:?} operations", path, extracted.operation_type),
                    updated_input: None,
                    decision_reason: result.decision_reason,
                    suggestions: None,
                    blocked_path: None,
                    metadata: None,
                    is_bash_security_check_for_misparsing: None,
                    pending_classifier_check: None,
                    content_blocks: None,
                });
            }
        }

        if matches!(extracted.operation_type, FileOperationType::Write | FileOperationType::Create)
            && extracted.paths.is_empty()
            && !extracted.optional_write
        {
            return PermissionResult::Ask(PermissionAskDecision {
                message: format!("Command '{}' writes without a specified path target", cmd.name),
                updated_input: None,
                decision_reason: None,
                suggestions: None,
                blocked_path: None,
                metadata: None,
                is_bash_security_check_for_misparsing: None,
                pending_classifier_check: None,
                content_blocks: None,
            });
        }
    }
    PermissionResult::Allow(PermissionAllowDecision {
        updated_input: None,
        user_modified: None,
        decision_reason: None,
        tool_use_id: None,
        accept_feedback: None,
        content_blocks: None,
    })
}
