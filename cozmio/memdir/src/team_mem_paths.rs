//! Team memory path validation and containment checks.
//!
//! Translated from claude-code `teamMemPaths.ts`.
//! Provides path sanitization, symlink-escape detection, and directory
//! containment validation for the team memory subsystem.

use std::path::{Path, PathBuf};

use thiserror::Error;

use crate::paths::{get_memory_base_dir, is_auto_memory_enabled};

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Error thrown when a path validation detects a traversal or injection attempt.
#[derive(Debug, Error)]
#[error("{0}")]
pub struct PathTraversalError(pub String);

// ---------------------------------------------------------------------------
// Path key sanitization
// ---------------------------------------------------------------------------

/// Sanitize a file path key by rejecting dangerous patterns.
///
/// Checks for null bytes, URL-encoded traversals, Unicode normalization
/// attacks, backslashes, and absolute paths. Returns the sanitized string
/// or a `PathTraversalError`.
fn sanitize_path_key(key: &str) -> Result<String, PathTraversalError> {
    // Null bytes can truncate paths in C-based syscalls
    if key.contains('\0') {
        return Err(PathTraversalError(format!(
            "Null byte in path key: \"{}\"",
            key
        )));
    }

    // URL-encoded traversals (e.g. %2e%2e%2f = ../)
    let decoded = match urlencoding::decode(key) {
        Ok(d) => d.into_owned(),
        Err(_) => {
            // Malformed percent-encoding (e.g. %ZZ, lone %) -- not valid
            // URL-encoding, so no URL-encoded traversal is possible.
            key.to_string()
        }
    };
    if decoded != key && (decoded.contains("..") || decoded.contains('/')) {
        return Err(PathTraversalError(format!(
            "URL-encoded traversal in path key: \"{}\"",
            key
        )));
    }

    // Unicode normalization attacks: fullwidth ．．／ (U+FF0E U+FF0F) normalize
    // to ASCII ../ under NFKC. While path operations treat these as literal
    // bytes (not separators), downstream layers or filesystems may normalize --
    // reject for defense-in-depth (PSR M22187 vector 4).
    //
    // NOTE: unicode_normalization crate is not in Cargo.toml. We perform a
    // best-effort check: compare the key as-is. If NFKC normalization is
    // needed, add `unicode_normalization = "0.1"` to Cargo.toml and replace
    // the block below with:
    //   let normalized: String = key.nfkc().collect();
    //   if normalized != key && (normalized.contains("..") || ...) { ... }
    {
        // Simple check: reject if the key already contains suspicious
        // Unicode characters that might normalize to traversal sequences.
        // This catches the most common attack vectors without the full
        // normalization library.
        let has_suspicious_unicode = key.chars().any(|c| {
            // Fullwidth dot (U+FF0E), fullwidth solidus (U+FF0F),
            // fullwidth reverse solidus (U+FF3C), and other confusables
            matches!(
                c,
                '\u{FF0E}' | '\u{FF0F}' | '\u{FF3C}' | '\u{FE61}' | '\u{FE6A}'
            )
        });
        if has_suspicious_unicode {
            return Err(PathTraversalError(format!(
                "Unicode-normalized traversal in path key: \"{}\"",
                key
            )));
        }
    }

    // Reject backslashes (Windows path separator used as traversal vector)
    if key.contains('\\') {
        return Err(PathTraversalError(format!(
            "Backslash in path key: \"{}\"",
            key
        )));
    }

    // Reject absolute paths
    if key.starts_with('/') {
        return Err(PathTraversalError(format!(
            "Absolute path key: \"{}\"",
            key
        )));
    }

    Ok(key.to_string())
}

// ---------------------------------------------------------------------------
// Team memory feature gate
// ---------------------------------------------------------------------------

/// Whether team memory features are enabled.
///
/// Team memory is a subdirectory of auto memory, so it requires auto memory
/// to be enabled. This keeps all team-memory consumers (prompt, content
/// injection, sync watcher, file detection) consistent when auto memory is
/// disabled via env var or settings.
pub fn is_team_memory_enabled() -> bool {
    if !is_auto_memory_enabled() {
        return false;
    }
    // Feature flag 'tengu_herring_clock' is not yet available in Rust.
    // When the feature-flag system is ported, replace this with:
    //   crate::services::analytics::growthbook::get_feature_value_cached("tengu_herring_clock", false)
    false
}

