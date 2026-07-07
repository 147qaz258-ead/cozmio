//! `grep(pattern, options)`: ripgrep-style scan over the world/memory
//! tree. `path` defaults to `<data_dir>/world` so the most common
//! case (model wants the materialized view) is one tool call.

use std::fs;

use once_cell::sync::Lazy;
use serde_json::Value;

use super::shared::display_path::display_path_for_tool;
use super::shared::path_validation::canonicalize_dir_under_roots;
use super::tool_def::{optional_str, optional_string, optional_usize, required_str};
use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "grep/handler.rs"]
pub mod handler;
#[path = "grep/prompt.rs"]
pub mod prompt;

const GREP_LIMIT_DEFAULT: usize = 100;
const GREP_LIMIT_MAX: usize = 500;
const GREP_CONTENT_LIMIT: usize = 50;

/// Structured return value for the grep tool.
///
/// A single call always returns all three dimensions (content, files, counts)
/// regardless of which `GrepMode` was used internally to control processing.
#[derive(serde::Serialize, Debug, Clone)]
pub struct GrepResult {
    pub tool: String,
    pub status: String,
    pub pattern: String,
    pub path: String,
    pub matches: usize,
    pub files_matched: usize,
    pub content: Vec<String>,
    pub files: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pagination: Option<String>,
    pub binary_files_skipped: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum GrepMode {
    Content,
    FilesWithMatches,
    Count,
}

impl GrepMode {
    pub fn parse(s: &str) -> Result<Self, ToolError> {
        match s {
            "content" => Ok(GrepMode::Content),
            "files_with_matches" | "" => Ok(GrepMode::FilesWithMatches),
            "count" => Ok(GrepMode::Count),
            other => Err(ToolError::new(
                "invalid_argument",
                format!(
                    "output_mode '{}' is not one of: content / files_with_matches / count",
                    other
                ),
            )),
        }
    }
}

#[derive(Debug, Clone)]
pub struct GrepOptions {
    pub path: Option<String>,
    pub glob: Option<String>,
    pub output_mode: GrepMode,
    pub max_results: Option<usize>,
}

impl Default for GrepOptions {
    fn default() -> Self {
        Self {
            path: None,
            glob: None,
            output_mode: GrepMode::FilesWithMatches,
            max_results: None,
        }
    }
}

pub fn tool_grep(
    ctx: &ToolContext,
    pattern: &str,
    options: &GrepOptions,
) -> Result<GrepResult, ToolError> {
    if pattern.is_empty() {
        return Err(ToolError::new(
            "invalid_argument",
            "pattern must not be empty",
        ));
    }

    let regex = regex::Regex::new(pattern)
        .map_err(|e| ToolError::new("invalid_pattern", format!("regex: {}", e)))?;

    let search_root = match options.path.as_deref() {
        Some(p) => canonicalize_dir_under_roots(ctx, p)?,
        None => {
            let world = ctx.data_dir.join("state").join("world");
            if !world.exists() {
                return Err(ToolError::file_not_found_with_recovery(
                    ctx,
                    "world",
                    &world.display().to_string(),
                ));
            }
            world.canonicalize().map_err(|_| {
                ToolError::file_not_found_with_recovery(ctx, "world", &world.display().to_string())
            })?
        }
    };

    let search_root_display = display_path_for_tool(ctx, &search_root);

    let max_results = options
        .max_results
        .unwrap_or(GREP_LIMIT_DEFAULT)
        .min(GREP_LIMIT_MAX);

    let glob_matcher = match options.glob.as_deref() {
        Some(g) => Some(
            glob::Pattern::new(g)
                .map_err(|e| ToolError::new("invalid_argument", format!("glob: {}", e)))?,
        ),
        None => None,
    };

    let mut content_lines: Vec<String> = Vec::new();
    let mut files_with_matches: Vec<String> = Vec::new();
    let mut total_matches: usize = 0;
    let mut binary_files_skipped: usize = 0;
    let mut truncated = false;

    'outer: for entry in walkdir::WalkDir::new(&search_root)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        if let Some(g) = &glob_matcher {
            let rel = path.strip_prefix(&search_root).unwrap_or(path);
            let rel_str = rel.to_string_lossy();
            if !g.matches(&rel_str) {
                continue;
            }
        }

        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(_) => {
                binary_files_skipped += 1;
                continue;
            }
        };

        let file_display = display_path_for_tool(ctx, path);

        let mut file_count = 0usize;
        for (line_no, line) in content.lines().enumerate() {
            if regex.is_match(line) {
                file_count += 1;
                total_matches += 1;
                if content_lines.len() < GREP_CONTENT_LIMIT {
                    content_lines.push(format!("{}:{}: {}", file_display, line_no + 1, line));
                } else if !truncated {
                    truncated = true;
                }
                // Early exit on total results limit
                if total_matches >= max_results {
                    break 'outer;
                }
            }
        }

        if file_count > 0 {
            files_with_matches.push(file_display);
            if files_with_matches.len() >= max_results {
                break 'outer;
            }
        }
    }

    let status = if total_matches > 0 {
        "ok"
    } else {
        "no_matches"
    };

    let pagination = if truncated {
        Some(format!(
            "{} more results, narrow your pattern or use offset",
            total_matches.saturating_sub(GREP_CONTENT_LIMIT)
        ))
    } else {
        None
    };

    Ok(GrepResult {
        tool: "grep".to_string(),
        status: status.to_string(),
        pattern: pattern.to_string(),
        path: search_root_display,
        matches: total_matches,
        files_matched: files_with_matches.len(),
        content: content_lines,
        files: files_with_matches,
        truncated: if truncated { Some(true) } else { None },
        pagination,
        binary_files_skipped,
    })
}

