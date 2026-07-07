//! Path validation logic for the permission system.
//!
//! Provides types for path check results and the core `is_path_allowed`
//! function that determines whether a given resolved path is permitted for
//! read/write/create operations based on deny rules, internal editable paths,
//! safety checks, working-directory membership, sandbox allowlists, and
//! explicit allow rules.

use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::path::Path;

use super::filesystem::{self, PathSafetyResult};
use super::filesystem_path_check;
use super::filesystem_pattern;
use super::path_security::{contains_path_traversal, safe_resolve_path};
use super::permission_types::{
    PermissionDecisionReason as DecisionReason, PermissionResult, ToolPermissionContext,
};
use crate::PermissionMode;

// ---------------------------------------------------------------------------
// Regex patterns
// ---------------------------------------------------------------------------

/// Matches glob metacharacters: `* ? [ ] { }`
pub static GLOB_PATTERN_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[*?\[\]{}]").expect("invalid GLOB_PATTERN_REGEX"));

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// The kind of file operation being validated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileOperationType {
    Read,
    Write,
    Create,
}

/// Result of checking whether a path is allowed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathCheckResult {
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_reason: Option<DecisionReason>,
}

/// Result of checking whether a path is allowed, including the resolved path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedPathCheckResult {
    pub allowed: bool,
    pub resolved_path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision_reason: Option<DecisionReason>,
}

// ---------------------------------------------------------------------------
// Sandbox stubs
// ---------------------------------------------------------------------------

/// Configuration for the sandbox filesystem write allowlist.
#[derive(Debug, Clone, Default)]
pub struct SandboxFsWriteConfig {
    pub allow_only: Vec<String>,
    pub deny_within_allow: Vec<String>,
}

/// Stub for the sandbox manager.
///
/// TODO: Replace with the real `SandboxManager` once translated.
pub struct SandboxManager;

impl SandboxManager {
    pub fn is_sandboxing_enabled() -> bool {
        false
    }

