//! Claude-Code-style放权 tools: `read` / `grep` / `glob`.
//!
//! Lets the recall agent (and external HTTP callers) freely traverse
//! the materialized-view tree under `<data_dir>/world/` and the
//! Curator-managed memory tree under `<data_dir>/memory/`. Replaces
//! the four legacy tools (`grep_screen` / `read_screen` /
//! `grep_memory` / `read_memory`) with three smaller, more general
//! ones — but the legacy four stay registered during the transition.
//!
//! Hard rules (the only ones the model can rely on):
//! * Path **must** resolve under one of the two roots
//!   `<data_dir>/world/` or `<data_dir>/memory/` after `..` / symlink
//!   normalization.
//! * No write surface. These tools never mutate anything.
//! * No filtering by content semantics. The reader just hands bytes /
//!   lines / file paths to the model.
//!
//! Output shape mirrors Claude Code's prompt.ts to keep the model
//! ergonomics familiar:
//! * `read` → cat-`-n` style numbered lines, header notes file size
//!   and the served range.
//! * `grep` → modes `content` / `files_with_matches` / `count`,
//!   defaulting to `files_with_matches`.
//! * `glob` → mtime-descending list of paths.

use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

const READ_LIMIT_DEFAULT: usize = 2000;
const READ_LIMIT_MAX: usize = 2000;
const GREP_LIMIT_DEFAULT: usize = 100;
const GREP_LIMIT_MAX: usize = 500;

/// Structured error returned by every tool. JSON-serialized at the HTTP
/// boundary; consumed in-process by tests + future Tauri callers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolError {
    pub error_kind: String,
    pub message: String,
}

impl ToolError {
    fn new(kind: &str, message: impl Into<String>) -> Self {
        Self {
            error_kind: kind.to_string(),
            message: message.into(),
        }
    }
}

/// Per-call configuration injected by the HTTP layer (or tests). The
/// pure functions below take `data_dir` so they have a stable answer
/// for "is this path inside our roots?" without consulting any
/// process-global state.
#[derive(Debug, Clone)]
pub struct ToolContext {
    pub data_dir: PathBuf,
}

impl ToolContext {
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    /// `<data_dir>/world` and `<data_dir>/memory`. We canonicalize
    /// during validation so symlinks pointing outside still get
    /// rejected.
    fn allowed_roots(&self) -> [PathBuf; 2] {
        [self.data_dir.join("world"), self.data_dir.join("memory")]
    }
}

