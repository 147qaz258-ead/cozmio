//! Path-canonicalization + allowed-root enforcement shared by `read`
//! / `grep` / `glob`. None of these helpers consult process-global
//! state — they take `&ToolContext` so tests can inject a tempdir.

use std::path::{Path, PathBuf};

use super::super::{ToolContext, ToolError};

/// Canonicalize `raw` (with `~/.cozmio/...` expansion) and assert it
/// resolves under `<data_dir>/world` or `<data_dir>/memory`. Returns
/// the canonical path on success.
pub fn canonicalize_under_roots(ctx: &ToolContext, raw: &str) -> Result<PathBuf, ToolError> {
    let expanded = expand_tilde_to_data_dir(ctx, raw);
    let canonical = expanded.canonicalize().map_err(|e| {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "read_failed",
        };
        ToolError::new(kind, format!("canonicalize {}: {}", expanded.display(), e))
    })?;
    ensure_under_allowed_roots(ctx, &canonical)?;
    Ok(canonical)
}

/// Same as `canonicalize_under_roots` but additionally requires the
/// resolved path to be a directory (for `grep`'s `path` argument).
pub fn canonicalize_dir_under_roots(ctx: &ToolContext, raw: &str) -> Result<PathBuf, ToolError> {
    let canonical = canonicalize_under_roots(ctx, raw)?;
    if !canonical.is_dir() {
        return Err(ToolError::new(
            "invalid_argument",
            format!("{} is not a directory", canonical.display()),
        ));
    }
    Ok(canonical)
}

/// Resolve `~/.cozmio/world/...` and `~/.cozmio/memory/...` to the
/// project's `data_dir` convention so users can paste paths from spec
/// docs. Anything else is left untouched.
pub fn expand_tilde_to_data_dir(ctx: &ToolContext, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/.cozmio/") {
        return ctx.data_dir.join(rest);
    }
    if let Some(rest) = raw.strip_prefix("~\\.cozmio\\") {
        return ctx.data_dir.join(rest);
    }
    PathBuf::from(raw)
}

/// `Ok(())` iff `canonical` is under one of the allowed roots after
/// the roots themselves are canonicalized (handles symlinks pointing
/// outside).
pub fn ensure_under_allowed_roots(ctx: &ToolContext, canonical: &Path) -> Result<(), ToolError> {
    let roots = ctx.allowed_roots();
    for root in &roots {
        if let Ok(canonical_root) = root.canonicalize() {
            if canonical.starts_with(&canonical_root) {
                return Ok(());
            }
        }
    }
    let roots_str: Vec<String> = roots.iter().map(|p| p.display().to_string()).collect();
    Err(ToolError::new(
        "path_out_of_allowed_roots",
        format!(
            "{} is not under any of: {}",
            canonical.display(),
            roots_str.join(", ")
        ),
    ))
}

/// Walk a glob pattern's components and return the longest prefix
/// that contains no glob metacharacters (`*`, `?`, `[`). Used to
/// anchor the safety check before `glob::glob` walks the pattern.
pub fn longest_non_glob_prefix(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in p.components() {
        let s = comp.as_os_str().to_string_lossy();
        if s.contains('*') || s.contains('?') || s.contains('[') {
            break;
        }
        out.push(comp);
    }
    if out.as_os_str().is_empty() {
        // E.g. pattern "*.md" with no parent: anchor at cwd via "."
        out.push(".");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("world")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        let ctx = ToolContext::new(data_dir);
        (tmp, ctx)
    }

    #[test]
    fn expand_tilde_unix_form() {
        let (_t, ctx) = make_ctx();
        let p = expand_tilde_to_data_dir(&ctx, "~/.cozmio/world/a.md");
        assert_eq!(p, ctx.data_dir.join("world").join("a.md"));
    }

    #[test]
    fn expand_tilde_windows_form() {
        let (_t, ctx) = make_ctx();
        let p = expand_tilde_to_data_dir(&ctx, "~\\.cozmio\\world\\a.md");
        assert_eq!(p, ctx.data_dir.join("world").join("a.md"));
    }

    #[test]
    fn longest_non_glob_prefix_stops_at_star() {
        let p = longest_non_glob_prefix(Path::new("/data/world/days/*.md"));
        assert_eq!(p, PathBuf::from("/data/world/days"));
    }

    #[test]
    fn longest_non_glob_prefix_returns_dot_for_bare_pattern() {
        let p = longest_non_glob_prefix(Path::new("*.md"));
        assert_eq!(p, PathBuf::from("."));
    }
}