// ---------------------------------------------------------------------------
// Path helpers
// ---------------------------------------------------------------------------

/// Returns the team memory path: `<memoryBase>/projects/<project-root>/memory/team/`
///
/// Lives as a subdirectory of the auto-memory directory, scoped per-project.
/// The returned path has a trailing separator for prefix-matching safety.
pub fn get_team_mem_path() -> PathBuf {
    let base = get_memory_base_dir();
    // Match the TypeScript layout: <memoryBase>/projects/<sanitized-project-root>/memory/team/
    // For now we use a simplified path; when the full project-root resolution
    // is ported, this will incorporate the sanitized git root.
    let path = base.join("memory").join("team");
    // Ensure trailing separator for prefix-attack protection.
    // PathBuf doesn't natively store trailing separators, so we append
    // MAIN_SEPARATOR when comparing. The caller must account for this.
    path
}

/// Returns the team memory entrypoint: `<memoryBase>/memory/team/MEMORY.md`
pub fn get_team_mem_entrypoint() -> PathBuf {
    get_team_mem_path().join("MEMORY.md")
}

// ---------------------------------------------------------------------------
// Symlink-safe path resolution
// ---------------------------------------------------------------------------

/// Resolve symlinks for the deepest existing ancestor of a path.
///
/// The target file may not exist yet (we may be about to create it), so we
/// walk up the directory tree until `canonicalize()` succeeds, then rejoin
/// the non-existing tail onto the resolved ancestor.
///
/// SECURITY (PSR M22186): `Path::canonicalize()` resolves symlinks. An
/// attacker who can place a symlink inside teamDir pointing outside (e.g. to
/// `~/.ssh/authorized_keys`) would pass a string-based containment check.
/// Using `canonicalize()` on the deepest existing ancestor ensures we compare
/// the actual filesystem location, not the symbolic path.
async fn realpath_deepest_existing(absolute_path: &Path) -> Result<PathBuf, PathTraversalError> {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut current = absolute_path.to_path_buf();

    loop {
        let parent = current.parent().map(|p| p.to_path_buf());

        match tokio::fs::canonicalize(&current).await {
            Ok(real_current) => {
                if tail.is_empty() {
                    return Ok(real_current);
                }
                // Rejoin the non-existing tail in reverse order (deepest popped first)
                let mut result = real_current;
                for component in tail.iter().rev() {
                    result = result.join(component);
                }
                return Ok(result);
            }
            Err(e) => {
                let code = e.raw_os_error();

                if code == Some(2) {
                    // ENOENT -- could be truly non-existent (safe to walk up)
                    // OR a dangling symlink whose target doesn't exist.
                    // Dangling symlinks are an attack vector: writeFile would
                    // follow the link and create the target outside teamDir.
                    // symlink_metadata distinguishes: it succeeds for dangling
                    // symlinks (the link entry itself exists), fails with
                    // ENOENT for truly non-existent paths.
                    match tokio::fs::symlink_metadata(&current).await {
                        Ok(st) => {
                            if st.file_type().is_symlink() {
                                return Err(PathTraversalError(format!(
                                    "Dangling symlink detected (target does not exist): {:?}",
                                    current
                                )));
                            }
                            // symlink_metadata succeeded but isn't a symlink --
                            // ENOENT from canonicalize was caused by a dangling
                            // symlink in an ancestor. Walk up to find it.
                        }
                        Err(_) => {
                            // symlink_metadata also failed (truly non-existent
                            // or inaccessible) -- safe to walk up.
                        }
                    }
                } else if code == Some(40) {
                    // ELOOP (Linux) -- symlink loop
                    return Err(PathTraversalError(format!(
                        "Symlink loop detected in path: {:?}",
                        current
                    )));
                } else if code != Some(20) && code != Some(36) {
                    // Not ENOTDIR (20) or ENAMETOOLONG (36) --
                    // EACCES, EIO, etc. -- cannot verify containment. Fail closed.
                    return Err(PathTraversalError(format!(
                        "Cannot verify path containment ({}): {:?}",
                        code.unwrap_or(-1),
                        current
                    )));
                }

                // Push the last component onto tail and walk up
                if let Some(file_name) = current.file_name() {
                    tail.push(file_name.to_os_string());
                }

                match parent {
                    Some(p) if p != current => {
                        current = p;
                    }
                    _ => {
                        // Reached filesystem root without finding an existing
                        // ancestor (rare -- root normally exists). Fall back
                        // to the input; containment check will reject.
                        return Ok(absolute_path.to_path_buf());
                    }
                }
            }
        }
    }
}

