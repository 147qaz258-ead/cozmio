//! `glob(pattern)`: mtime-descending list of display paths. Returns a
//! structured `GlobResult` with a 200-result limit to avoid blowing
//! the 8KB context window.

use std::path::PathBuf;

use once_cell::sync::Lazy;
use serde_json::Value;

use super::shared::display_path::display_path_for_tool;
use super::shared::path_validation::{
    ensure_under_allowed_roots, expand_tilde_to_data_dir, longest_non_glob_prefix,
};
use super::tool_def::required_str;
use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "glob/handler.rs"]
pub mod handler;
#[path = "glob/prompt.rs"]
pub mod prompt;

/// Default maximum number of file paths returned by glob.
const GLOB_LIMIT_DEFAULT: usize = 200;

#[derive(serde::Serialize, Debug, Clone)]
pub struct GlobResult {
    pub tool: String,
    pub pattern: String,
    pub matches: usize,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination: Option<String>,
}

pub fn tool_glob(ctx: &ToolContext, pattern: &str) -> Result<GlobResult, ToolError> {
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
        Err(_) => {
            return Err(ToolError::file_not_found_with_recovery(
                ctx,
                pattern,
                &prefix.display().to_string(),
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

    // Sort by mtime descending (newest first). Mtime is internal only.
    matches.sort_by(|a, b| b.1.cmp(&a.1));

    let total = matches.len();
    let truncated = total > GLOB_LIMIT_DEFAULT;
    let display_paths: Vec<String> = matches
        .iter()
        .take(GLOB_LIMIT_DEFAULT)
        .map(|(path, _mtime)| display_path_for_tool(ctx, path))
        .collect();

    let pagination = if truncated {
        let remaining = total - GLOB_LIMIT_DEFAULT;
        Some(format!("{} more files, narrow your pattern", remaining))
    } else {
        None
    };

    Ok(GlobResult {
        tool: "glob".to_string(),
        pattern: pattern.to_string(),
        matches: total,
        files: display_paths,
        truncated: if truncated { Some(true) } else { None },
        pagination,
    })
}

pub struct GlobTool;

impl ToolDef for GlobTool {
    fn name(&self) -> &'static str {
        prompt::NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::Http
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let pattern = required_str(args, "pattern")?;
        let result = tool_glob(ctx, pattern)?;
        serde_json::to_value(result)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn make_ctx() -> (tempfile::TempDir, ToolContext) {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("state").join("world").join("days")).unwrap();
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
        let a = ctx
            .data_dir
            .join("state")
            .join("world")
            .join("days")
            .join("a.md");
        let b = ctx
            .data_dir
            .join("state")
            .join("world")
            .join("days")
            .join("b.md");
        write(&a, "x");
        std::thread::sleep(std::time::Duration::from_millis(10));
        write(&b, "y");
        let result = tool_glob(&ctx, "world/days/*.md").unwrap();
        assert_eq!(result.files.len(), 2);
        // b.md was written last, should appear first
        assert!(
            result.files[0].contains("b.md"),
            "expected b.md first, got {:?}",
            result.files
        );
        assert!(
            result.files[1].contains("a.md"),
            "expected a.md second, got {:?}",
            result.files
        );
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
        let result = tool_glob(&ctx, "world/days/never-here-*.md").unwrap();
        assert_eq!(result.matches, 0);
        assert!(result.files.is_empty());
        assert!(result.truncated.is_none());
        assert!(result.pagination.is_none());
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
            .join("state")
            .join("world")
            .join("days")
            .join("2026-05-28.md");
        write(&target, "stub");
        let result = tool_glob(&ctx, "~/.cozmio/state/world/days/*.md").unwrap();
        assert_eq!(result.matches, 1);
        assert!(
            result.files[0].contains("2026-05-28.md"),
            "got: {:?}",
            result.files
        );
    }

    #[test]
    fn glob_expands_tilde_windows_form_to_data_dir() {
        let (_tmp, ctx) = make_ctx();
        let target = ctx
            .data_dir
            .join("state")
            .join("world")
            .join("days")
            .join("2026-05-28.md");
        write(&target, "stub");
        let result = tool_glob(&ctx, "~\\.cozmio\\state\\world\\days\\*.md").unwrap();
        assert_eq!(result.matches, 1);
    }

    #[test]
    fn glob_output_uses_display_path_not_absolute() {
        let (_tmp, ctx) = make_ctx();
        let target = ctx
            .data_dir
            .join("state")
            .join("world")
            .join("days")
            .join("a.md");
        write(&target, "x");
        let result = tool_glob(&ctx, "world/days/*.md").unwrap();
        // Must contain alias-based path
        assert!(
            result.files[0].contains("world/days/a.md"),
            "must use display path, got: {:?}",
            result.files
        );
        // Must NOT contain absolute data_dir
        let data_dir_str = ctx.data_dir.display().to_string();
        assert!(
            !result.files[0].contains(&data_dir_str),
            "must not contain absolute data_dir, got: {:?}",
            result.files
        );
    }

    #[test]
    fn glob_result_serializes_as_top_level_json_not_double_encoded() {
        let (_tmp, ctx) = make_ctx();
        let target = ctx
            .data_dir
            .join("state")
            .join("world")
            .join("days")
            .join("a.md");
        write(&target, "x");
        let result = tool_glob(&ctx, "world/days/*.md").unwrap();
        let value = serde_json::to_value(&result).unwrap();
        // Must be a top-level object with "tool", "pattern", "matches", "files" keys
        assert!(value.is_object(), "result must serialize to a JSON object");
        let obj = value.as_object().unwrap();
        assert!(obj.contains_key("tool"), "must contain 'tool' key");
        assert!(obj.contains_key("pattern"), "must contain 'pattern' key");
        assert!(obj.contains_key("matches"), "must contain 'matches' key");
        assert!(obj.contains_key("files"), "must contain 'files' key");
        // Must NOT contain "output" key (that would be double-encoding)
        assert!(
            !obj.contains_key("output"),
            "must not contain 'output' key (double-encoding)"
        );
        // truncated and pagination should be absent when not truncated
        assert!(
            !obj.contains_key("truncated"),
            "truncated should be absent when not truncated"
        );
        assert!(
            !obj.contains_key("pagination"),
            "pagination should be absent when not truncated"
        );
    }

    #[test]
    fn glob_truncates_at_200_results() {
        let (_tmp, ctx) = make_ctx();
        let days_dir = ctx.data_dir.join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        // Create 205 files to exceed the limit
        for i in 0..205 {
            write(&days_dir.join(format!("file_{:03}.md", i)), "x");
        }
        let result = tool_glob(&ctx, "world/days/*.md").unwrap();
        assert_eq!(result.matches, 205, "matches should report total count");
        assert_eq!(
            result.files.len(),
            GLOB_LIMIT_DEFAULT,
            "files should be capped at 200"
        );
        assert_eq!(result.truncated, Some(true));
        assert!(result.pagination.is_some());
        let pagination = result.pagination.unwrap();
        assert!(
            pagination.contains("5 more files"),
            "pagination should say '5 more files', got: {}",
            pagination
        );
    }

    #[test]
    fn glob_truncated_result_serializes_with_pagination() {
        let (_tmp, ctx) = make_ctx();
        let days_dir = ctx.data_dir.join("state").join("world").join("days");
        std::fs::create_dir_all(&days_dir).unwrap();
        for i in 0..205 {
            write(&days_dir.join(format!("file_{:03}.md", i)), "x");
        }
        let result = tool_glob(&ctx, "world/days/*.md").unwrap();
        let value = serde_json::to_value(&result).unwrap();
        let obj = value.as_object().unwrap();
        assert!(
            obj.contains_key("truncated"),
            "truncated must be present when truncated"
        );
        assert!(
            obj.contains_key("pagination"),
            "pagination must be present when truncated"
        );
        assert_eq!(obj["truncated"], true);
    }

    #[test]
    fn glob_memory_path_uses_display_alias() {
        let (_tmp, ctx) = make_ctx();
        let target = ctx.data_dir.join("memory").join("test.md");
        write(&target, "x");
        let result = tool_glob(&ctx, "memory/*.md").unwrap();
        assert!(
            result.files[0].contains("memory/test.md"),
            "memory paths must use display alias, got: {:?}",
            result.files
        );
    }
}
