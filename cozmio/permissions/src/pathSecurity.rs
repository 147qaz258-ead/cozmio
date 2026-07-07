//! Path security validation functions.
//!
//! Handles tilde expansion, UNC path checks, shell expansion detection,
//! dangerous removal path detection, and the top-level `validate_path` entry
//! point that combines all security checks before delegating to the
//! permission-allowing logic in `pathValidation`.

use once_cell::sync::Lazy;
use regex::Regex;
use std::path::Path;

use super::path_validation::{
    is_path_allowed, validate_glob_pattern, FileOperationType, ResolvedPathCheckResult,
    GLOB_PATTERN_REGEX,
};
use super::permission_types::{PermissionDecisionReason as DecisionReason, ToolPermissionContext};

// ---------------------------------------------------------------------------
// Regex patterns
// ---------------------------------------------------------------------------

static WINDOWS_DRIVE_ROOT_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[A-Za-z]:/?$").expect("invalid WINDOWS_DRIVE_ROOT_REGEX"));

static WINDOWS_DRIVE_CHILD_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"^[A-Za-z]:/[^/]+$").expect("invalid WINDOWS_DRIVE_CHILD_REGEX"));

static SLASH_RUN_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\\/]+").expect("invalid SLASH_RUN_REGEX"));

static HOME_SLASH_RUN_REGEX: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"/+").expect("invalid HOME_SLASH_RUN_REGEX"));

// ---------------------------------------------------------------------------
// Tilde expansion
// ---------------------------------------------------------------------------

/// Expands tilde (`~`) at the start of a path to the user's home directory.
///
/// Note: `~username` expansion is **not** supported for security reasons.
pub fn expand_tilde(path: &str) -> String {
    if path == "~" || path.starts_with("~/") {
        if let Some(home) = dirs::home_dir() {
            let home_str = home.to_string_lossy();
            return format!("{}{}", home_str, &path[1..]);
        }
    }
    // On Windows, also handle ~\ prefix
    if cfg!(target_os = "windows") && path.starts_with("~\\") {
        if let Some(home) = dirs::home_dir() {
            let home_str = home.to_string_lossy();
            return format!("{}{}", home_str, &path[1..]);
        }
    }
    path.to_string()
}

// ---------------------------------------------------------------------------
// UNC path detection
// ---------------------------------------------------------------------------

