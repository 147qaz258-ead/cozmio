//! `read(path, offset?, limit?)`: cat-`-n` style file reader scoped
//! to the configured readable Cozmio roots.

use std::fs;

use once_cell::sync::Lazy;
use serde_json::Value;

use super::shared::display_path::display_path_for_tool;
use super::shared::path_validation::canonicalize_under_roots;
use super::tool_def::{optional_usize, required_str};
use super::write::content_hash;
use super::{ToolCapability, ToolContext, ToolDef, ToolError, ToolExecutionKind};

#[path = "read/handler.rs"]
pub mod handler;
#[path = "read/prompt.rs"]
pub mod prompt;

#[derive(serde::Serialize)]
pub struct ReadProvenance {
    pub path: String,
    pub hash: String,
    pub total_lines: usize,
    pub served: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated_remaining: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
}

#[derive(serde::Serialize)]
pub struct ReadResult {
    pub tool: String,
    pub status: String,
    pub provenance: ReadProvenance,
    pub content: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_status: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub next_paths: Vec<String>,
}

const READ_LIMIT_DEFAULT: usize = 2000;
const READ_LIMIT_MAX: usize = 2000;

pub fn tool_read(
    ctx: &ToolContext,
    path: &str,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<ReadResult, ToolError> {
    let canonical = canonicalize_under_roots(ctx, path)?;

    let metadata = fs::metadata(&canonical).map_err(|_| {
        ToolError::file_not_found_with_recovery(ctx, path, &canonical.display().to_string())
    })?;
    if metadata.is_dir() {
        return Err(ToolError::new(
            "is_a_directory",
            format!("{} is a directory; use glob/grep", canonical.display()),
        ));
    }

    let file_content = fs::read_to_string(&canonical).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            ToolError::file_not_found_with_recovery(ctx, path, &canonical.display().to_string())
        }
        std::io::ErrorKind::PermissionDenied => {
            let mut err = ToolError::new("permission_denied", e.to_string());
            err.requested_path = path.to_string();
            err.cwd_or_runtime_root = ctx.data_dir.display().to_string();
            err
        }
        _ => ToolError::new("read_failed", e.to_string()),
    })?;

    let hash = content_hash(file_content.as_bytes());

    let lines: Vec<&str> = file_content.split('\n').collect();
    let total_lines = lines.len();

    let offset_1based = offset.unwrap_or(1).max(1);
    let limit_clamped = limit.unwrap_or(READ_LIMIT_DEFAULT).min(READ_LIMIT_MAX);

    let display = display_path_for_tool(ctx, &canonical);
    let empty_current_hint = empty_current_world_hint(&display, &file_content);

    if offset_1based > total_lines {
        return Ok(ReadResult {
            tool: "read".to_string(),
            status: "ok".to_string(),
            provenance: ReadProvenance {
                path: display,
                hash,
                total_lines,
                served: "none".to_string(),
                reason: Some("offset past end".to_string()),
                truncated_remaining: None,
                hint: empty_current_hint.hint.clone(),
            },
            content: String::new(),
            content_status: empty_current_hint.content_status,
            next_paths: empty_current_hint.next_paths,
        });
    }

    let start = offset_1based - 1;
    let end = (start + limit_clamped).min(total_lines);

    let mut content_out = String::new();
    for (i, line) in lines[start..end].iter().enumerate() {
        let line_no = offset_1based + i;
        content_out.push_str(&format!("{:>6}\t{}\n", line_no, line));
    }

    let mut truncated_remaining = None;
    let mut hint = None;
    if end < total_lines {
        truncated_remaining = Some(total_lines - end);
        hint = Some(format!("call read with offset={} to continue", end + 1));
    }
    if hint.is_none() {
        hint = empty_current_hint.hint.clone();
    }

    Ok(ReadResult {
        tool: "read".to_string(),
        status: "ok".to_string(),
        provenance: ReadProvenance {
            path: display,
            hash,
            total_lines,
            served: format!("{}-{}", offset_1based, end),
            reason: None,
            truncated_remaining,
            hint,
        },
        content: content_out,
        content_status: empty_current_hint.content_status,
        next_paths: empty_current_hint.next_paths,
    })
}

struct EmptyCurrentHint {
    content_status: Option<String>,
    hint: Option<String>,
    next_paths: Vec<String>,
}