pub struct GrepTool;

impl ToolDef for GrepTool {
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
        let output_mode = optional_str(args, "output_mode")?.unwrap_or("");
        let options = GrepOptions {
            path: optional_string(args, "path")?,
            glob: optional_string(args, "glob")?,
            output_mode: GrepMode::parse(output_mode)?,
            max_results: optional_usize(args, "max_results")?,
        };
        let result = tool_grep(ctx, pattern, &options)?;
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
        std::fs::create_dir_all(data_dir.join("memory").join("rules")).unwrap();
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
    fn grep_finds_pattern_with_default_output_mode() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle on line\n",
        );
        write(
            &ctx.data_dir.join("state").join("world").join("b.md"),
            "haystack only\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert_eq!(result.status, "ok");
        assert_eq!(result.matches, 1);
        assert_eq!(result.files_matched, 1);
        assert!(result.files.iter().any(|f| f.contains("a.md")));
        assert!(!result.files.iter().any(|f| f.contains("b.md")));
    }

    #[test]
    fn grep_respects_glob_filter() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir
                .join("state")
                .join("world")
                .join("days")
                .join("d.md"),
            "needle\n",
        );
        write(
            &ctx.data_dir.join("state").join("world").join("notes.txt"),
            "needle\n",
        );
        let opts = GrepOptions {
            glob: Some("days/*.md".into()),
            ..GrepOptions::default()
        };
        let result = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(result.files.iter().any(|f| f.contains("d.md")));
        assert!(!result.files.iter().any(|f| f.contains("notes.txt")));
    }

    #[test]
    fn grep_returns_matches_count() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle\nnope\nneedle\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert_eq!(result.matches, 2);
        assert_eq!(result.files_matched, 1);
    }

    #[test]
    fn grep_content_mode_returns_lines() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "first\nneedle here\nlast\n",
        );
        let opts = GrepOptions {
            output_mode: GrepMode::Content,
            ..GrepOptions::default()
        };
        let result = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(result.content.iter().any(|l| l.contains(":2: needle here")));
    }

    #[test]
    fn grep_rejects_path_outside_allowed_roots() {
        let (_tmp, ctx) = make_ctx();
        let outside = ctx.data_dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        write(&outside.join("a.md"), "x");
        let opts = GrepOptions {
            path: Some(outside.display().to_string()),
            ..GrepOptions::default()
        };
        let err = tool_grep(&ctx, "x", &opts).unwrap_err();
        assert_eq!(err.error_kind, "path_out_of_allowed_roots");
    }

    #[test]
    fn grep_max_results_truncates_early() {
        let (_tmp, ctx) = make_ctx();
        for i in 0..10 {
            write(
                &ctx.data_dir
                    .join("state")
                    .join("world")
                    .join(format!("f{}.md", i)),
                "needle\n",
            );
        }
        let opts = GrepOptions {
            max_results: Some(3),
            ..GrepOptions::default()
        };
        let result = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(
            result.matches <= 3,
            "matches should be capped by max_results"
        );
    }

    #[test]
    fn grep_empty_pattern_is_rejected() {
        let (_tmp, ctx) = make_ctx();
        assert_eq!(
            tool_grep(&ctx, "", &GrepOptions::default())
                .unwrap_err()
                .error_kind,
            "invalid_argument"
        );
    }

    #[test]
    fn grep_path_field_uses_display_path() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(
            result.path.contains("world"),
            "path field must use display path, got: {}",
            result.path
        );
    }

    #[test]
    fn grep_status_ok_when_matches_found() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert_eq!(result.status, "ok");
    }

    #[test]
    fn grep_status_no_matches_when_empty() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "haystack\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert_eq!(result.status, "no_matches");
        assert_eq!(result.matches, 0);
        assert_eq!(result.files_matched, 0);
        assert!(result.content.is_empty());
        assert!(result.files.is_empty());
    }

    #[test]
    fn grep_output_does_not_contain_absolute_paths() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle\n",
        );
        let opts = GrepOptions {
            output_mode: GrepMode::Content,
            ..GrepOptions::default()
        };
        let result = tool_grep(&ctx, "needle", &opts).unwrap();
        let data_dir_str = ctx.data_dir.display().to_string();
        assert!(
            !result.content.iter().any(|l| l.contains(&data_dir_str)),
            "content must not contain absolute data_dir"
        );
        assert!(
            !result.files.iter().any(|f| f.contains(&data_dir_str)),
            "files must not contain absolute data_dir"
        );
        assert!(
            !result.path.contains(&data_dir_str),
            "path field must not contain absolute data_dir, got: {}",
            result.path
        );
    }

    #[test]
    fn grep_files_with_matches_uses_display_path() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(
            result.files.iter().any(|f| f.contains("world/a.md")),
            "files must use display path, got: {:?}",
            result.files
        );
    }

    #[test]
    fn grep_content_uses_display_path_in_lines() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "first\nneedle here\n",
        );
        let opts = GrepOptions {
            output_mode: GrepMode::Content,
            ..GrepOptions::default()
        };
        let result = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(
            result
                .content
                .iter()
                .any(|l| l.contains("world/a.md:2: needle here")),
            "content lines must use display path, got: {:?}",
            result.content
        );
    }

    #[test]
    fn grep_binary_files_skipped_counted() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle\n",
        );
        // Write a binary file (contains null bytes)
        let binary_path = ctx.data_dir.join("state").join("world").join("binary.dat");
        std::fs::write(&binary_path, b"needle\x00\x01\x02").unwrap();
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert_eq!(result.binary_files_skipped, 1);
        assert_eq!(result.files_matched, 1);
    }

    #[test]
    fn grep_content_truncated_when_exceeds_limit() {
        let (_tmp, ctx) = make_ctx();
        // Write a file with more than GREP_CONTENT_LIMIT matching lines
        let mut body = String::new();
        for i in 0..60 {
            body.push_str(&format!("needle line {}\n", i));
        }
        write(
            &ctx.data_dir.join("state").join("world").join("big.md"),
            &body,
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert_eq!(result.content.len(), GREP_CONTENT_LIMIT);
        assert_eq!(result.truncated, Some(true));
        assert!(result.pagination.is_some());
        assert_eq!(result.matches, 60);
    }

    #[test]
    fn grep_result_serializes_as_top_level_json_not_double_encoded() {
        let result = GrepResult {
            tool: "grep".to_string(),
            status: "ok".to_string(),
            pattern: "needle".to_string(),
            path: "world/test.md".to_string(),
            matches: 2,
            files_matched: 1,
            content: vec!["world/test.md:1: needle".to_string()],
            files: vec!["world/test.md".to_string()],
            truncated: None,
            pagination: None,
            binary_files_skipped: 0,
        };

        let value = serde_json::to_value(&result).expect("serialization must succeed");

        // Top-level keys are the GrepResult fields, not a nested {"output": "..."} wrapper
        assert!(value.is_object(), "serialized value must be a JSON object");
        assert!(
            value.get("tool").is_some(),
            "top-level 'tool' key must exist"
        );
        assert!(
            value.get("status").is_some(),
            "top-level 'status' key must exist"
        );
        assert!(
            value.get("pattern").is_some(),
            "top-level 'pattern' key must exist"
        );
        assert!(
            value.get("path").is_some(),
            "top-level 'path' key must exist"
        );
        assert!(
            value.get("matches").is_some(),
            "top-level 'matches' key must exist"
        );
        assert!(
            value.get("files_matched").is_some(),
            "top-level 'files_matched' key must exist"
        );
        assert!(
            value.get("content").is_some(),
            "top-level 'content' key must exist"
        );
        assert!(
            value.get("files").is_some(),
            "top-level 'files' key must exist"
        );
        assert!(
            value.get("binary_files_skipped").is_some(),
            "top-level 'binary_files_skipped' key must exist"
        );
        // Must NOT have an "output" wrapper key
        assert!(
            value.get("output").is_none(),
            "must not have 'output' wrapper key (double-encoding)"
        );
        // Optional fields should be absent when None
        assert!(
            value.get("truncated").is_none(),
            "truncated should be absent when None"
        );
        assert!(
            value.get("pagination").is_none(),
            "pagination should be absent when None"
        );
    }

    #[test]
    fn grep_result_with_truncation_serializes_optional_fields() {
        let result = GrepResult {
            tool: "grep".to_string(),
            status: "ok".to_string(),
            pattern: "needle".to_string(),
            path: "world/big.txt".to_string(),
            matches: 100,
            files_matched: 5,
            content: vec!["world/big.txt:1: needle".to_string(); GREP_CONTENT_LIMIT],
            files: vec!["world/big.txt".to_string()],
            truncated: Some(true),
            pagination: Some("50 more results, narrow your pattern or use offset".to_string()),
            binary_files_skipped: 2,
        };

        let value = serde_json::to_value(&result).expect("serialization must succeed");
        assert_eq!(value.get("truncated").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            value.get("pagination").and_then(|v| v.as_str()),
            Some("50 more results, narrow your pattern or use offset")
        );
        assert_eq!(
            value.get("binary_files_skipped").and_then(|v| v.as_u64()),
            Some(2)
        );
    }

    #[test]
    fn grep_single_call_returns_all_three_dimensions() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("state").join("world").join("a.md"),
            "needle line 1\nnope\nneedle line 2\n",
        );
        write(
            &ctx.data_dir.join("state").join("world").join("b.md"),
            "needle line 3\n",
        );
        let result = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        // All three dimensions present regardless of GrepMode
        assert!(!result.content.is_empty(), "content must be populated");
        assert!(!result.files.is_empty(), "files must be populated");
        assert_eq!(result.matches, 3, "matches count must be total");
        assert_eq!(
            result.files_matched, 2,
            "files_matched must count distinct files"
        );
    }
}
