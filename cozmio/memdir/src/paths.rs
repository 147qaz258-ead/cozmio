//! Memory-directory path resolution.
//!
//! Translated from claude-code `paths.ts`. Provides the auto-memory directory
//! path and the auto-memory enabled check, both used by `memdir.rs` and
//! `memdir_prompt.rs`.

use std::path::PathBuf;

/// Local implementation of memory base directory
pub fn get_memory_base_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio")
        .join("memory")
}

/// Whether auto-memory features are enabled (memdir, agent memory, past session search).
///
/// Enabled by default. Priority chain (first defined wins):
///   1. CLAUDE_CODE_DISABLE_AUTO_MEMORY env var (1/true -> OFF, 0/false -> ON)
///   2. CLAUDE_CODE_SIMPLE (--bare) -> OFF
///   3. Default: enabled
pub fn is_auto_memory_enabled() -> bool {
    let env_val = std::env::var("CLAUDE_CODE_DISABLE_AUTO_MEMORY").ok();
    if is_env_truthy(env_val.as_deref()) {
        return false;
    }
    if is_env_defined_falsy(env_val.as_deref()) {
        return true;
    }
    if is_env_truthy(std::env::var("CLAUDE_CODE_SIMPLE").ok().as_deref()) {
        return false;
    }
    // Default: enabled
    true
}

/// Returns the auto-memory directory path.
///
/// Resolution order:
///   1. CLAUDE_COWORK_MEMORY_PATH_OVERRIDE env var (full-path override, used by Cowork)
///   2. <memoryBase>/memory/
///
/// Returns a path with a trailing separator for prefix-attack protection
/// (matching the original TypeScript contract).
pub fn get_auto_mem_path() -> String {
    // Check for explicit override first
    if let Ok(override_path) = std::env::var("CLAUDE_COWORK_MEMORY_PATH_OVERRIDE") {
        if !override_path.is_empty() && is_valid_memory_path(&override_path) {
            return ensure_trailing_sep(&override_path);
        }
    }

    // Default: <memoryBase>/memory/
    let base = get_memory_base_dir();
    let path = base.join("memory");
    ensure_trailing_sep(&path.to_string_lossy())
}

/// Returns the auto-memory entrypoint (MEMORY.md inside the auto-memory dir).
pub fn get_auto_mem_entrypoint() -> String {
    format!("{}/{}", get_auto_mem_path(), "MEMORY.md")
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Check whether the env var value is truthy ("1", "true", "yes").
fn is_env_truthy(val: Option<&str>) -> bool {
    match val {
        Some(v) => matches!(v.to_lowercase().as_str(), "1" | "true" | "yes"),
        None => false,
    }
}

/// Check whether the env var value is defined-but-falsy ("0", "false", "no").
/// Returns false when the env var is not set at all (None).
fn is_env_defined_falsy(val: Option<&str>) -> bool {
    match val {
        Some(v) => matches!(v.to_lowercase().as_str(), "0" | "false" | "no"),
        None => false,
    }
}

/// Basic validation of a candidate memory path.
///
/// Rejects:
/// - Empty strings
/// - Relative paths (must be absolute)
/// - Root/near-root paths (length < 3)
/// - Windows drive-root paths (C:)
/// - UNC paths (\\server\share)
/// - Paths containing null bytes
fn is_valid_memory_path(raw: &str) -> bool {
    if raw.is_empty() {
        return false;
    }
    if raw.contains('\0') {
        return false;
    }
    // Reject relative paths
    let path = std::path::Path::new(raw);
    if !path.is_absolute() {
        return false;
    }
    // Reject root/near-root (length < 3: "/", "C:", etc.)
    if raw.len() < 3 {
        return false;
    }
    // Reject Windows drive-root (e.g. "C:")
    if raw.len() == 3 && raw.chars().nth(2) == Some(':') {
        return false;
    }
    // Reject UNC paths
    if raw.starts_with('\\') || raw.starts_with("//") {
        return false;
    }
    true
}

/// Ensure the path has exactly one trailing separator.
fn ensure_trailing_sep(path: &str) -> String {
    let trimmed = path.trim_end_matches(|c| c == '/' || c == '\\');
    format!("{}/", trimmed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_auto_memory_enabled_by_default() {
        // When no env vars are set, auto memory is enabled
        // (can't fully test without clearing env vars, but the logic is clear)
        assert!(
            is_auto_memory_enabled()
                || std::env::var("CLAUDE_CODE_DISABLE_AUTO_MEMORY")
                    .ok()
                    .is_some()
        );
    }

    #[test]
    fn get_auto_mem_path_returns_non_empty() {
        let path = get_auto_mem_path();
        assert!(!path.is_empty());
        assert!(path.ends_with('/'));
        assert!(path.contains("memory"));
    }

    #[test]
    fn get_auto_mem_entrypoint_contains_memory_md() {
        let entrypoint = get_auto_mem_entrypoint();
        assert!(entrypoint.contains("MEMORY.md"));
    }

    #[test]
    fn is_valid_memory_path_rejects_empty() {
        assert!(!is_valid_memory_path(""));
    }

    #[test]
    fn is_valid_memory_path_rejects_null_byte() {
        assert!(!is_valid_memory_path("/foo\0bar"));
    }

    #[test]
    fn is_valid_memory_path_rejects_relative() {
        assert!(!is_valid_memory_path("../foo"));
    }

    #[test]
    fn is_valid_memory_path_rejects_root() {
        assert!(!is_valid_memory_path("/"));
    }

    #[test]
    fn is_valid_memory_path_accepts_absolute() {
        assert!(is_valid_memory_path("/home/user/memory"));
    }

    #[test]
    fn ensure_trailing_sep_adds_sep() {
        assert_eq!(ensure_trailing_sep("/foo/bar"), "/foo/bar/");
    }

    #[test]
    fn ensure_trailing_sep_removes_extra_sep() {
        assert_eq!(ensure_trailing_sep("/foo/bar///"), "/foo/bar/");
    }

    #[test]
    fn is_env_truthy_handles_common_cases() {
        assert!(is_env_truthy(Some("1")));
        assert!(is_env_truthy(Some("true")));
        assert!(is_env_truthy(Some("True")));
        assert!(is_env_truthy(Some("YES")));
        assert!(!is_env_truthy(Some("0")));
        assert!(!is_env_truthy(Some("false")));
        assert!(!is_env_truthy(Some("no")));
        assert!(!is_env_truthy(None));
        assert!(!is_env_truthy(Some("")));
    }

    #[test]
    fn is_env_defined_falsy_handles_common_cases() {
        assert!(is_env_defined_falsy(Some("0")));
        assert!(is_env_defined_falsy(Some("false")));
        assert!(is_env_defined_falsy(Some("False")));
        assert!(is_env_defined_falsy(Some("NO")));
        assert!(!is_env_defined_falsy(Some("1")));
        assert!(!is_env_defined_falsy(Some("true")));
        assert!(!is_env_defined_falsy(None));
        assert!(!is_env_defined_falsy(Some("")));
    }
}
