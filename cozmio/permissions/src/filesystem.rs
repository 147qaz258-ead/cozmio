//! Filesystem permission checks — path safety, pattern matching, sandbox dirs.
//!
//! Hub module that declares submodules and re-exports the public API.

// Re-export public items from submodules
pub use crate::filesystem_path_check::{
    check_editable_internal_path, check_readable_internal_path, dangerous_directories,
    dangerous_files, get_claude_skill_scope, is_claude_config_file_path, is_claude_settings_path,
    is_dangerous_file_path_to_auto_edit, is_project_dir_path, is_scratchpad_path,
    is_session_memory_path, is_session_plan_file, normalize_case_for_comparison,
};
pub use crate::filesystem_pattern::{
    get_file_read_ignore_patterns, get_patterns_by_root, matching_rule_for_input,
    normalize_pattern_to_path, normalize_patterns_to_path, pattern_with_root, prepend_dir_sep,
    relative_path, root_path_for_source, to_posix_path,
};
pub use crate::filesystem_sandbox::{
    ensure_scratchpad_dir, get_bundled_skills_root, get_claude_temp_dir, get_claude_temp_dir_name,
    get_project_temp_dir, get_resolved_working_dir_paths, get_scratchpad_dir,
    get_session_memory_dir, get_session_memory_path, get_settings_paths, is_scratchpad_enabled,
};

use crate::permission_types::{
    PermissionAllowDecision, PermissionAskDecision, PermissionDecision, PermissionDecisionReason,
    PermissionDenyDecision, PermissionResult, PermissionUpdate, PermissionUpdateDestination,
    ToolPermissionContext,
};
use crate::PermissionMode;
use crate::{filesystem_path_check, filesystem_pattern};

/// Result of a path safety check.
#[derive(Debug, Clone)]
pub enum PathSafetyResult {
    Safe,
    Unsafe {
        message: String,
        classifier_approvable: bool,
    },
}

// ---------------------------------------------------------------------------
// Main entry points
// ---------------------------------------------------------------------------

/// Check read permission for a file path.
pub fn check_read_permission_for_tool(
    tool_path: Option<&str>,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
) -> PermissionDecision {
    let path = match tool_path {
        Some(p) => p,
        None => return ask_no_grant("read"),
    };

    let paths_to_check = get_paths_for_permission_check(path);

    // 1. Block UNC paths early
    for p in &paths_to_check {
        if p.starts_with("\\\\") || p.starts_with("//") {
            return ask_reason(
                &format!(
                    "Claude requested permissions to read from {}, which appears to be a UNC path.",
                    path
                ),
                PermissionDecisionReason::Other {
                    reason: "UNC path detected (defense-in-depth)".into(),
                },
            );
        }
    }

    // 2. Suspicious Windows path patterns
    for p in &paths_to_check {
        if filesystem_path_check::has_suspicious_windows_path_pattern(p) {
            return ask_reason(
                &format!("Claude requested permissions to read from {}, which contains a suspicious Windows path pattern.", path),
                PermissionDecisionReason::Other { reason: "Suspicious Windows path pattern".into() },
            );
        }
    }

    // 3. Read-specific deny rules
    for p in &paths_to_check {
        if filesystem_pattern::matching_rule_for_input(p, context, "read", "deny").is_some() {
            return deny_msg(&format!("Permission to read {} has been denied.", path));
        }
    }

    // 4. Read-specific ask rules
    for p in &paths_to_check {
        if filesystem_pattern::matching_rule_for_input(p, context, "read", "ask").is_some() {
            return ask_no_grant_path("read from", path);
        }
    }

    // 5. Edit access implies read access
    let edit_result = check_write_inner(tool_path, input, context, &paths_to_check);
    if matches!(edit_result, PermissionDecision::Allow(_)) {
        return edit_result;
    }

    // 6. Allow reads in working directories
    if path_in_allowed_working_path(path, context, &paths_to_check) {
        return allow_with_reason(
            input,
            PermissionDecisionReason::Mode {
                mode: PermissionMode::Default,
            },
        );
    }

    // 7. Internal harness paths
    let abs = expand_path(path);
    let internal = filesystem_path_check::check_readable_internal_path(&abs, input);
    if !matches!(internal, PermissionResult::Passthrough { .. }) {
        return internal.into();
    }

    // 8. Allow rules
    if filesystem_pattern::matching_rule_for_input(path, context, "read", "allow").is_some() {
        return allow_simple(input);
    }

    // Default: ask
    PermissionDecision::Ask(PermissionAskDecision {
        message: format!(
            "Claude requested permissions to read from {}, but you haven't granted it yet.",
            path
        ),
        updated_input: None,
        decision_reason: Some(PermissionDecisionReason::WorkingDir {
            reason: "Path is outside allowed working directories".into(),
        }),
        suggestions: Some(generate_suggestions(path, "read", context, &paths_to_check)),
        blocked_path: None,
        metadata: None,
        is_bash_security_check_for_misparsing: None,
        pending_classifier_check: None,
        content_blocks: None,
    })
}

