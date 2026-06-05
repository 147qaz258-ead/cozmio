//! `read(path, offset?, limit?)`: cat-`-n` style file reader scoped
//! to `~/.cozmio/{world,memory}/`. Default limit is 2000 lines, max
//! 2000 — same shape as Claude Code's FileReadTool.

use std::fs;

use super::shared::display_path::display_path_for_tool;
use super::shared::path_validation::canonicalize_under_roots;
use super::write::content_hash;
use super::{ToolContext, ToolError};

pub mod handler;
pub mod prompt;

const READ_LIMIT_DEFAULT: usize = 2000;
const READ_LIMIT_MAX: usize = 2000;

/// Pure function: read file bytes, return cat-`-n` formatted output
/// with header noting total lines + served range.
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

    // Hash over full file content (not served slice)
    let hash = content_hash(content.as_bytes());

    let lines: Vec<&str> = content.split('\n').collect();
    let total_lines = lines.len();

    let offset_1based = offset.unwrap_or(1).max(1);
    let limit_clamped = limit.unwrap_or(READ_LIMIT_DEFAULT).min(READ_LIMIT_MAX);

    let display = display_path_for_tool(ctx, &canonical);

    if offset_1based > total_lines {
        let mut out = String::new();
        out.push_str(&format!(
            "<file path=\"{}\" hash=\"{}\" total_lines=\"{}\" served=\"none\" reason=\"offset past end\" />\n",
            display,
            hash,
            total_lines,
        ));
        return Ok(out);
    }

    let start = offset_1based - 1;
    let end = (start + limit_clamped).min(total_lines);

    let mut out = String::new();
    out.push_str(&format!(
        "<file path=\"{}\" hash=\"{}\" total_lines=\"{}\" served=\"{}-{}\" />\n",
        display,
        hash,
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

    #[test]
    fn read_includes_hash_in_header() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("current.md");
        write(&path, "hello\nworld\n");
        let out = tool_read(&ctx, "world/current.md", None, None).unwrap();
        assert!(out.contains("hash="), "header must include hash, got: {}", out);
        // Extract hash value
        let hash_start = out.find("hash=\"").unwrap() + 6;
        let hash_end = out[hash_start..].find('"').unwrap();
        let hash = &out[hash_start..hash_start + hash_end];
        assert!(!hash.is_empty(), "hash must not be empty");
        assert!(hash.len() == 64, "SHA-256 hex must be 64 chars, got {}", hash.len());
    }

    #[test]
    fn read_hash_is_same_for_full_and_partial_read() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("a.md");
        let body: String = (1..=10).map(|i| format!("line{}\n", i)).collect();
        write(&path, &body);

        let full = tool_read(&ctx, "world/a.md", None, None).unwrap();
        let partial = tool_read(&ctx, "world/a.md", Some(3), Some(2)).unwrap();

        let extract_hash = |s: &str| -> String {
            let start = s.find("hash=\"").unwrap() + 6;
            let end = s[start..].find('"').unwrap();
            s[start..start + end].to_string()
        };

        assert_eq!(extract_hash(&full), extract_hash(&partial));
    }

    #[test]
    fn read_hash_changes_after_write() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("memory").join("test.md");
        write(&path, "original");
        let before = tool_read(&ctx, "memory/test.md", None, None).unwrap();

        write(&path, "modified");
        let after = tool_read(&ctx, "memory/test.md", None, None).unwrap();

        let extract_hash = |s: &str| -> String {
            let start = s.find("hash=\"").unwrap() + 6;
            let end = s[start..].find('"').unwrap();
            s[start..start + end].to_string()
        };

        assert_ne!(extract_hash(&before), extract_hash(&after));
    }

    // === RP-3: Display path tests (no absolute path / size exposure) ===

    #[test]
    fn read_header_uses_display_path_not_absolute() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("current.md");
        write(&path, "hello\n");
        let out = tool_read(&ctx, "world/current.md", None, None).unwrap();
        // Must contain alias-based path
        assert!(out.contains("path=\"world/current.md\""), "got: {}", out);
        // Must NOT contain the absolute data_dir
        let data_dir_str = ctx.data_dir.display().to_string();
        assert!(
            !out.contains(&data_dir_str),
            "output must not contain absolute data_dir, got: {}",
            out
        );
    }

    #[test]
    fn read_header_does_not_contain_size() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("current.md");
        write(&path, "hello\nworld\n");
        let out = tool_read(&ctx, "world/current.md", None, None).unwrap();
        assert!(
            !out.contains("size="),
            "header must not contain size= field, got: {}",
            out
        );
    }

    #[test]
    fn read_memory_path_uses_display_alias() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("memory").join("test.md");
        write(&path, "content\n");
        let out = tool_read(&ctx, "memory/test.md", None, None).unwrap();
        assert!(out.contains("path=\"memory/test.md\""), "got: {}", out);
    }

    #[test]
    fn read_none_served_uses_display_path() {
        let (_tmp, ctx) = make_ctx();
        let path = ctx.data_dir.join("world").join("short.md");
        write(&path, "one\n");
        let out = tool_read(&ctx, "world/short.md", Some(100), None).unwrap();
        assert!(out.contains("path=\"world/short.md\""), "got: {}", out);
        assert!(out.contains("served=\"none\""), "got: {}", out);
        // No absolute path leak
        let data_dir_str = ctx.data_dir.display().to_string();
        assert!(!out.contains(&data_dir_str), "got: {}", out);
    }
}
