//! Path-canonicalization + allowed-root enforcement shared by `read`
//! / `grep` / `glob`. None of these helpers consult process-global
//! state — they take `&ToolContext` so tests can inject a tempdir.

use std::path::{Path, PathBuf};

use super::{ToolContext, ToolError};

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
            ToolError::file_not_found_with_recovery(ctx, raw, &expanded.display().to_string())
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
/// `~/.cozmio/...` form or the shorter `<alias>/...` form shown
/// in context snippets. Anything else is left untouched.
///
/// When a capability manifest is loaded, all alias prefixes from the
/// manifest are recognized (e.g. `workspace/...`, `skills/...`).
/// Without a manifest, only `world/` and `memory/` are recognized.
pub fn expand_tilde_to_data_dir(ctx: &ToolContext, raw: &str) -> PathBuf {
    // Tilde form: ~/.cozmio/<rest> → data_dir/<rest>
    if let Some(rest) = raw.strip_prefix("~/.cozmio/") {
        return resolve_model_path(ctx, rest).unwrap_or_else(|| ctx.data_dir.join(rest));
    }
    if let Some(rest) = raw.strip_prefix("~\\.cozmio\\") {
        return resolve_model_path(ctx, rest).unwrap_or_else(|| ctx.data_dir.join(rest));
    }

    if let Some(resolved) = resolve_model_path(ctx, raw) {
        return resolved;
    }

    PathBuf::from(raw)
}

fn resolve_model_path(ctx: &ToolContext, raw: &str) -> Option<PathBuf> {
    let normalized = raw.replace('\\', "/");

    if normalized == "state/world" {
        return Some(ctx.data_dir.join("state").join("world"));
    }
    if let Some(rest) = normalized.strip_prefix("state/world/") {
        return Some(ctx.data_dir.join("state").join("world").join(rest));
    }

    // Alias form: <alias>/rest → alias_path/rest
    // Try all known aliases from the manifest (longest match first to
    // avoid "memory" matching before "memory/skills").
    let mut aliases: Vec<(String, PathBuf)> = ctx.alias_paths();
    // Sort by alias length descending so "memory/skills" matches before "memory"
    aliases.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

    for (alias, alias_path) in &aliases {
        // Unix separator
        let prefix = format!("{}/", alias);
        if let Some(rest) = raw.strip_prefix(&prefix) {
            return Some(alias_path.join(rest));
        }
        // Windows separator
        let prefix_win = format!("{}\\", alias);
        if let Some(rest) = raw.strip_prefix(&prefix_win) {
            return Some(alias_path.join(rest));
        }
        // Exact match (no trailing separator) — treat as root dir
        if raw == alias {
            return Some(alias_path.clone());
        }
    }

    None
}

/// `Ok(())` iff `canonical` is under one of the allowed roots after
/// the roots themselves are canonicalized (handles symlinks pointing
/// outside).
pub fn ensure_under_allowed_roots(ctx: &ToolContext, canonical: &Path) -> Result<(), ToolError> {
    let roots = ctx.readable_roots();
    ensure_under_roots(&roots, canonical)
}

/// `Ok(())` iff `canonical` is under one of the writable roots.
/// Used by the write tool to enforce write capability.
pub fn ensure_under_writable_roots(ctx: &ToolContext, canonical: &Path) -> Result<(), ToolError> {
    let roots = ctx.writable_roots();
    ensure_under_roots_with_cap(&roots, canonical, "write")
}

