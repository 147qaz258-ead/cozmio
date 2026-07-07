//! Convert resolved absolute paths to display paths for model-facing output.
//!
//! The model should never see filesystem-level absolute paths. Instead, it
//! sees `alias/rest` (e.g. `world/days/2026-06-06.md`) or `~/.cozmio/rest`
//! as a fallback. Absolute paths are only used in error/diagnostic contexts
//! that are not model-facing.

use std::path::Path;

use super::super::ToolContext;

fn normalize_display_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// Convert a resolved absolute path to a display path for model-facing output.
///
/// Resolution order:
/// 1. If the path is under a known alias root, returns `alias/rest`.
/// 2. If the path is under `data_dir`, returns `~/.cozmio/rest`.
/// 3. Otherwise returns the original absolute path (debug/audit only).
pub fn display_path_for_tool(ctx: &ToolContext, resolved: &Path) -> String {
    // Try each alias root (longest alias first for correct matching)
    let mut aliases = ctx.alias_paths();
    aliases.sort_by(|a, b| b.0.len().cmp(&a.0.len()));

    for (alias, root_path) in &aliases {
        // Canonicalize the root for correct prefix comparison
        if let Ok(canonical_root) = root_path.canonicalize() {
            if let Ok(rel) = resolved.strip_prefix(&canonical_root) {
                let rel_str = normalize_display_path(rel);
                let rel_str = rel_str.trim_start_matches('\\').trim_start_matches('/');
                if rel_str.is_empty() {
                    return alias.clone();
                }
                return format!("{}/{}", alias, rel_str);
            }
        }
    }

    // Fallback: try data_dir-based tilde path
    if let Ok(canonical_data_dir) = ctx.data_dir.canonicalize() {
        if let Ok(rel) = resolved.strip_prefix(&canonical_data_dir) {
            let rel_str = normalize_display_path(rel);
            let rel_str = rel_str.trim_start_matches('\\').trim_start_matches('/');
            if rel_str.is_empty() {
                return "~/.cozmio".to_string();
            }
            return format!("~/.cozmio/{}", rel_str);
        }
    }

    // Last resort: original path (should not appear in model-facing output)
    normalize_display_path(resolved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("state").join("world").join("days")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory").join("rules")).unwrap();
        std::fs::create_dir_all(data_dir.join("workspace")).unwrap();
        let ctx = ToolContext::new(data_dir);
        (tmp, ctx)
    }

    #[test]
    fn display_path_under_world_alias() {
        let (_tmp, ctx) = make_ctx();
        let abs = ctx
            .data_dir
            .join("state")
            .join("world")
            .join("days")
            .join("2026.md");
        std::fs::write(&abs, "x").unwrap();
        let canonical = abs.canonicalize().unwrap();
        let display = display_path_for_tool(&ctx, &canonical);
        assert_eq!(display, "world/days/2026.md");
    }

    #[test]
    fn display_path_under_memory_alias() {
        let (_tmp, ctx) = make_ctx();
        let abs = ctx.data_dir.join("memory").join("rules").join("r.md");
        std::fs::write(&abs, "x").unwrap();
        let canonical = abs.canonicalize().unwrap();
        let display = display_path_for_tool(&ctx, &canonical);
        assert_eq!(display, "memory/rules/r.md");
    }

    #[test]
    fn display_path_under_workspace_alias() {
        let (_tmp, ctx) = make_ctx();
        let abs = ctx.data_dir.join("workspace").join("scratch.md");
        std::fs::write(&abs, "x").unwrap();
        let canonical = abs.canonicalize().unwrap();
        let display = display_path_for_tool(&ctx, &canonical);
        // workspace is NOT a default alias in legacy mode (only world and
        // memory are), so it falls through to the data_dir tilde fallback.
        assert_eq!(display, "~/.cozmio/workspace/scratch.md");
    }

    #[test]
    fn display_path_root_dir_returns_alias_only() {
        let (_tmp, ctx) = make_ctx();
        let abs = ctx.data_dir.join("state").join("world");
        let canonical = abs.canonicalize().unwrap();
        let display = display_path_for_tool(&ctx, &canonical);
        assert_eq!(display, "world");
    }

    #[test]
    fn display_path_outside_aliases_uses_tilde() {
        let (_tmp, ctx) = make_ctx();
        let abs = ctx.data_dir.join("config").join("roots.json");
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, "{}").unwrap();
        let canonical = abs.canonicalize().unwrap();
        let display = display_path_for_tool(&ctx, &canonical);
        assert_eq!(display, "~/.cozmio/config/roots.json");
    }

    #[test]
    fn display_path_does_not_contain_data_dir_prefix() {
        let (_tmp, ctx) = make_ctx();
        let abs = ctx.data_dir.join("state").join("world").join("current.md");
        std::fs::write(&abs, "x").unwrap();
        let canonical = abs.canonicalize().unwrap();
        let display = display_path_for_tool(&ctx, &canonical);
        let data_dir_str = ctx.data_dir.display().to_string();
        assert!(
            !display.contains(&data_dir_str),
            "display path '{}' must not contain data_dir '{}'",
            display,
            data_dir_str
        );
    }
}