fn empty_current_world_hint(display_path: &str, content: &str) -> EmptyCurrentHint {
    let is_current_world = display_path == "world/current.md";
    let is_empty_window =
        content.contains("activity_count: 0") || content.contains("no activities in window");
    if is_current_world && is_empty_window {
        EmptyCurrentHint {
            content_status: Some("empty_current_window".to_string()),
            hint: Some(
                "world/current.md covers only the current sliding window; search world/days or memory/ before answering historical recall questions."
                    .to_string(),
            ),
            next_paths: vec!["world/days/".to_string(), "memory/MEMORY.md".to_string()],
        }
    } else {
        EmptyCurrentHint {
            content_status: None,
            hint: None,
            next_paths: Vec::new(),
        }
    }
}

pub struct ReadTool;

impl ToolDef for ReadTool {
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
        let path = required_str(args, "path")?;
        let offset = optional_usize(args, "offset")?;
        let limit = optional_usize(args, "limit")?;
        let result = tool_read(ctx, path, offset, limit)?;
        serde_json::to_value(result)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn read_result_serializes_as_top_level_json_not_double_encoded() {
        let result = ReadResult {
            tool: "read".to_string(),
            status: "ok".to_string(),
            provenance: ReadProvenance {
                path: "memory/test.md".to_string(),
                hash: "abc123".to_string(),
                total_lines: 10,
                served: "1-10".to_string(),
                reason: None,
                truncated_remaining: None,
                hint: None,
            },
            content: "     1\thello\n".to_string(),
            content_status: None,
            next_paths: Vec::new(),
        };

        let value = serde_json::to_value(&result).expect("serialization must succeed");

        // Top-level keys are the ReadResult fields, not a nested {"output": "..."} wrapper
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
            value.get("provenance").is_some(),
            "top-level 'provenance' key must exist"
        );
        assert!(
            value.get("content").is_some(),
            "top-level 'content' key must exist"
        );

        // Must NOT have an "output" wrapper key
        assert!(
            value.get("output").is_none(),
            "result must not be double-encoded inside an 'output' wrapper"
        );

        // Provenance must be a structured object, not a string
        let prov = value.get("provenance").expect("provenance must exist");
        assert!(
            prov.is_object(),
            "provenance must be a JSON object, not a string"
        );
        assert!(prov.get("path").is_some(), "provenance.path must exist");
        assert!(prov.get("hash").is_some(), "provenance.hash must exist");
    }

    #[test]
    fn read_result_with_truncation_serializes_optional_fields() {
        let result = ReadResult {
            tool: "read".to_string(),
            status: "ok".to_string(),
            provenance: ReadProvenance {
                path: "world/big.txt".to_string(),
                hash: "def456".to_string(),
                total_lines: 5000,
                served: "1-2000".to_string(),
                reason: None,
                truncated_remaining: Some(3000),
                hint: Some("call read with offset=2001 to continue".to_string()),
            },
            content: "...".to_string(),
            content_status: None,
            next_paths: Vec::new(),
        };

        let value = serde_json::to_value(&result).expect("serialization must succeed");
        let prov = value.get("provenance").expect("provenance must exist");
        assert_eq!(prov["truncated_remaining"], 3000);
        assert_eq!(
            prov["hint"].as_str().unwrap(),
            "call read with offset=2001 to continue"
        );
    }

    #[test]
    fn read_result_offset_past_end_serializes_reason() {
        let result = ReadResult {
            tool: "read".to_string(),
            status: "ok".to_string(),
            provenance: ReadProvenance {
                path: "memory/short.txt".to_string(),
                hash: "ghi789".to_string(),
                total_lines: 5,
                served: "none".to_string(),
                reason: Some("offset past end".to_string()),
                truncated_remaining: None,
                hint: None,
            },
            content: String::new(),
            content_status: None,
            next_paths: Vec::new(),
        };

        let value = serde_json::to_value(&result).expect("serialization must succeed");
        let prov = value.get("provenance").expect("provenance must exist");
        assert_eq!(prov["reason"].as_str().unwrap(), "offset past end");
        // Optional fields that are None should be skipped
        assert!(prov.get("truncated_remaining").is_none());
        assert!(prov.get("hint").is_none());
    }

    #[test]
    fn read_world_current_empty_window_adds_recovery_paths() {
        let tmp = tempfile::tempdir().unwrap();
        let world = tmp.path().join("state").join("world");
        std::fs::create_dir_all(&world).unwrap();
        std::fs::write(
            world.join("current.md"),
            "---\nactivity_count: 0\n---\n\n<!-- no activities in window -->\n",
        )
        .unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());

        let result = tool_read(&ctx, "world/current.md", None, None).unwrap();

        assert_eq!(
            result.content_status.as_deref(),
            Some("empty_current_window")
        );
        assert!(result.next_paths.contains(&"world/days/".to_string()));
        assert!(result.provenance.hint.unwrap().contains("sliding window"));
    }
}