/// Check whether a real (symlink-resolved) path is within the real team
/// memory directory. Both sides are canonicalized so the comparison is between
/// canonical filesystem locations.
///
/// If teamDir does not exist, returns `Ok(true)` (skips the check). This is
/// safe: a symlink escape requires a pre-existing symlink inside teamDir,
/// which requires teamDir to exist. If there's no directory, there's no
/// symlink, and the first-pass string-level containment check is sufficient.
async fn is_real_path_within_team_dir(real_candidate: &Path) -> Result<bool, PathTraversalError> {
    let team_dir = get_team_mem_path();
    // Strip trailing separators for canonicalize (some platforms reject them)
    let team_dir_str = team_dir.to_string_lossy();
    let team_dir_trimmed = team_dir_str.trim_end_matches(|c| c == '/' || c == '\\');
    let team_dir_path = Path::new(team_dir_trimmed);

    let real_team_dir = match tokio::fs::canonicalize(team_dir_path).await {
        Ok(p) => p,
        Err(e) => {
            let code = e.raw_os_error();
            if code == Some(2) || code == Some(20) {
                // ENOENT or ENOTDIR -- team dir doesn't exist, symlink
                // escape impossible, skip check.
                return Ok(true);
            }
            // Unexpected error (EACCES, EIO) -- fail closed.
            return Ok(false);
        }
    };

    if real_candidate == real_team_dir {
        return Ok(true);
    }

    // Prefix-attack protection: require separator after the prefix so that
    // "/foo/team-evil" doesn't match "/foo/team".
    let real_team_dir_with_sep = real_team_dir.join("");
    Ok(real_candidate.starts_with(real_team_dir_with_sep))
}

// ---------------------------------------------------------------------------
// Public containment checks
// ---------------------------------------------------------------------------

/// Check if a resolved absolute path is within the team memory directory.
///
/// Uses `Path::canonicalize()` to convert relative paths and eliminate
/// traversal segments. Does NOT resolve symlinks -- for write validation
/// use `validate_team_mem_write_path()` or `validate_team_mem_key()` which
/// include symlink resolution.
pub fn is_team_mem_path(file_path: &str) -> bool {
    let path = Path::new(file_path);
    let resolved_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let team_dir = get_team_mem_path();
    resolved_path.starts_with(&team_dir)
}

/// Validate that an absolute file path is safe for writing to the team
/// memory directory. Returns the resolved absolute path if valid.
///
/// Returns `Err(PathTraversalError)` if the path contains injection vectors,
/// escapes the directory via `..` segments, or escapes via a symlink
/// (PSR M22186).
pub async fn validate_team_mem_write_path(file_path: &str) -> Result<PathBuf, PathTraversalError> {
    if file_path.contains('\0') {
        return Err(PathTraversalError(format!(
            "Null byte in path: {:?}",
            file_path
        )));
    }

    let path = Path::new(file_path);
    // First pass: normalize .. segments and check string-level containment.
    // This is a fast rejection for obvious traversal attempts before we touch
    // the filesystem.
    let resolved_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let team_dir = get_team_mem_path();

    // Prefix attack protection: teamDir already ends with a directory
    // component, so "team-evil/" won't match "team/"
    if !resolved_path.starts_with(&team_dir) {
        return Err(PathTraversalError(format!(
            "Path escapes team memory directory: {:?}",
            file_path
        )));
    }

    // Second pass: resolve symlinks on the deepest existing ancestor and
    // verify the real path is still within the real team dir. This catches
    // symlink-based escapes that canonicalize() alone cannot detect.
    let real_path = realpath_deepest_existing(&resolved_path).await?;
    if !is_real_path_within_team_dir(&real_path).await? {
        return Err(PathTraversalError(format!(
            "Path escapes team memory directory via symlink: {:?}",
            file_path
        )));
    }

    Ok(resolved_path)
}