/// Checks whether a path contains a vulnerable UNC path that could leak
/// credentials or access network resources.
///
/// UNC paths start with `\\` (Windows) or `//` (POSIX) followed by a server
/// name. They can access remote resources, leak credentials via NTLM, and
/// bypass working-directory restrictions.
pub fn contains_vulnerable_unc_path(path: &str) -> bool {
    // Windows UNC: \\server\share
    if path.starts_with("\\\\") {
        return true;
    }
    // POSIX-style UNC: //server/share (but not the POSIX root //)
    if path.starts_with("//") && path.len() > 2 && !path.starts_with("///") {
        // Distinguish //server from just // (which is a POSIX path oddity)
        let after = &path[2..];
        if !after.starts_with('/') && !after.is_empty() {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Path traversal detection
// ---------------------------------------------------------------------------

/// Checks whether a path contains a `..` traversal component.
///
/// This is a security check to prevent paths like `../../etc/passwd` from
/// bypassing working-directory restrictions.
pub fn contains_path_traversal(path: &str) -> bool {
    // Check for .. as a path component (not just a substring like "file..txt")
    let normalized = path.replace('\\', "/");
    for component in normalized.split('/') {
        if component == ".." {
            return true;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Dangerous removal path detection
// ---------------------------------------------------------------------------

/// Checks if a resolved path is dangerous for removal operations (`rm`/`rmdir`).
///
/// Dangerous paths are:
/// - Wildcard `*` (removes all files in directory)
/// - Any path ending with `/*` or `\*`
/// - Root directory (`/`)
/// - Home directory
/// - Direct children of root (`/usr`, `/tmp`, `/etc`, etc.)
/// - Windows drive root (`C:\`, `D:\`) and direct children (`C:\Windows`)
pub fn is_dangerous_removal_path(resolved_path: &str) -> bool {
    // Collapse runs of slashes so C:\\Windows (valid in PowerShell) doesn't
    // bypass the drive-child check.
    let forward_slashed = SLASH_RUN_REGEX.replace_all(resolved_path, "/").to_string();

    if forward_slashed == "*" || forward_slashed.ends_with("/*") {
        return true;
    }

    let normalized_path = if forward_slashed == "/" {
        forward_slashed.clone()
    } else {
        forward_slashed.trim_end_matches('/').to_string()
    };

    if normalized_path == "/" {
        return true;
    }

    if WINDOWS_DRIVE_ROOT_REGEX.is_match(&normalized_path) {
        return true;
    }

    if let Some(home) = dirs::home_dir() {
        let home_str = home.to_string_lossy().replace('\\', "/");
        let normalized_home = HOME_SLASH_RUN_REGEX.replace_all(&home_str, "/").to_string();
        if normalized_path == normalized_home {
            return true;
        }
    }

    // Direct children of root: /usr, /tmp, /etc (but not /usr/local)
    let parent_dir = Path::new(&normalized_path)
        .parent()
        .map(|p| p.to_string_lossy().to_string())
        .unwrap_or_default();
    if parent_dir == "/" {
        return true;
    }

    if WINDOWS_DRIVE_CHILD_REGEX.is_match(&normalized_path) {
        return true;
    }

    false
}

// ---------------------------------------------------------------------------
// Top-level path validation
// ---------------------------------------------------------------------------

/// Validates a file system path, handling tilde expansion and glob patterns.
///
/// Returns whether the path is allowed and the resolved path for error messages.
/// Performs security checks for:
/// - UNC paths that could leak credentials
/// - Tilde expansion variants (`~user`, `~+`, `~-`) that `expand_tilde` doesn't handle
/// - Shell expansion syntax (`$VAR`, `%VAR%`, `=cmd`)
/// - Glob patterns in write/create operations
pub fn validate_path(
    path: &str,
    cwd: &str,
    tool_permission_context: &ToolPermissionContext,
    operation_type: FileOperationType,
) -> ResolvedPathCheckResult {
    // Remove surrounding quotes if present
    let trimmed = path.trim_matches(|c| c == '\'' || c == '"');
    let clean_path = expand_tilde(trimmed);

    // SECURITY: Block UNC paths that could leak credentials
    if contains_vulnerable_unc_path(&clean_path) {
        return ResolvedPathCheckResult {
            allowed: false,
            resolved_path: clean_path.clone(),
            decision_reason: Some(DecisionReason::Other {
                reason: "UNC network paths require manual approval".to_string(),
            }),
        };
    }

    // SECURITY: Reject tilde variants (~user, ~+, ~-, ~N) that expand_tilde
    // doesn't handle. expand_tilde resolves ~ and ~/ to $HOME, but ~root, ~+,
    // ~- etc. are left as literal text and resolved as relative paths. The
    // shell expands these differently, creating a TOCTOU gap.
    if clean_path.starts_with('~') {
        return ResolvedPathCheckResult {
            allowed: false,
            resolved_path: clean_path.clone(),
            decision_reason: Some(DecisionReason::Other {
                reason: "Tilde expansion variants (~user, ~+, ~-) in paths require manual approval"
                    .to_string(),
            }),
        };
    }

    // SECURITY: Reject paths containing ANY shell expansion syntax
    // - $VAR (Unix/Linux environment variables)
    // - ${VAR} (brace expansion)
    // - $(cmd) (command substitution)
    // - %VAR% (Windows environment variables)
    // - =cmd (Zsh equals expansion)
    if clean_path.contains('$') || clean_path.contains('%') || clean_path.starts_with('=') {
        return ResolvedPathCheckResult {
            allowed: false,
            resolved_path: clean_path.clone(),
            decision_reason: Some(DecisionReason::Other {
                reason: "Shell expansion syntax in paths requires manual approval".to_string(),
            }),
        };
    }

    // SECURITY: Block glob patterns in write/create operations
    if GLOB_PATTERN_REGEX.is_match(&clean_path) {
        if matches!(
            operation_type,
            FileOperationType::Write | FileOperationType::Create
        ) {
            return ResolvedPathCheckResult {
                allowed: false,
                resolved_path: clean_path.clone(),
                decision_reason: Some(DecisionReason::Other {
                    reason: "Glob patterns are not allowed in write operations. Please specify an exact file path."
                        .to_string(),
                }),
            };
        }

        // For read operations, validate the base directory where the glob would expand
        return validate_glob_pattern(&clean_path, cwd, tool_permission_context, operation_type);
    }

    // Resolve path
    let absolute_path = if Path::new(&clean_path).is_absolute() {
        clean_path.clone()
    } else {
        let joined = Path::new(cwd).join(&clean_path);
        joined.to_string_lossy().to_string()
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

    ResolvedPathCheckResult {
        allowed: result.allowed,
        resolved_path,
        decision_reason: result.decision_reason,
    }
}

// ---------------------------------------------------------------------------
// safe_resolve_path
// ---------------------------------------------------------------------------

/// Resolves symlinks in a path and returns the canonical path along with
/// whether the resolution was fully canonical (all symlinks resolved).
pub fn safe_resolve_path(absolute_path: &str) -> (String, bool) {
    match std::fs::canonicalize(absolute_path) {
        Ok(canonical) => (canonical.to_string_lossy().to_string(), true),
        Err(_) => (absolute_path.to_string(), false),
    }
}
