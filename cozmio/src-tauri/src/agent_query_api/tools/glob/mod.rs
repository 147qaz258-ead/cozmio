//! `glob(pattern)`: mtime-descending list of paths. Returns a header
//! tag + zero or more `<rfc3339>\t<path>` lines. Empty result set
//! produces `<glob ... matches="0" />` so the model can detect "no
//! files" without parsing.

use std::path::PathBuf;

use super::shared::path_validation::{
    ensure_under_allowed_roots, expand_tilde_to_data_dir, longest_non_glob_prefix,
};
use super::{ToolContext, ToolError};

pub mod handler;
pub mod prompt;

pub fn tool_glob(ctx: &ToolContext, pattern: &str) -> Result<String, ToolError> {
    if pattern.is_empty() {
        return Err(ToolError::new(
            "invalid_argument",
            "pattern must not be empty",
        ));
    }

    // Expand "~/.cozmio/..." or "~\.cozmio\..." to <data_dir>/... so the
    // glob behavior is consistent with read / grep (which both canonicalize
    // via expand_tilde_to_data_dir → canonicalize_under_roots). Without
    // this, the model paste-following the system prompt's tilde convention
    // causes every glob call to fail with "file_not_found: glob prefix
    // <data_dir>\~\.cozmio\world".
    let expanded = expand_tilde_to_data_dir(ctx, pattern);
    let absolute_pattern: PathBuf = if expanded.is_absolute() {
        expanded
    } else {
        ctx.data_dir.join(expanded)
    };

    let prefix = longest_non_glob_prefix(&absolute_pattern);
    let canonical_prefix = match prefix.canonicalize() {
        Ok(p) => p,
        Err(e) => {
            return Err(ToolError::new(
                "file_not_found",
                format!("glob prefix {}: {}", prefix.display(), e),
            ));
        }
    };
    ensure_under_allowed_roots(ctx, &canonical_prefix)?;

    let mut matches: Vec<(PathBuf, std::time::SystemTime)> = Vec::new();
    let pattern_str = absolute_pattern.to_string_lossy().to_string();
    for entry in glob::glob(&pattern_str)
        .map_err(|e| ToolError::new("invalid_pattern", format!("glob compile: {}", e)))?
    {
        let path = match entry {
            Ok(p) => p,
            Err(_) => continue,
        };
        let canonical = match path.canonicalize() {
            Ok(p) => p,
            Err(_) => continue,
        };
        if ensure_under_allowed_roots(ctx, &canonical).is_err() {
            continue;
        }
        let mtime = canonical
            .metadata()
            .and_then(|m| m.modified())
            .unwrap_or(std::time::UNIX_EPOCH);
        matches.push((canonical, mtime));
    }

    matches.sort_by(|a, b| b.1.cmp(&a.1));

    let mut out = String::new();
    out.push_str(&format!(
        "<glob pattern=\"{}\" matches=\"{}\" />\n",
        pattern,
        matches.len()
    ));
    for (path, mtime) in &matches {
        let dt: chrono::DateTime<chrono::Utc> = (*mtime).into();
        out.push_str(&format!(
            "{}\t{}\n",
            dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
            path.display()
        ));
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn make_ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("world").join("days")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();
        let ctx = ToolContext::new(data_dir);
        (tmp, ctx)
    }

    fn write(p: &Path, body: &str) {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, body).unwrap();
    }

    #[test]
    fn glob_returns_files_sorted_by_mtime_desc() {
        let (_tmp, ctx) = make_ctx();
        let a = ctx.data_dir.join("world").join("days").join("a.md");
        let b = ctx.data_dir.join("world").join("days").join("b.md");
        write(&a, "x");
        std::thread::sleep(std::time::Duration::from_millis(10));
        write(&b, "y");
        let out = tool_glob(&ctx, "world/days/*.md").unwrap();
        let pos_a = out.find("a.md").unwrap();
        let pos_b = out.find("b.md").unwrap();
        assert!(pos_b < pos_a, "expected b.md before a.md, got {}", out);
    }

    #[test]
    fn glob_rejects_pattern_outside_allowed_roots() {
        let (_tmp, ctx) = make_ctx();
        let outside_dir = ctx.data_dir.join("outside");
        std::fs::create_dir_all(&outside_dir).unwrap();
        write(&outside_dir.join("a.md"), "x");
        let err = tool_glob(&ctx, "outside/*.md").unwrap_err();
        assert_eq!(err.error_kind, "path_out_of_allowed_roots");
    }

    #[test]
    fn glob_returns_empty_for_no_match() {
        let (_tmp, ctx) = make_ctx();
        let out = tool_glob(&ctx, "world/days/never-here-*.md").unwrap();
        assert!(out.contains("matches=\"0\""));
    }

    #[test]
    fn glob_empty_pattern_is_rejected() {
        let (_tmp, ctx) = make_ctx();
        assert_eq!(
            tool_glob(&ctx, "").unwrap_err().error_kind,
            "invalid_argument"
        );
    }

    #[test]
    fn glob_expands_tilde_unix_form_to_data_dir() {
        let (_tmp, ctx) = make_ctx();
        let target = ctx
            .data_dir
            .join("world")
            .join("days")
            .join("2026-05-28.md");
        write(&target, "stub");
        let out = tool_glob(&ctx, "~/.cozmio/world/days/*.md").unwrap();
        assert!(out.contains("matches=\"1\""), "got: {}", out);
        assert!(out.contains("2026-05-28.md"), "got: {}", out);
    }

    #[test]
    fn glob_expands_tilde_windows_form_to_data_dir() {
        let (_tmp, ctx) = make_ctx();
        let target = ctx
            .data_dir
            .join("world")
            .join("days")
            .join("2026-05-28.md");
        write(&target, "stub");
        let out = tool_glob(&ctx, "~\\.cozmio\\world\\days\\*.md").unwrap();
        assert!(out.contains("matches=\"1\""), "got: {}", out);
    }
}
