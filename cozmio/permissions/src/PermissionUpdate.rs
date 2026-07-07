//! Permission update operations.
//!
//! Functions to apply, persist, and create permission updates.
//! Type definitions live in `permission_update_types.rs`.

use std::collections::HashSet;

use super::permission_update_types::*;
use crate::PermissionMode;

// ---------------------------------------------------------------------------
// Escaping / unescaping (for rule-value string conversion)
// ---------------------------------------------------------------------------

fn escape_rule_content(content: &str) -> String {
    content
        .replace('\\', "\\\\")
        .replace('(', "\\(")
        .replace(')', "\\)")
}

fn unescape_rule_content(content: &str) -> String {
    content
        .replace("\\(", "(")
        .replace("\\)", ")")
        .replace("\\\\", "\\")
}

// ---------------------------------------------------------------------------
// Rule-value string conversion
// ---------------------------------------------------------------------------

/// Convert a permission rule value to its string representation.
pub fn permission_rule_value_to_string(rule_value: &PermissionRuleValue) -> String {
    match &rule_value.rule_content {
        None => rule_value.tool_name.clone(),
        Some(content) => {
            let escaped = escape_rule_content(content);
            format!("{}({})", rule_value.tool_name, escaped)
        }
    }
}

/// Parse a permission rule string into its components.
pub fn permission_rule_value_from_string(rule_string: &str) -> PermissionRuleValue {
    let open_idx = find_first_unescaped_char(rule_string, '(');
    if open_idx.is_none() {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }
    let open = open_idx.unwrap();

    let close_idx = find_last_unescaped_char(rule_string, ')');
    if close_idx.is_none() {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }
    let close = close_idx.unwrap();

    if close <= open || close != rule_string.len() - 1 {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }

    let tool_name = &rule_string[..open];
    let raw_content = &rule_string[open + 1..close];

    if tool_name.is_empty() {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(rule_string),
            rule_content: None,
        };
    }

    if raw_content.is_empty() || raw_content == "*" {
        return PermissionRuleValue {
            tool_name: normalize_legacy_tool_name(tool_name),
            rule_content: None,
        };
    }

    let rule_content = unescape_rule_content(raw_content);
    PermissionRuleValue {
        tool_name: normalize_legacy_tool_name(tool_name),
        rule_content: Some(rule_content),
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn normalize_legacy_tool_name(name: &str) -> String {
    match name {
        "Task" => "Agent".to_string(),
        "KillShell" => "TaskStop".to_string(),
        "AgentOutputTool" | "BashOutputTool" => "TaskOutput".to_string(),
        _ => name.to_string(),
    }
}

fn find_first_unescaped_char(s: &str, target: char) -> Option<usize> {
    let chars: Vec<char> = s.chars().collect();
    for i in 0..chars.len() {
        if chars[i] == target {
            let mut backslash_count = 0usize;
            let mut j = i;
            loop {
                if j == 0 {
                    break;
                }
                j -= 1;
                if chars[j] == '\\' {
                    backslash_count += 1;
                } else {
                    break;
                }
            }
            if backslash_count % 2 == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn find_last_unescaped_char(s: &str, target: char) -> Option<usize> {
    let chars: Vec<char> = s.chars().collect();
    for i in (0..chars.len()).rev() {
        if chars[i] == target {
            let mut backslash_count = 0usize;
            let mut j = i;
            loop {
                if j == 0 {
                    break;
                }
                j -= 1;
                if chars[j] == '\\' {
                    backslash_count += 1;
                } else {
                    break;
                }
            }
            if backslash_count % 2 == 0 {
                return Some(i);
            }
        }
    }
    None
}

fn destination_to_string(dest: &PermissionUpdateDestination) -> String {
    match dest {
        PermissionUpdateDestination::UserSettings => "userSettings".to_string(),
        PermissionUpdateDestination::ProjectSettings => "projectSettings".to_string(),
        PermissionUpdateDestination::LocalSettings => "localSettings".to_string(),
        PermissionUpdateDestination::Session => "session".to_string(),
        PermissionUpdateDestination::CliArg => "cliArg".to_string(),
    }
}

fn external_mode_to_permission_mode(mode: &ExternalPermissionMode) -> PermissionMode {
    match mode {
        ExternalPermissionMode::Default => PermissionMode::Default,
        ExternalPermissionMode::Plan => PermissionMode::Plan,
        ExternalPermissionMode::AcceptEdits => PermissionMode::AcceptEdits,
        ExternalPermissionMode::BypassPermissions => PermissionMode::BypassPermissions,
        ExternalPermissionMode::DontAsk => PermissionMode::DontAsk,
    }
}

fn to_posix_path(path: &str) -> String {
    if cfg!(windows) {
        path.replace('\\', "/")
    } else {
        path.to_string()
    }
}

fn rules_map_for_behavior_mut<'a>(
    ctx: &'a mut ToolPermissionContext,
    behavior: &PermissionBehavior,
) -> &'a mut RulesBySource {
    match behavior {
        PermissionBehavior::Allow => &mut ctx.always_allow_rules,
        PermissionBehavior::Deny => &mut ctx.always_deny_rules,
        PermissionBehavior::Ask => &mut ctx.always_ask_rules,
    }
}

// ---------------------------------------------------------------------------
// Extract rules from updates
// ---------------------------------------------------------------------------

/// Extract all `PermissionRuleValue`s from a list of updates (only from
/// `AddRules` variants).
pub fn extract_rules(updates: Option<&[PermissionUpdate]>) -> Vec<PermissionRuleValue> {
    match updates {
        None => Vec::new(),
        Some(updates) => updates
            .iter()
            .flat_map(|update| match update {
                PermissionUpdate::AddRules { rules, .. } => rules.clone(),
                _ => Vec::new(),
            })
            .collect(),
    }
}

/// Returns true if any update contains rules.
pub fn has_rules(updates: Option<&[PermissionUpdate]>) -> bool {
    !extract_rules(updates).is_empty()
}

// ---------------------------------------------------------------------------
// Apply a single update
// ---------------------------------------------------------------------------

/// Apply a single permission update to the context and return the updated
/// context.
pub fn apply_permission_update(
    ctx: &ToolPermissionContext,
    update: &PermissionUpdate,
) -> ToolPermissionContext {
    match update {
        PermissionUpdate::SetMode { mode, .. } => {
            let mut new_ctx = ctx.clone();
            new_ctx.mode = external_mode_to_permission_mode(mode);
            new_ctx
        }

        PermissionUpdate::AddRules {
            rules,
            behavior,
            destination,
        } => {
            let rule_strings: Vec<String> =
                rules.iter().map(permission_rule_value_to_string).collect();
            let dest_key = destination_to_string(destination);
            let mut new_ctx = ctx.clone();
            let map = rules_map_for_behavior_mut(&mut new_ctx, behavior);
            let existing = map.remove(&dest_key).unwrap_or_default();
            let mut combined = existing;
            combined.extend(rule_strings);
            map.insert(dest_key, combined);
            new_ctx
        }

        PermissionUpdate::ReplaceRules {
            rules,
            behavior,
            destination,
        } => {
            let rule_strings: Vec<String> =
                rules.iter().map(permission_rule_value_to_string).collect();
            let dest_key = destination_to_string(destination);
            let mut new_ctx = ctx.clone();
            let map = rules_map_for_behavior_mut(&mut new_ctx, behavior);
            map.insert(dest_key, rule_strings);
            new_ctx
        }

        PermissionUpdate::RemoveRules {
            rules,
            behavior,
            destination,
        } => {
            let rule_strings: Vec<String> =
                rules.iter().map(permission_rule_value_to_string).collect();
            let to_remove: HashSet<String> = rule_strings.into_iter().collect();
            let dest_key = destination_to_string(destination);
            let mut new_ctx = ctx.clone();
            let map = rules_map_for_behavior_mut(&mut new_ctx, behavior);
            let existing = map.remove(&dest_key).unwrap_or_default();
            let filtered: Vec<String> = existing
                .into_iter()
                .filter(|r| !to_remove.contains(r))
                .collect();
            map.insert(dest_key, filtered);
            new_ctx
        }

        PermissionUpdate::AddDirectories {
            directories,
            destination,
        } => {
            let mut new_ctx = ctx.clone();
            for dir in directories {
                new_ctx.additional_working_directories.insert(
                    dir.clone(),
                    AdditionalWorkingDirectory {
                        path: dir.clone(),
                        source: destination.clone(),
                    },
                );
            }
            new_ctx
        }

        PermissionUpdate::RemoveDirectories { directories, .. } => {
            let mut new_ctx = ctx.clone();
            for dir in directories {
                new_ctx.additional_working_directories.remove(dir);
            }
            new_ctx
        }
    }
}

// ---------------------------------------------------------------------------
// Apply multiple updates
// ---------------------------------------------------------------------------

/// Apply multiple permission updates to the context sequentially.
pub fn apply_permission_updates(
    ctx: &ToolPermissionContext,
    updates: &[PermissionUpdate],
) -> ToolPermissionContext {
    let mut current = ctx.clone();
    for update in updates {
        current = apply_permission_update(&current, update);
    }
    current
}

// ---------------------------------------------------------------------------
// Persistence support
// ---------------------------------------------------------------------------

/// Returns true if the destination supports persistence to settings files.
pub fn supports_persistence(destination: &PermissionUpdateDestination) -> bool {
    matches!(
        destination,
        PermissionUpdateDestination::LocalSettings
            | PermissionUpdateDestination::UserSettings
            | PermissionUpdateDestination::ProjectSettings
    )
}

/// Persist a permission update to the appropriate settings source.
///
/// In this standalone Rust port, persistence is a no-op stub — the actual
/// settings I/O is handled by the host application. This function preserves
/// the full logic structure so it can be wired up later.
pub fn persist_permission_update(_update: &PermissionUpdate) {
    // Persistence is application-specific; see the TypeScript source for
    // the full implementation. Each case uses getSettingsForSource /
    // updateSettingsForSource.
}

/// Persist multiple permission updates.
pub fn persist_permission_updates(updates: &[PermissionUpdate]) {
    for update in updates {
        persist_permission_update(update);
    }
}

// ---------------------------------------------------------------------------
// Read rule suggestion
// ---------------------------------------------------------------------------

/// Creates a Read rule suggestion for a directory.
///
/// Returns `None` for the root directory (too broad).
/// For absolute paths, prepends an extra `/` to create `//path/**` pattern.
pub fn create_read_rule_suggestion(
    dir_path: &str,
    destination: PermissionUpdateDestination,
) -> Option<PermissionUpdate> {
    let path_for_pattern = to_posix_path(dir_path);

    if path_for_pattern == "/" {
        return None;
    }

    let rule_content = if path_for_pattern.starts_with('/') {
        format!("/{path_for_pattern}/**")
    } else {
        format!("{path_for_pattern}/**")
    };

    Some(PermissionUpdate::AddRules {
        rules: vec![PermissionRuleValue {
            tool_name: "Read".to_string(),
            rule_content: Some(rule_content),
        }],
        behavior: PermissionBehavior::Allow,
        destination,
    })
}
