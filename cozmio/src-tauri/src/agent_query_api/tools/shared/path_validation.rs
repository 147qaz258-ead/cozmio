//! Path-canonicalization + allowed-root enforcement shared by `read`
//! / `grep` / `glob`. None of these helpers consult process-global
//! state — they take `&ToolContext` so tests can inject a tempdir.

use std::path::{Path, PathBuf};

use super::super::{ToolContext, ToolError};

/// Canonicalize `raw` (with `~/.cozmio/...` expansion) and assert it
/// resolves under `<data_dir>/world` or `<data_dir>/memory`. Returns
/// the canonical path on success.
///
/// On file_not_found, the error includes recovery information:
/// requested_path, resolved_path, allowed_roots, accepted_path_forms.
pub fn canonicalize_under_roots(ctx: &ToolContext, raw: &str) -> Result<PathBuf, ToolError> {
    let expanded = expand_tilde_to_data_dir(ctx, raw);
    let canonical = expanded.canonicalize().map_err(|e| {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "read_failed",
        };
        if kind == "file_not_found" {
            let roots: Vec<String> = ctx
                .allowed_roots()
                .iter()
                .map(|p| p.display().to_string())
                .collect();
            ToolError::file_not_found_with_recovery(
                raw,
                &expanded.display().to_string(),
                &roots,
            )
        } else {
            ToolError::new(kind, format!("canonicalize {}: {}", expanded.display(), e))
        }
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

/// Resolve model-facing Cozmio paths to the project's `data_dir`
/// convention so tool calls can use either the documented
/// `~/.cozmio/...` form or the shorter `world/...` / `memory/...`
/// form shown in context snippets. Anything else is left untouched.
pub fn expand_tilde_to_data_dir(ctx: &ToolContext, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/.cozmio/") {
        return ctx.data_dir.join(rest);
    }
    if let Some(rest) = raw.strip_prefix("~\\.cozmio\\") {
        return ctx.data_dir.join(rest);
    }
    if let Some(rest) = raw.strip_prefix("world/") {
        return ctx.data_dir.join("world").join(rest);
    }
    if let Some(rest) = raw.strip_prefix("world\\") {
        return ctx.data_dir.join("world").join(rest);
    }
    if let Some(rest) = raw.strip_prefix("memory/") {
        return ctx.data_dir.join("memory").join(rest);
    }
    if let Some(rest) = raw.strip_prefix("memory\\") {
        return ctx.data_dir.join("memory").join(rest);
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
    fn expand_relative_world_and_memory_forms() {
        let (_t, ctx) = make_ctx();
        let world = expand_tilde_to_data_dir(&ctx, "world/current.md");
        let memory = expand_tilde_to_data_dir(&ctx, "memory/profile.md");
        assert_eq!(world, ctx.data_dir.join("world").join("current.md"));
        assert_eq!(memory, ctx.data_dir.join("memory").join("profile.md"));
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

    #[test]
    fn file_not_found_error_contains_recovery_info() {
        let (_t, ctx) = make_ctx();
        let err = canonicalize_under_roots(&ctx, "world/nope.md").unwrap_err();
        assert_eq!(err.error_kind, "file_not_found");
        assert_eq!(err.requested_path, "world/nope.md");
        assert!(!err.resolved_path.is_empty());
        assert!(!err.allowed_roots.is_empty());
        assert!(!err.accepted_path_forms.is_empty());
        // accepted_path_forms should include both tilde and bare forms.
        assert!(err.accepted_path_forms.iter().any(|f| f.contains("~/.cozmio")));
        assert!(err.accepted_path_forms.iter().any(|f| f.starts_with("world/")));
    }

    #[test]
    fn file_not_found_error_has_no_semantic_fields() {
        let (_t, ctx) = make_ctx();
        let err = canonicalize_under_roots(&ctx, "world/nope.md").unwrap_err();
        let json = serde_json::to_string(&err).unwrap();
        for forbidden in ["stuck", "task_stage", "user_intent", "importance", "urgency", "should", "please", "请"] {
            assert!(
                !json.contains(forbidden),
                "error JSON must not contain semantic field '{}'",
                forbidden
            );
        }
    }

    #[test]
    fn read_accepts_model_visible_bare_world_path() {
        let (_t, ctx) = make_ctx();
        let file = ctx.data_dir.join("world").join("current.md");
        std::fs::write(&file, "hello").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "world/current.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "hello");
    }

    #[test]
    fn read_accepts_model_visible_bare_memory_path() {
        let (_t, ctx) = make_ctx();
        let file = ctx.data_dir.join("memory").join("profile.md");
        std::fs::write(&file, "profile").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "memory/profile.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "profile");
    }

    #[test]
    fn read_accepts_tilde_form_and_bare_form_equally() {
        let (_t, ctx) = make_ctx();
        let file = ctx.data_dir.join("world").join("current.md");
        std::fs::write(&file, "data").unwrap();
        let c1 = canonicalize_under_roots(&ctx, "~/.cozmio/world/current.md").unwrap();
        let c2 = canonicalize_under_roots(&ctx, "world/current.md").unwrap();
        assert_eq!(c1, c2);
    }
}