/// Check write permission for a file path.
pub fn check_write_permission_for_tool(
    tool_path: Option<&str>,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
) -> PermissionDecision {
    check_write_inner(tool_path, input, context, &[])
}

fn check_write_inner(
    tool_path: Option<&str>,
    input: &serde_json::Value,
    context: &ToolPermissionContext,
    precomputed: &[String],
) -> PermissionDecision {
    let path = match tool_path {
        Some(p) => p,
        None => return ask_no_grant("write"),
    };

    let paths = if precomputed.is_empty() {
        get_paths_for_permission_check(path)
    } else {
        precomputed.to_vec()
    };

    // 1. Deny rules
    for p in &paths {
        if filesystem_pattern::matching_rule_for_input(p, context, "edit", "deny").is_some() {
            return deny_msg(&format!("Permission to edit {} has been denied.", path));
        }
    }

    // 1.5. Internal editable paths
    let abs = expand_path(path);
    let internal = filesystem_path_check::check_editable_internal_path(&abs, input);
    if !matches!(internal, PermissionResult::Passthrough { .. }) {
        return internal.into();
    }

    // 1.7. Safety validations
    let safety = filesystem_path_check::check_path_safety_for_auto_edit(path, &paths);
    if let PathSafetyResult::Unsafe {
        message,
        classifier_approvable,
    } = &safety
    {
        use crate::permission_types::{PermissionBehavior, PermissionRuleValue};
        let scope = filesystem_path_check::get_claude_skill_scope(path);
        let suggestions = if let Some((_, pat)) = scope {
            vec![PermissionUpdate::AddRules {
                destination: PermissionUpdateDestination::Session,
                rules: vec![PermissionRuleValue {
                    tool_name: "FileEdit".into(),
                    rule_content: Some(pat),
                }],
                behavior: PermissionBehavior::Allow,
            }]
        } else {
            generate_suggestions(path, "write", context, &paths)
        };
        return PermissionDecision::Ask(PermissionAskDecision {
            message: message.clone(),
            updated_input: None,
            decision_reason: Some(PermissionDecisionReason::SafetyCheck {
                reason: message.clone(),
                classifier_approvable: *classifier_approvable,
            }),
            suggestions: Some(suggestions),
            blocked_path: None,
            metadata: None,
            is_bash_security_check_for_misparsing: None,
            pending_classifier_check: None,
            content_blocks: None,
        });
    }

    // 2. Ask rules
    for p in &paths {
        if filesystem_pattern::matching_rule_for_input(p, context, "edit", "ask").is_some() {
            return ask_no_grant_path("write to", path);
        }
    }

    // 3. acceptEdits + working dir
    let in_wd = path_in_allowed_working_path(path, context, &paths);
    if matches!(context.mode, PermissionMode::AcceptEdits) && in_wd {
        return allow_with_reason(
            input,
            PermissionDecisionReason::Mode {
                mode: context.mode.clone(),
            },
        );
    }

    // 4. Allow rules
    if filesystem_pattern::matching_rule_for_input(path, context, "edit", "allow").is_some() {
        return allow_simple(input);
    }

    // 5. Default: ask
    let reason = if !in_wd {
        Some(PermissionDecisionReason::WorkingDir {
            reason: "Path is outside allowed working directories".into(),
        })
    } else {
        None
    };
    PermissionDecision::Ask(PermissionAskDecision {
        message: format!(
            "Claude requested permissions to write to {}, but you haven't granted it yet.",
            path
        ),
        updated_input: None,
        decision_reason: reason,
        suggestions: Some(generate_suggestions(path, "write", context, &paths)),
        blocked_path: None,
        metadata: None,
        is_bash_security_check_for_misparsing: None,
        pending_classifier_check: None,
        content_blocks: None,
    })
}