/// Generic: check that `canonical` is under one of `roots`.
fn ensure_under_roots(roots: &[PathBuf], canonical: &Path) -> Result<(), ToolError> {
    for root in roots {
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

/// Like `ensure_under_roots` but with a specific capability label for the error.
fn ensure_under_roots_with_cap(
    roots: &[PathBuf],
    canonical: &Path,
    capability: &str,
) -> Result<(), ToolError> {
    for root in roots {
        if let Ok(canonical_root) = root.canonicalize() {
            if canonical.starts_with(&canonical_root) {
                return Ok(());
            }
        }
    }
    let roots_str: Vec<String> = roots.iter().map(|p| p.display().to_string()).collect();
    Err(ToolError {
        error_kind: "missing_capability".to_string(),
        message: format!(
            "{} requires {} capability; available writable roots: {}",
            canonical.display(),
            capability,
            roots_str.join(", ")
        ),
        requested_path: String::new(),
        resolved_path: canonical.display().to_string(),
        cwd_or_runtime_root: String::new(),
        status: String::new(),
        suggestion: ToolError::suggestion_for_kind("missing_capability"),
        available_roots: Vec::new(),
        accepted_path_forms: Vec::new(),
        available_matches: Vec::new(),
    })
}

/// Canonicalize under writable roots. For the write tool.
pub fn canonicalize_under_writable_roots(
    ctx: &ToolContext,
    raw: &str,
) -> Result<PathBuf, ToolError> {
    let expanded = expand_tilde_to_data_dir(ctx, raw);
    let canonical = expanded.canonicalize().map_err(|e| {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "read_failed",
        };
        ToolError::new(kind, format!("canonicalize {}: {}", expanded.display(), e))
    })?;
    ensure_under_writable_roots(ctx, &canonical)?;
    Ok(canonical)
}

/// Canonicalize under writable roots, creating parent dirs if needed.
/// For the write tool when creating new files.
pub fn canonicalize_under_writable_roots_with_parents(
    ctx: &ToolContext,
    raw: &str,
) -> Result<PathBuf, ToolError> {
    let expanded = expand_tilde_to_data_dir(ctx, raw);

    // For write, we need to check that the *parent* is under writable roots
    // (the file itself may not exist yet).
    let parent = expanded.parent().unwrap_or(&expanded);
    // Try to canonicalize the parent. If it doesn't exist, create it.
    let canonical_parent = if parent.exists() {
        parent.canonicalize().map_err(|e| {
            ToolError::new(
                "read_failed",
                format!("canonicalize parent {}: {}", parent.display(), e),
            )
        })?
    } else {
        // Create parent dirs, then canonicalize
        std::fs::create_dir_all(parent).map_err(|e| {
            ToolError::new(
                "write_failed",
                format!("create parent {}: {}", parent.display(), e),
            )
        })?;
        parent.canonicalize().map_err(|e| {
            ToolError::new(
                "read_failed",
                format!("canonicalize parent {}: {}", parent.display(), e),
            )
        })?
    };

    ensure_under_writable_roots(ctx, &canonical_parent)?;

    // Return the full path (may not exist yet)
    Ok(canonical_parent.join(
        expanded
            .file_name()
            .unwrap_or_else(|| std::ffi::OsStr::new("")),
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
        std::fs::create_dir_all(data_dir.join("state").join("world")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        let ctx = ToolContext::new(data_dir);
        (tmp, ctx)
    }

    fn make_ctx_with_manifest() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("state").join("world")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        std::fs::create_dir_all(data_dir.join("workspace")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory").join("skills")).unwrap();
        let manifest = cozmio_memory::CapabilityManifest {
            roots: cozmio_memory::workspace_bootstrap::default_roots(&data_dir),
        };
        let ctx = ToolContext::with_manifest(data_dir, manifest);
        (tmp, ctx)
    }

    #[test]
    fn expand_tilde_unix_form() {
        let (_t, ctx) = make_ctx();
        let p = expand_tilde_to_data_dir(&ctx, "~/.cozmio/world/a.md");
        assert_eq!(p, ctx.data_dir.join("state").join("world").join("a.md"));
    }

    #[test]
    fn expand_tilde_windows_form() {
        let (_t, ctx) = make_ctx();
        let p = expand_tilde_to_data_dir(&ctx, "~\\.cozmio\\world\\a.md");
        assert_eq!(p, ctx.data_dir.join("state").join("world").join("a.md"));
    }

    #[test]
    fn expand_relative_world_and_memory_forms() {
        let (_t, ctx) = make_ctx();
        let world = expand_tilde_to_data_dir(&ctx, "world/current.md");
        let memory = expand_tilde_to_data_dir(&ctx, "memory/USER.md");
        assert_eq!(
            world,
            ctx.data_dir.join("state").join("world").join("current.md")
        );
        assert_eq!(memory, ctx.data_dir.join("memory").join("USER.md"));
    }

    #[test]
    fn expand_legacy_state_world_form_matches_world_alias() {
        let (_t, ctx) = make_ctx();
        let legacy = expand_tilde_to_data_dir(&ctx, "state/world/current.md");
        let alias = expand_tilde_to_data_dir(&ctx, "world/current.md");
        assert_eq!(legacy, alias);
    }

    #[test]
    fn expand_tilde_world_alias_matches_bare_world_alias() {
        let (_t, ctx) = make_ctx();
        let tilde = expand_tilde_to_data_dir(&ctx, "~/.cozmio/world/current.md");
        let alias = expand_tilde_to_data_dir(&ctx, "world/current.md");
        assert_eq!(tilde, alias);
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
    fn file_not_found_error_has_no_semantic_fields() {
        let (_t, ctx) = make_ctx();
        let err = canonicalize_under_roots(&ctx, "world/nope.md").unwrap_err();
        let json = serde_json::to_string(&err).unwrap();
        for forbidden in [
            "stuck",
            "task_stage",
            "user_intent",
            "importance",
            "urgency",
            "should",
            "please",
            "请",
        ] {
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
        let file = ctx.data_dir.join("state").join("world").join("current.md");
        std::fs::write(&file, "hello").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "world/current.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "hello");
    }

    #[test]
    fn read_accepts_legacy_state_world_path() {
        let (_t, ctx) = make_ctx();
        let file = ctx.data_dir.join("state").join("world").join("current.md");
        std::fs::write(&file, "hello").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "state/world/current.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "hello");
    }

    #[test]
    fn read_accepts_model_visible_bare_memory_path() {
        let (_t, ctx) = make_ctx();
        let file = ctx.data_dir.join("memory").join("USER.md");
        std::fs::write(&file, "profile").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "memory/USER.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "profile");
    }

    #[test]
    fn bare_filename_not_found_suggests_alias_match() {
        let (_t, ctx) = make_ctx();
        std::fs::write(ctx.data_dir.join("memory").join("working.md"), "notes").unwrap();
        let err = canonicalize_under_roots(&ctx, "working.md").unwrap_err();
        assert_eq!(err.error_kind, "not_found");
        assert!(err
            .available_matches
            .iter()
            .any(|path| path == "memory/working.md"));
        assert!(err
            .accepted_path_forms
            .iter()
            .any(|form| form == "memory/..."));
    }

    #[test]
    fn read_accepts_tilde_form_and_bare_form_equally() {
        let (_t, ctx) = make_ctx();
        let file = ctx.data_dir.join("state").join("world").join("current.md");
        std::fs::write(&file, "data").unwrap();
        let c1 = canonicalize_under_roots(&ctx, "~/.cozmio/world/current.md").unwrap();
        let c2 = canonicalize_under_roots(&ctx, "world/current.md").unwrap();
        assert_eq!(c1, c2);
    }

    #[test]
    fn manifest_expands_workspace_alias() {
        let (_t, ctx) = make_ctx_with_manifest();
        let file = ctx.data_dir.join("workspace").join("scratch.md");
        std::fs::write(&file, "hello").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "workspace/scratch.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "hello");
    }

    #[test]
    fn manifest_expands_skills_alias() {
        let (_t, ctx) = make_ctx_with_manifest();
        let file = ctx.data_dir.join("memory").join("skills").join("test.md");
        std::fs::write(&file, "skill").unwrap();
        let canonical = canonicalize_under_roots(&ctx, "skills/test.md").unwrap();
        assert!(canonical.exists());
        assert_eq!(std::fs::read_to_string(&canonical).unwrap(), "skill");
    }

    #[test]
    fn manifest_tilde_expands_all_aliases() {
        let (_t, ctx) = make_ctx_with_manifest();
        let file = ctx.data_dir.join("workspace").join("a.md");
        std::fs::write(&file, "x").unwrap();
        let c1 = canonicalize_under_roots(&ctx, "~/.cozmio/workspace/a.md").unwrap();
        let c2 = canonicalize_under_roots(&ctx, "workspace/a.md").unwrap();
        assert_eq!(c1, c2);
    }

    #[test]
    fn writable_roots_include_memory_and_workspace() {
        let (_t, ctx) = make_ctx_with_manifest();
        let writable = ctx.writable_roots();
        let writable_str: Vec<String> = writable.iter().map(|p| p.display().to_string()).collect();
        assert!(writable_str.iter().any(|s| s.contains("memory")));
        assert!(writable_str.iter().any(|s| s.contains("workspace")));
    }

    #[test]
    fn writable_roots_exclude_world() {
        let (_t, ctx) = make_ctx_with_manifest();
        let writable = ctx.writable_roots();
        let writable_str: Vec<String> = writable.iter().map(|p| p.display().to_string()).collect();
        assert!(!writable_str.iter().any(|s| s.ends_with("world")));
    }

    #[test]
    fn write_to_world_rejected_by_writable_roots() {
        let (_t, ctx) = make_ctx_with_manifest();
        let file = ctx.data_dir.join("state").join("world").join("current.md");
        std::fs::write(&file, "data").unwrap();
        let result = canonicalize_under_writable_roots(&ctx, "world/current.md");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert_eq!(err.error_kind, "missing_capability");
    }

    #[test]
    fn write_to_memory_accepted_by_writable_roots() {
        let (_t, ctx) = make_ctx_with_manifest();
        let file = ctx.data_dir.join("memory").join("USER.md");
        std::fs::write(&file, "data").unwrap();
        let result = canonicalize_under_writable_roots(&ctx, "memory/USER.md");
        assert!(result.is_ok());
    }

    #[test]
    fn write_to_workspace_accepted_by_writable_roots() {
        let (_t, ctx) = make_ctx_with_manifest();
        let file = ctx.data_dir.join("workspace").join("scratch.md");
        std::fs::write(&file, "data").unwrap();
        let result = canonicalize_under_writable_roots(&ctx, "workspace/scratch.md");
        assert!(result.is_ok());
    }

    #[test]
    fn dynamic_root_allows_read_and_write() {
        let (_t, ctx) = make_ctx_with_manifest();
        // Add a dynamic "notes" root
        let notes_dir = ctx.data_dir.join("notes");
        std::fs::create_dir_all(&notes_dir).unwrap();
        std::fs::write(notes_dir.join("a.md"), "note").unwrap();

        let notes_root = cozmio_memory::CapabilityRoot {
            alias: "notes".to_string(),
            path: notes_dir.display().to_string(),
            read: true,
            write: true,
            source: "test".to_string(),
        };

        // Simulate adding the root by creating a new context with extended manifest
        let mut manifest = ctx.manifest.clone().unwrap();
        manifest.roots.push(notes_root);
        let ctx2 = ToolContext::with_manifest(ctx.data_dir.clone(), manifest);

        let canonical = canonicalize_under_roots(&ctx2, "notes/a.md").unwrap();
        assert!(canonical.exists());

        let writable = canonicalize_under_writable_roots(&ctx2, "notes/a.md").unwrap();
        assert!(writable.exists());
    }

    #[test]
    fn read_only_root_allows_read_rejects_write() {
        let (_t, ctx) = make_ctx_with_manifest();
        let project_dir = ctx.data_dir.join("project");
        std::fs::create_dir_all(&project_dir).unwrap();
        std::fs::write(project_dir.join("a.md"), "project").unwrap();

        let project_root = cozmio_memory::CapabilityRoot {
            alias: "project".to_string(),
            path: project_dir.display().to_string(),
            read: true,
            write: false,
            source: "test".to_string(),
        };

        let mut manifest = ctx.manifest.clone().unwrap();
        manifest.roots.push(project_root);
        let ctx2 = ToolContext::with_manifest(ctx.data_dir.clone(), manifest);

        let read_result = canonicalize_under_roots(&ctx2, "project/a.md");
        assert!(read_result.is_ok());

        let write_result = canonicalize_under_writable_roots(&ctx2, "project/a.md");
        assert!(write_result.is_err());
        assert_eq!(write_result.unwrap_err().error_kind, "missing_capability");
    }
}