/// `read(path, offset?, limit?)`: cat-`-n` style.
pub fn tool_read(
    ctx: &ToolContext,
    path: &str,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<String, ToolError> {
    let canonical = canonicalize_under_roots(ctx, path)?;

    let metadata = fs::metadata(&canonical)
        .map_err(|e| ToolError::new("file_not_found", format!("metadata: {}", e)))?;
    if metadata.is_dir() {
        return Err(ToolError::new(
            "is_a_directory",
            format!("{} is a directory; use glob/grep", canonical.display()),
        ));
    }

    let content = fs::read_to_string(&canonical).map_err(|e| {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "read_failed",
        };
        ToolError::new(kind, e.to_string())
    })?;

    let lines: Vec<&str> = content.split('\n').collect();
    let total_lines = lines.len();

    let offset_1based = offset.unwrap_or(1).max(1);
    let limit_clamped = limit.unwrap_or(READ_LIMIT_DEFAULT).min(READ_LIMIT_MAX);

    if offset_1based > total_lines {
        let mut out = String::new();
        out.push_str(&format!(
            "<file path=\"{}\" total_lines=\"{}\" served=\"none\" reason=\"offset past end\" />\n",
            canonical.display(),
            total_lines,
        ));
        return Ok(out);
    }

    let start = offset_1based - 1;
    let end = (start + limit_clamped).min(total_lines);

    let mut out = String::new();
    out.push_str(&format!(
        "<file path=\"{}\" total_lines=\"{}\" served=\"{}-{}\" />\n",
        canonical.display(),
        total_lines,
        offset_1based,
        end,
    ));
    for (i, line) in lines[start..end].iter().enumerate() {
        let line_no = offset_1based + i;
        out.push_str(&format!("{:>6}\t{}\n", line_no, line));
    }
    if end < total_lines {
        out.push_str(&format!(
            "<truncated remaining=\"{}\" hint=\"call read with offset={} to continue\" />\n",
            total_lines - end,
            end + 1,
        ));
    }
    Ok(out)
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

/// `grep(pattern, options)`: ripgrep-style scan over the world/memory
/// tree. `path` defaults to `<data_dir>/world` so the most common case
/// (model wants to read the materialized view) is one tool call.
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

    // Default search root: <data_dir>/world.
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
            // Canonicalize so the `starts_with` checks below stay consistent.
            world
                .canonicalize()
                .map_err(|e| ToolError::new("file_not_found", format!("canonicalize: {}", e)))?
        }
    };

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
            // Match the glob against the path relative to search_root,
            // falling back to the absolute path if the relative compute
            // fails (cross-volume, etc.).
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

        let mut file_count = 0usize;
        for (line_no, line) in content.lines().enumerate() {
            if regex.is_match(line) {
                file_count += 1;
                if let GrepMode::Content = options.output_mode {
                    content_lines.push(format!(
                        "{}:{}: {}",
                        path.display(),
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

    let mut out = String::new();
    out.push_str(&format!(
        "<grep pattern=\"{}\" mode=\"{}\" root=\"{}\" />\n",
        pattern,
        match options.output_mode {
            GrepMode::Content => "content",
            GrepMode::FilesWithMatches => "files_with_matches",
            GrepMode::Count => "count",
        },
        search_root.display(),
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
                out.push_str(&p.display().to_string());
                out.push('\n');
            }
        }
        GrepMode::Count => {
            for (p, c) in &counts {
                out.push_str(&format!("{}\t{}\n", p.display(), c));
            }
        }
    }
    if total_emitted >= max_results {
        out.push_str(&format!("<truncated max_results=\"{}\" />\n", max_results));
    }
    Ok(out)
}

/// `glob(pattern)`: mtime-descending list of paths. Returns an empty
/// string when nothing matches; the model is expected to fall back to
/// `grep` or a different `glob`.
pub fn tool_glob(ctx: &ToolContext, pattern: &str) -> Result<String, ToolError> {
    if pattern.is_empty() {
        return Err(ToolError::new(
            "invalid_argument",
            "pattern must not be empty",
        ));
    }

    // We treat the pattern as relative to `<data_dir>` if it doesn't
    // start with one of the roots. Absolute patterns must also resolve
    // inside an allowed root.
    let pattern_path = Path::new(pattern);
    let absolute_pattern: PathBuf = if pattern_path.is_absolute() {
        pattern_path.to_path_buf()
    } else {
        ctx.data_dir.join(pattern)
    };

    // Find the longest non-glob prefix to anchor the safety check.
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
    for entry in glob::glob(&pattern_str).map_err(|e| {
        ToolError::new("invalid_pattern", format!("glob compile: {}", e))
    })? {
        let path = match entry {
            Ok(p) => p,
            Err(_) => continue,
        };
        // After matching, verify each individual path is still inside
        // an allowed root after canonicalization.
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
    out.push_str(&format!("<glob pattern=\"{}\" matches=\"{}\" />\n", pattern, matches.len()));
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

// ---- path validation helpers ----

fn canonicalize_under_roots(ctx: &ToolContext, raw: &str) -> Result<PathBuf, ToolError> {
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

fn canonicalize_dir_under_roots(ctx: &ToolContext, raw: &str) -> Result<PathBuf, ToolError> {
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
/// project's data_dir convention so users can paste paths from spec
/// docs. Anything else is left untouched.
fn expand_tilde_to_data_dir(ctx: &ToolContext, raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/.cozmio/") {
        return ctx.data_dir.join(rest);
    }
    if let Some(rest) = raw.strip_prefix("~\\.cozmio\\") {
        return ctx.data_dir.join(rest);
    }
    PathBuf::from(raw)
}

fn ensure_under_allowed_roots(ctx: &ToolContext, canonical: &Path) -> Result<(), ToolError> {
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

fn longest_non_glob_prefix(p: &Path) -> PathBuf {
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

    // ---- read ----

    #[test]
    fn read_returns_content_with_line_numbers() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("current.md");
        write(&path, "alpha\nbeta\ngamma\n");
        let out = tool_read(&ctx, &path.display().to_string(), None, None).unwrap();
        assert!(out.contains("     1\talpha"));
        assert!(out.contains("     2\tbeta"));
        assert!(out.contains("     3\tgamma"));
    }

    #[test]
    fn read_respects_offset_and_limit() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("a.md");
        let body: String = (1..=10).map(|i| format!("line{}\n", i)).collect();
        write(&path, &body);
        let out = tool_read(&ctx, &path.display().to_string(), Some(3), Some(2)).unwrap();
        assert!(out.contains("     3\tline3"));
        assert!(out.contains("     4\tline4"));
        assert!(!out.contains("line5"));
    }

    #[test]
    fn read_clamps_limit_to_max() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("a.md");
        let body: String = (1..=3000).map(|i| format!("L{}\n", i)).collect();
        write(&path, &body);
        let out = tool_read(&ctx, &path.display().to_string(), None, Some(9999)).unwrap();
        // Only first 2000 lines served.
        assert!(out.contains("     1\tL1"));
        assert!(out.contains("  2000\tL2000"));
        assert!(!out.contains("  2001\tL2001"));
        assert!(out.contains("<truncated remaining=\"1001\""));
    }

    #[test]
    fn read_rejects_path_outside_allowed_roots() {
        let (_tmp, ctx) = make_ctx();
        let outside = ctx.data_dir.join("forbidden.txt");
        write(&outside, "secret");
        let err = tool_read(&ctx, &outside.display().to_string(), None, None).unwrap_err();
        assert_eq!(err.error_kind, "path_out_of_allowed_roots");
    }

    #[test]
    fn read_rejects_dotdot_traversal() {
        let (_tmp, ctx) = make_ctx();
        let p = ctx.data_dir.join("world").join("a.md");
        write(&p, "hi");
        let attack = format!(
            "{}/..{}/..{}/forbidden.txt",
            ctx.data_dir.join("world").display(),
            std::path::MAIN_SEPARATOR,
            std::path::MAIN_SEPARATOR
        );
        let err = tool_read(&ctx, &attack, None, None).unwrap_err();
        // Either the canonicalize fails (file doesn't exist) or it
        // resolves to a path outside the roots — both are acceptable.
        assert!(
            err.error_kind == "path_out_of_allowed_roots"
                || err.error_kind == "file_not_found"
                || err.error_kind == "read_failed",
            "got {:?}",
            err
        );
    }

    #[test]
    fn read_returns_error_for_missing_file() {
        let (_tmp, ctx) = make_ctx();
        let missing = ctx.data_dir.join("world").join("nope.md");
        let err = tool_read(&ctx, &missing.display().to_string(), None, None).unwrap_err();
        assert_eq!(err.error_kind, "file_not_found");
    }

    #[test]
    fn read_expands_tilde_to_data_dir() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("current.md");
        write(&path, "x\ny\n");
        let out = tool_read(&ctx, "~/.cozmio/world/current.md", None, None).unwrap();
        assert!(out.contains("     1\tx"));
    }

    // ---- grep ----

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

    // ---- glob ----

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
        // b is newer, must come first.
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
    fn empty_pattern_is_rejected() {
        let (_tmp, ctx) = make_ctx();
        assert_eq!(
            tool_grep(&ctx, "", &GrepOptions::default()).unwrap_err().error_kind,
            "invalid_argument"
        );
        assert_eq!(
            tool_glob(&ctx, "").unwrap_err().error_kind,
            "invalid_argument"
        );
    }
}