/// Generate permission suggestions for a path.
pub fn generate_suggestions(
    file_path: &str,
    op: &str,
    context: &ToolPermissionContext,
    paths: &[String],
) -> Vec<PermissionUpdate> {
    use crate::permission_types::{
        ExternalPermissionMode, PermissionBehavior, PermissionRuleValue,
    };
    let outside = !path_in_allowed_working_path(file_path, context, paths);

    if op == "read" && outside {
        let dir = get_directory_for_path(file_path);
        return get_paths_for_permission_check(&dir)
            .into_iter()
            .filter(|d| d != "/")
            .map(|d| PermissionUpdate::AddRules {
                destination: PermissionUpdateDestination::Session,
                rules: vec![PermissionRuleValue {
                    tool_name: "Read".into(),
                    rule_content: Some(if d.starts_with('/') {
                        format!("/{}/**", d)
                    } else {
                        format!("{}/**", d)
                    }),
                }],
                behavior: PermissionBehavior::Allow,
            })
            .collect();
    }

    let suggest_ae = matches!(context.mode, PermissionMode::Default | PermissionMode::Plan);
    if op == "write" || op == "create" {
        let mut u: Vec<PermissionUpdate> = Vec::new();
        if suggest_ae {
            u.push(PermissionUpdate::SetMode {
                destination: PermissionUpdateDestination::Session,
                mode: ExternalPermissionMode::AcceptEdits,
            });
        }
        if outside {
            u.push(PermissionUpdate::AddDirectories {
                destination: PermissionUpdateDestination::Session,
                directories: get_paths_for_permission_check(&get_directory_for_path(file_path)),
            });
        }
        return u;
    }
    if suggest_ae {
        vec![PermissionUpdate::SetMode {
            destination: PermissionUpdateDestination::Session,
            mode: ExternalPermissionMode::AcceptEdits,
        }]
    } else {
        vec![]
    }
}

/// Check if a path is within any allowed working path.
pub fn path_in_allowed_working_path(
    path: &str,
    ctx: &ToolPermissionContext,
    pre: &[String],
) -> bool {
    let paths = if pre.is_empty() {
        get_paths_for_permission_check(path)
    } else {
        pre.to_vec()
    };
    let mut wp: Vec<String> = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        for w in get_resolved_working_dir_paths(&cwd.to_string_lossy()) {
            wp.push(w);
        }
    }
    for k in ctx.additional_working_directories.keys() {
        for w in get_resolved_working_dir_paths(k) {
            wp.push(w);
        }
    }
    paths
        .iter()
        .all(|p| wp.iter().any(|w| path_in_working_path(p, w)))
}

/// Check if a path is within a working path.
pub fn path_in_working_path(path: &str, working_path: &str) -> bool {
    let ap = expand_path(path);
    let awp = expand_path(working_path);
    let np = normalize_macos(&ap);
    let nwp = normalize_macos(&awp);
    let cp = normalize_case_for_comparison(&np);
    let cw = normalize_case_for_comparison(&nwp);
    let rel = relative_path(&cw, &cp);
    if rel.is_empty() {
        return true;
    }
    if contains_path_traversal(&rel) {
        return false;
    }
    !rel.starts_with('/')
}

/// Return all working directories for the context.
pub fn all_working_directories(ctx: &ToolPermissionContext) -> Vec<String> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.to_string_lossy().to_string());
    }
    for k in ctx.additional_working_directories.keys() {
        dirs.push(k.clone());
    }
    dirs
}

pub fn check_path_safety_for_auto_edit(path: &str, pre: &[String]) -> PathSafetyResult {
    filesystem_path_check::check_path_safety_for_auto_edit(path, pre)
}