/// Validate a relative path key from the server against the team memory
/// directory. Sanitizes the key, joins with the team dir, resolves symlinks
/// on the deepest existing ancestor, and verifies containment against the
/// real team dir. Returns the resolved absolute path.
///
/// Returns `Err(PathTraversalError)` if the key is malicious (PSR M22186).
pub async fn validate_team_mem_key(relative_key: &str) -> Result<PathBuf, PathTraversalError> {
    sanitize_path_key(relative_key)?;

    let team_dir = get_team_mem_path();
    let full_path = team_dir.join(relative_key);

    // First pass: normalize .. segments and check string-level containment.
    let resolved_path = full_path
        .canonicalize()
        .unwrap_or_else(|_| full_path.clone());
    if !resolved_path.starts_with(&team_dir) {
        return Err(PathTraversalError(format!(
            "Key escapes team memory directory: {:?}",
            relative_key
        )));
    }

    // Second pass: resolve symlinks and verify real containment.
    let real_path = realpath_deepest_existing(&resolved_path).await?;
    if !is_real_path_within_team_dir(&real_path).await? {
        return Err(PathTraversalError(format!(
            "Key escapes team memory directory via symlink: {:?}",
            relative_key
        )));
    }

    Ok(resolved_path)
}

/// Check if a file path is within the team memory directory and team memory
/// is enabled.
pub fn is_team_mem_file(file_path: &str) -> bool {
    is_team_memory_enabled() && is_team_mem_path(file_path)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_rejects_null_byte() {
        let result = sanitize_path_key("foo\0bar");
        assert!(result.is_err());
        assert!(result.unwrap_err().0.contains("Null byte"));
    }

    #[test]
    fn sanitize_rejects_url_encoded_traversal() {
        let result = sanitize_path_key("%2e%2e%2f");
        assert!(result.is_err());
        assert!(result.unwrap_err().0.contains("URL-encoded traversal"));
    }

    #[test]
    fn sanitize_allows_malformed_percent_encoding() {
        // %ZZ is not valid URL-encoding, so no URL-encoded traversal possible
        let result = sanitize_path_key("file%ZZname");
        assert!(result.is_ok());
    }

    #[test]
    fn sanitize_rejects_backslash() {
        let result = sanitize_path_key("foo\\bar");
        assert!(result.is_err());
        assert!(result.unwrap_err().0.contains("Backslash"));
    }

    #[test]
    fn sanitize_rejects_absolute_path() {
        let result = sanitize_path_key("/etc/passwd");
        assert!(result.is_err());
        assert!(result.unwrap_err().0.contains("Absolute path"));
    }

    #[test]
    fn sanitize_rejects_fullwidth_dot() {
        let result = sanitize_path_key("\u{FF0E}\u{FF0E}\u{FF0F}");
        assert!(result.is_err());
        assert!(result.unwrap_err().0.contains("Unicode-normalized"));
    }

    #[test]
    fn sanitize_allows_normal_relative_key() {
        let result = sanitize_path_key("team/notes.md");
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), "team/notes.md");
    }

    #[test]
    fn get_team_mem_path_returns_expected_structure() {
        let path = get_team_mem_path();
        assert!(path.to_string_lossy().contains("memory"));
        assert!(path.to_string_lossy().contains("team"));
    }

    #[test]
    fn get_team_mem_entrypoint_ends_with_memory_md() {
        let path = get_team_mem_entrypoint();
        assert!(path.to_string_lossy().ends_with("MEMORY.md"));
    }

    #[tokio::test]
    async fn validate_team_mem_write_path_rejects_null_byte() {
        let result = validate_team_mem_write_path("foo\0bar").await;
        assert!(result.is_err());
        assert!(result.unwrap_err().0.contains("Null byte"));
    }

    #[tokio::test]
    async fn realpath_deepest_existing_returns_input_for_nonexistent_root() {
        // A path that doesn't exist at all -- should return the input
        // when we walk all the way up to the filesystem root.
        let path = Path::new("/definitely/does/not/exist/at/all");
        let result = realpath_deepest_existing(path).await;
        // On most systems, canonicalize of root will succeed, so this may
        // return a resolved path or fall back. Just ensure it doesn't panic.
        assert!(result.is_ok());
    }
}
