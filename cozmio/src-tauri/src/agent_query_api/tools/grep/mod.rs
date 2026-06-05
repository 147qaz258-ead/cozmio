//! `grep(pattern, options)`: ripgrep-style scan over the world/memory
//! tree. `path` defaults to `<data_dir>/world` so the most common
//! case (model wants the materialized view) is one tool call.

use std::fs;
use std::path::PathBuf;

use super::shared::display_path::display_path_for_tool;
use super::shared::path_validation::canonicalize_dir_under_roots;
use super::{ToolContext, ToolError};

pub mod handler;
pub mod prompt;

const GREP_LIMIT_DEFAULT: usize = 100;
const GREP_LIMIT_MAX: usize = 500;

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
) -> Result<String, ToolError> {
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
            let world = ctx.data_dir.join("world");
            if !world.exists() {
                return Err(ToolError::new(
                    "file_not_found",
                    format!("default search root {} does not exist", world.display()),
                ));
            }
            world
                .canonicalize()
                .map_err(|e| ToolError::new("file_not_found", format!("canonicalize: {}", e)))?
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
    let mut files_with_matches: Vec<PathBuf> = Vec::new();
    let mut counts: Vec<(PathBuf, usize)> = Vec::new();
    let mut total_emitted = 0usize;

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
            Err(_) => continue, // skip binary / unreadable files silently
        };

        let file_display = display_path_for_tool(ctx, path);

        let mut file_count = 0usize;
        for (line_no, line) in content.lines().enumerate() {
            if regex.is_match(line) {
                file_count += 1;
                if let GrepMode::Content = options.output_mode {
                    content_lines.push(format!(
                        "{}:{}: {}",
                        file_display,
                        line_no + 1,
                        line
                    ));
                    total_emitted += 1;
                    if total_emitted >= max_results {
                        break 'outer;
                    }
                }
            }
        }

        if file_count > 0 {
            match options.output_mode {
                GrepMode::FilesWithMatches => {
                    files_with_matches.push(path.to_path_buf());
                    total_emitted += 1;
                    if total_emitted >= max_results {
                        break 'outer;
                    }
                }
                GrepMode::Count => {
                    counts.push((path.to_path_buf(), file_count));
                    total_emitted += 1;
                    if total_emitted >= max_results {
                        break 'outer;
                    }
                }
                GrepMode::Content => {}
            }
        }
    }

    let has_matches = total_emitted > 0;
    let status = if has_matches { "ok" } else { "no_matches" };

    let mut out = String::new();
    out.push_str(&format!(
        "<grep pattern=\"{}\" mode=\"{}\" searched_path=\"{}\" status=\"{}\" />\n",
        pattern,
        match options.output_mode {
            GrepMode::Content => "content",
            GrepMode::FilesWithMatches => "files_with_matches",
            GrepMode::Count => "count",
        },
        search_root_display,
        status,
    ));
    match options.output_mode {
        GrepMode::Content => {
            for line in &content_lines {
                out.push_str(line);
                out.push('\n');
            }
        }
        GrepMode::FilesWithMatches => {
            for p in &files_with_matches {
                let display = display_path_for_tool(ctx, p);
                out.push_str(&display);
                out.push('\n');
            }
        }
        GrepMode::Count => {
            for (p, c) in &counts {
                let display = display_path_for_tool(ctx, p);
                out.push_str(&format!("{}\t{}\n", display, c));
            }
        }
    }
    if total_emitted >= max_results {
        out.push_str(&format!("<truncated max_results=\"{}\" />\n", max_results));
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
        write(&ctx.data_dir.join("world").join("a.md"), "needle on line\n");
        write(&ctx.data_dir.join("world").join("b.md"), "haystack only\n");
        let out = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(out.contains("a.md"));
        assert!(!out.contains("b.md"));
    }

    #[test]
    fn grep_respects_glob_filter() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("days").join("d.md"), "needle\n");
        write(&ctx.data_dir.join("world").join("notes.txt"), "needle\n");
        let opts = GrepOptions {
            glob: Some("days/*.md".into()),
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(out.contains("d.md"));
        assert!(!out.contains("notes.txt"));
    }

    #[test]
    fn grep_supports_count_mode() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("world").join("a.md"),
            "needle\nnope\nneedle\n",
        );
        let opts = GrepOptions {
            output_mode: GrepMode::Count,
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(out.contains("\t2"));
    }

    #[test]
    fn grep_content_mode_returns_lines() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("world").join("a.md"),
            "first\nneedle here\nlast\n",
        );
        let opts = GrepOptions {
            output_mode: GrepMode::Content,
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(out.contains(":2: needle here"));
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
    fn grep_max_results_works() {
        let (_tmp, ctx) = make_ctx();
        for i in 0..10 {
            write(
                &ctx.data_dir.join("world").join(format!("f{}.md", i)),
                "needle\n",
            );
        }
        let opts = GrepOptions {
            max_results: Some(3),
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(out.contains("<truncated"));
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

    // === RP-3: Display path and status tests ===

    #[test]
    fn grep_header_uses_searched_path_not_root() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("a.md"), "needle\n");
        let out = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(
            out.contains("searched_path=\"world\""),
            "header must use searched_path with display path, got: {}",
            out
        );
        assert!(
            !out.contains("root="),
            "header must not use root= field, got: {}",
            out
        );
    }

    #[test]
    fn grep_header_has_status_ok_when_matches_found() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("a.md"), "needle\n");
        let out = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(
            out.contains("status=\"ok\""),
            "header must have status=\"ok\" when matches found, got: {}",
            out
        );
    }

    #[test]
    fn grep_header_has_status_no_matches_when_empty() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("a.md"), "haystack\n");
        let out = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(
            out.contains("status=\"no_matches\""),
            "header must have status=\"no_matches\" when no matches, got: {}",
            out
        );
    }

    #[test]
    fn grep_output_does_not_contain_absolute_paths() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("a.md"), "needle\n");
        let opts = GrepOptions {
            output_mode: GrepMode::Content,
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        let data_dir_str = ctx.data_dir.display().to_string();
        assert!(
            !out.contains(&data_dir_str),
            "output must not contain absolute data_dir, got: {}",
            out
        );
    }

    #[test]
    fn grep_files_with_matches_uses_display_path() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("a.md"), "needle\n");
        let out = tool_grep(&ctx, "needle", &GrepOptions::default()).unwrap();
        assert!(
            out.contains("world/a.md"),
            "files_with_matches output must use display path, got: {}",
            out
        );
    }

    #[test]
    fn grep_count_mode_uses_display_path() {
        let (_tmp, ctx) = make_ctx();
        write(&ctx.data_dir.join("world").join("a.md"), "needle\nneedle\n");
        let opts = GrepOptions {
            output_mode: GrepMode::Count,
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(
            out.contains("world/a.md\t"),
            "count output must use display path, got: {}",
            out
        );
    }

    #[test]
    fn grep_content_mode_uses_display_path_in_lines() {
        let (_tmp, ctx) = make_ctx();
        write(
            &ctx.data_dir.join("world").join("a.md"),
            "first\nneedle here\n",
        );
        let opts = GrepOptions {
            output_mode: GrepMode::Content,
            ..GrepOptions::default()
        };
        let out = tool_grep(&ctx, "needle", &opts).unwrap();
        assert!(
            out.contains("world/a.md:2: needle here"),
            "content lines must use display path, got: {}",
            out
        );
    }
}