// ---------------------------------------------------------------------------
// Path utilities
// ---------------------------------------------------------------------------

pub fn expand_path(path: &str) -> String {
    let p = if path.starts_with('~') {
        dirs::home_dir()
            .map(|h| path.replacen('~', &h.to_string_lossy(), 1))
            .unwrap_or_else(|| path.to_string())
    } else {
        path.to_string()
    };
    std::path::Path::new(&p)
        .canonicalize()
        .map(|c| c.to_string_lossy().to_string())
        .unwrap_or(p)
}

pub fn get_directory_for_path(path: &str) -> String {
    std::path::Path::new(path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_else(|| path.to_string())
}

pub fn get_paths_for_permission_check(path: &str) -> Vec<String> {
    let expanded = expand_path(path);
    let mut result = vec![expanded.clone()];
    if let Ok(c) = std::path::Path::new(&expanded).canonicalize() {
        let s = c.to_string_lossy().to_string();
        if s != expanded {
            result.push(s);
        }
    }
    result
}

pub fn contains_path_traversal(path: &str) -> bool {
    path.split('/').any(|p| p == "..")
}

pub fn sanitize_path(path: &str) -> String {
    path.chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn contains_vulnerable_unc_path(path: &str) -> bool {
    path.starts_with("\\\\") || path.starts_with("//")
}

pub fn windows_path_to_posix_path(path: &str) -> String {
    let mut r = path.replace('\\', "/");
    if r.len() >= 2 && r.as_bytes()[1] == b':' {
        r = format!("/{}", r.to_lowercase());
    }
    r
}

fn normalize_macos(path: &str) -> String {
    path.replace("/private/var/", "/var/")
        .replace("/private/tmp/", "/tmp/")
}

// ---------------------------------------------------------------------------
// Decision helpers
// ---------------------------------------------------------------------------

fn ask_no_grant(op: &str) -> PermissionDecision {
    PermissionDecision::Ask(PermissionAskDecision {
        message: format!(
            "Claude requested permissions to {}, but you haven't granted it yet.",
            op
        ),
        updated_input: None,
        decision_reason: None,
        suggestions: None,
        blocked_path: None,
        metadata: None,
        is_bash_security_check_for_misparsing: None,
        pending_classifier_check: None,
        content_blocks: None,
    })
}

fn ask_no_grant_path(op: &str, path: &str) -> PermissionDecision {
    PermissionDecision::Ask(PermissionAskDecision {
        message: format!(
            "Claude requested permissions to {} {}, but you haven't granted it yet.",
            op, path
        ),
        updated_input: None,
        decision_reason: None,
        suggestions: None,
        blocked_path: None,
        metadata: None,
        is_bash_security_check_for_misparsing: None,
        pending_classifier_check: None,
        content_blocks: None,
    })
}

fn ask_reason(msg: &str, reason: PermissionDecisionReason) -> PermissionDecision {
    PermissionDecision::Ask(PermissionAskDecision {
        message: msg.to_string(),
        updated_input: None,
        decision_reason: Some(reason),
        suggestions: None,
        blocked_path: None,
        metadata: None,
        is_bash_security_check_for_misparsing: None,
        pending_classifier_check: None,
        content_blocks: None,
    })
}

fn deny_msg(msg: &str) -> PermissionDecision {
    PermissionDecision::Deny(PermissionDenyDecision {
        message: msg.to_string(),
        decision_reason: PermissionDecisionReason::Other {
            reason: msg.to_string(),
        },
        tool_use_id: None,
    })
}

fn allow_with_reason(
    input: &serde_json::Value,
    reason: PermissionDecisionReason,
) -> PermissionDecision {
    PermissionDecision::Allow(PermissionAllowDecision {
        updated_input: Some(input.clone()),
        user_modified: None,
        decision_reason: Some(reason),
        tool_use_id: None,
        accept_feedback: None,
        content_blocks: None,
    })
}

fn allow_simple(input: &serde_json::Value) -> PermissionDecision {
    PermissionDecision::Allow(PermissionAllowDecision {
        updated_input: Some(input.clone()),
        user_modified: None,
        decision_reason: None,
        tool_use_id: None,
        accept_feedback: None,
        content_blocks: None,
    })
}
