//! Generic tool adapter for Memory Curator.
//!
//! The curator uses the same physical tool surface as Recall:
//! read / grep / glob / write. This module only adapts serde_json tool-call
//! arguments into the existing agent_query_api pure tool functions.

use std::path::PathBuf;

use serde_json::Value;

use cozmio_tools::grep::{GrepMode, GrepOptions};
use cozmio_tools::{self as tools, ToolContext, ToolError};

const GENERIC_TOOL_NAMES: &[&str] = &["read", "grep", "glob", "write"];

#[derive(Debug, Clone)]
pub struct GenericToolResult {
    pub ok: bool,
    pub body: Value,
    pub error: Option<String>,
}

pub fn generic_tool_specs() -> Vec<Value> {
    cozmio_tools::registry::http_model_specs()
}

pub fn is_generic_tool(name: &str) -> bool {
    GENERIC_TOOL_NAMES.contains(&name)
}

pub fn call(data_dir: PathBuf, tool_name: &str, args: &Value) -> GenericToolResult {
    if !is_generic_tool(tool_name) {
        return GenericToolResult {
            ok: false,
            body: serde_json::json!({
                "ok": false,
                "error": "tool_not_in_whitelist",
                "tool_name": tool_name,
            }),
            error: Some(format!("tool_not_in_whitelist: {tool_name}")),
        };
    }

    let ctx = ToolContext::from_data_dir(data_dir);
    match call_inner(&ctx, tool_name, args) {
        Ok(body) => GenericToolResult {
            ok: true,
            body,
            error: None,
        },
        Err(e) => {
            let error_text = format!("{}: {}", e.error_kind, e.message);
            let body = serde_json::to_value(&e).unwrap_or_else(|_| {
                serde_json::json!({
                    "error_kind": "serialization_failed",
                    "message": error_text,
                })
            });
            GenericToolResult {
                ok: false,
                body,
                error: Some(error_text),
            }
        }
    }
}

fn call_inner(ctx: &ToolContext, tool_name: &str, args: &Value) -> Result<Value, ToolError> {
    match tool_name {
        "read" => {
            let path = required_str(args, "path")?;
            let offset = optional_usize(args, "offset")?;
            let limit = optional_usize(args, "limit")?;
            let result = tools::read::tool_read(ctx, path, offset, limit)?;
            serde_json::to_value(result)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
        }
        "grep" => {
            let pattern = required_str(args, "pattern")?;
            let output_mode = optional_str(args, "output_mode")?.unwrap_or("");
            let options = GrepOptions {
                path: optional_string(args, "path")?,
                glob: optional_string(args, "glob")?,
                output_mode: GrepMode::parse(output_mode)?,
                max_results: optional_usize(args, "max_results")?,
            };
            let result = tools::grep::tool_grep(ctx, pattern, &options)?;
            serde_json::to_value(result)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
        }
        "glob" => {
            let pattern = required_str(args, "pattern")?;
            let result = tools::glob::tool_glob(ctx, pattern)?;
            serde_json::to_value(result)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
        }
        "write" => {
            let path = required_str(args, "path")?;
            let mode = required_str(args, "mode")?;
            let result = match mode {
                "append" => {
                    let content = optional_str(args, "content")?.unwrap_or("");
                    tools::write::tool_append(ctx, path, content)
                }
                "replace" => {
                    let content = optional_str(args, "content")?.unwrap_or("");
                    let expected_hash = optional_str(args, "expected_hash")?.unwrap_or("");
                    tools::write::tool_replace(ctx, path, content, expected_hash)
                }
                "patch" => {
                    let expected_hash = optional_str(args, "expected_hash")?.unwrap_or("");
                    let patch = args.get("patch").ok_or_else(|| {
                        ToolError::new("invalid_argument", "patch mode requires patch object")
                    })?;
                    let start_line = required_usize(patch, "start_line")?;
                    let end_line = required_usize(patch, "end_line")?;
                    let replacement = required_str(patch, "replacement")?;
                    tools::write::tool_patch(
                        ctx,
                        path,
                        expected_hash,
                        start_line,
                        end_line,
                        replacement,
                    )
                }
                other => Err(ToolError::new(
                    "invalid_argument",
                    format!("unknown write mode: {other}"),
                )),
            }?;
            serde_json::to_value(result)
                .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
        }
        _ => unreachable!("generic tool whitelist checked by caller"),
    }
}

fn required_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, ToolError> {
    args.get(key)
        .and_then(|v| v.as_str())
        .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} is required")))
}

fn optional_str<'a>(args: &'a Value, key: &str) -> Result<Option<&'a str>, ToolError> {
    match args.get(key) {
        Some(v) if !v.is_null() => v
            .as_str()
            .map(Some)
            .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} must be a string"))),
        _ => Ok(None),
    }
}

fn optional_string(args: &Value, key: &str) -> Result<Option<String>, ToolError> {
    Ok(optional_str(args, key)?.map(ToString::to_string))
}

fn required_usize(args: &Value, key: &str) -> Result<usize, ToolError> {
    args.get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} is required")))
}

fn optional_usize(args: &Value, key: &str) -> Result<Option<usize>, ToolError> {
    match args.get(key) {
        Some(v) if !v.is_null() => v
            .as_u64()
            .map(|n| Some(n as usize))
            .ok_or_else(|| ToolError::new("invalid_argument", format!("{key} must be an integer"))),
        _ => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generic_tool_specs_are_http_tools_only() {
        let names: Vec<String> = generic_tool_specs()
            .iter()
            .filter_map(|s| s["function"]["name"].as_str().map(ToString::to_string))
            .collect();
        assert_eq!(names, vec!["read", "grep", "glob", "write"]);
    }

    #[test]
    fn rejects_legacy_curator_tools() {
        let tmp = tempfile::tempdir().unwrap();
        let result = call(
            tmp.path().to_path_buf(),
            "write_memory",
            &serde_json::json!({ "path": "memory/USER.md" }),
        );
        assert!(!result.ok);
        assert_eq!(result.body["error"], "tool_not_in_whitelist");
    }

    #[test]
    fn writes_user_memory_through_generic_write() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();

        let result = call(
            data_dir.clone(),
            "write",
            &serde_json::json!({
                "path": "memory/USER.md",
                "mode": "replace",
                "content": "# User\n\nPrefers generic tools.\n",
                "expected_hash": ""
            }),
        );

        assert!(result.ok, "{:?}", result);
        assert!(data_dir.join("memory").join("USER.md").exists());
        assert!(result.body["audit_path"]
            .as_str()
            .unwrap_or("")
            .contains("write_audit"));
    }
}