    pub fn get_fs_write_config() -> SandboxFsWriteConfig {
        SandboxFsWriteConfig::default()
    }
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const MAX_DIRS_TO_LIST: usize = 5;

// ---------------------------------------------------------------------------
// Formatting helpers
// ---------------------------------------------------------------------------

/// Formats a list of directory paths for display, truncating if there are
/// more than `MAX_DIRS_TO_LIST`.
pub fn format_directory_list(directories: &[String]) -> String {
    let dir_count = directories.len();

    if dir_count <= MAX_DIRS_TO_LIST {
        directories
            .iter()
            .map(|dir| format!("'{}'", dir))
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        let first_dirs: String = directories
            .iter()
            .take(MAX_DIRS_TO_LIST)
            .map(|dir| format!("'{}'", dir))
            .collect::<Vec<_>>()
            .join(", ");
        format!("{}, and {} more", first_dirs, dir_count - MAX_DIRS_TO_LIST)
    }
}

// ---------------------------------------------------------------------------
// Glob helpers
// ---------------------------------------------------------------------------

/// Extracts the base directory from a glob pattern for validation.
///
/// For example: `"/path/to/*.txt"` returns `"/path/to"`.
pub fn get_glob_base_directory(path: &str) -> String {
    if let Some(mat) = GLOB_PATTERN_REGEX.find(path) {
        let before_glob = &path[..mat.start()];

        // Find the last directory separator
        let last_sep = if cfg!(target_os = "windows") {
            let fwd = before_glob.rfind('/');
            let bwd = before_glob.rfind('\\');
            match (fwd, bwd) {
                (Some(f), Some(b)) => Some(f.max(b)),
                (Some(f), None) => Some(f),
                (None, Some(b)) => Some(b),
                (None, None) => None,
            }
        } else {
            before_glob.rfind('/')
        };

        match last_sep {
            Some(idx) if idx > 0 => before_glob[..idx].to_string(),
            Some(_) => "/".to_string(),
            None => ".".to_string(),
        }
    } else {
        path.to_string()
    }
}

// ---------------------------------------------------------------------------
// Sandbox allowlist check
// ---------------------------------------------------------------------------

/// Checks if a resolved path is writable according to the sandbox write
/// allowlist.
///
/// When the sandbox is enabled, the user has explicitly configured which
/// directories are writable. We treat these as additional allowed write
/// directories for path validation purposes, so commands like
/// `echo foo > /tmp/cozmio/x.txt` don't prompt for permission when
/// `/tmp/cozmio/` is already in the sandbox allowlist.
///
/// Respects the deny-within-allow list: paths in `deny_within_allow` (like
/// `.cozmio/settings.json`) are still blocked even if their parent is in
/// `allow_only`.
pub fn is_path_in_sandbox_write_allowlist(resolved_path: &str) -> bool {
    if !SandboxManager::is_sandboxing_enabled() {
        return false;
    }

    let config = SandboxManager::get_fs_write_config();
    let paths_to_check = filesystem::get_paths_for_permission_check(resolved_path);

    // Resolve sandbox config paths (session-stable; in the TS version these
    // are memoized -- here we resolve on each call since the config is small).
    let resolved_allow: Vec<String> = config
        .allow_only
        .iter()
        .flat_map(|p| filesystem::get_paths_for_permission_check(p))
        .collect();
    let resolved_deny: Vec<String> = config
        .deny_within_allow
        .iter()
        .flat_map(|p| filesystem::get_paths_for_permission_check(p))
        .collect();

    // All resolved input representations must be allowed and none may be denied.
    paths_to_check.iter().all(|p| {
        // Check deny list first
        for deny_path in &resolved_deny {
            if filesystem::path_in_working_path(p, deny_path) {
                return false;
            }
        }
        // Must match at least one allow entry
        resolved_allow
            .iter()
            .any(|allow_path| filesystem::path_in_working_path(p, allow_path))
    })
}

// ---------------------------------------------------------------------------
// Core: is_path_allowed
// ---------------------------------------------------------------------------

/// Checks if a resolved path is allowed for the given operation type.
///
/// Evaluation order:
/// 1. Deny rules (take precedence)
/// 2. Internal editable paths (for write/create)
/// 3. Safety checks (for write/create)
/// 4. Working-directory membership
/// 5. Internal readable paths (for read)
/// 6. Sandbox write allowlist (for write/create outside working dir)
/// 7. Allow rules
/// 8. Default: not allowed
pub fn is_path_allowed(
    resolved_path: &str,
    context: &ToolPermissionContext,
    operation_type: FileOperationType,
    precomputed_paths_to_check: Option<&[String]>,
) -> PathCheckResult {
    let permission_type = match operation_type {
        FileOperationType::Read => "read",
        _ => "edit",
    };

    // 1. Check deny rules first (they take precedence)
    if let Some(deny_rule) =
        filesystem_pattern::matching_rule_for_input(resolved_path, context, permission_type, "deny")
    {
        return PathCheckResult {
            allowed: false,
            decision_reason: Some(DecisionReason::Rule { rule: deny_rule }),
        };
    }

    // 2. For write/create operations, check internal editable paths
    if !matches!(operation_type, FileOperationType::Read) {
        let input = serde_json::Value::Null;
        let internal_edit_result =
            filesystem_path_check::check_editable_internal_path(resolved_path, &input);
        if let PermissionResult::Allow(allow) = internal_edit_result {
            return PathCheckResult {
                allowed: true,
                decision_reason: allow.decision_reason,
            };
        }
    }

    // 2.5. For write/create operations, check comprehensive safety validations
    if !matches!(operation_type, FileOperationType::Read) {
        let paths = precomputed_paths_to_check
            .map(|p| p.to_vec())
            .unwrap_or_else(|| filesystem::get_paths_for_permission_check(resolved_path));
        let safety_check =
            filesystem_path_check::check_path_safety_for_auto_edit(resolved_path, &paths);
        if let PathSafetyResult::Unsafe {
            message,
            classifier_approvable,
        } = safety_check
        {
            return PathCheckResult {
                allowed: false,
                decision_reason: Some(DecisionReason::SafetyCheck {
                    reason: message,
                    classifier_approvable,
                }),
            };
        }
    }

    // 3. Check if path is in allowed working directory
    let paths_for_wd = precomputed_paths_to_check
        .map(|p| p.to_vec())
        .unwrap_or_else(|| filesystem::get_paths_for_permission_check(resolved_path));
    let is_in_working_dir =
        filesystem::path_in_allowed_working_path(resolved_path, context, &paths_for_wd);

    if is_in_working_dir {
        if matches!(operation_type, FileOperationType::Read)
            || context.mode == PermissionMode::AcceptEdits
        {
            return PathCheckResult {
                allowed: true,
                decision_reason: None,
            };
        }
        // Write/create without acceptEdits mode falls through to check allow rules
    }

    // 3.5. For read operations, check internal readable paths
    if matches!(operation_type, FileOperationType::Read) {
        let input = serde_json::Value::Null;
        let internal_read_result =
            filesystem_path_check::check_readable_internal_path(resolved_path, &input);
        if let PermissionResult::Allow(allow) = internal_read_result {
            return PathCheckResult {
                allowed: true,
                decision_reason: allow.decision_reason,
            };
        }
    }

    // 3.7. For write/create operations to paths OUTSIDE the working directory,
    // check the sandbox write allowlist.
    if !matches!(operation_type, FileOperationType::Read)
        && !is_in_working_dir
        && is_path_in_sandbox_write_allowlist(resolved_path)
    {
        return PathCheckResult {
            allowed: true,
            decision_reason: Some(DecisionReason::Other {
                reason: "Path is in sandbox write allowlist".to_string(),
            }),
        };
    }

    // 4. Check allow rules for the operation type
    if let Some(allow_rule) = filesystem_pattern::matching_rule_for_input(
        resolved_path,
        context,
        permission_type,
        "allow",
    ) {
        return PathCheckResult {
            allowed: true,
            decision_reason: Some(DecisionReason::Rule { rule: allow_rule }),
        };
    }

    // 5. Path is not allowed
    PathCheckResult {
        allowed: false,
        decision_reason: None,
    }
}

// ---------------------------------------------------------------------------
// Glob pattern validation
// ---------------------------------------------------------------------------

/// Validates a glob pattern by checking its base directory.
///
/// Returns the validation result for the base path where the glob would expand.
pub fn validate_glob_pattern(
    clean_path: &str,
    cwd: &str,
    tool_permission_context: &ToolPermissionContext,
    operation_type: FileOperationType,
) -> ResolvedPathCheckResult {
    if contains_path_traversal(clean_path) {
        // For patterns with path traversal, resolve the full path
        let absolute_path = if Path::new(clean_path).is_absolute() {
            clean_path.to_string()
        } else {
            Path::new(cwd)
                .join(clean_path)
                .to_string_lossy()
                .to_string()
        };
        let (resolved_path, is_canonical) = safe_resolve_path(&absolute_path);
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
        return ResolvedPathCheckResult {
            allowed: result.allowed,
            resolved_path,
            decision_reason: result.decision_reason,
        };
    }

    let base_path = get_glob_base_directory(clean_path);
    let absolute_base_path = if Path::new(&base_path).is_absolute() {
        base_path.clone()
    } else {
        Path::new(cwd)
            .join(&base_path)
            .to_string_lossy()
            .to_string()
    };
    let (resolved_path, is_canonical) = safe_resolve_path(&absolute_base_path);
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
