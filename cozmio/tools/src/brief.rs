//! `SendUserMessage` (Brief) tool: the agent's primary visible output channel.
//!
//! The model sends messages to the user through this tool. Text outside it is
//! visible in the detail view, but most users won't open that — the answer
//! lives here. Attachments are resolved locally (stat + optional bridge upload)
//! and returned as metadata alongside the message.

use once_cell::sync::Lazy;
use serde::Serialize;
use serde_json::Value;

use super::tool_def::{required_str, ToolDef};
use super::{ToolCapability, ToolContext, ToolError, ToolExecutionKind};
use attachments::{resolve_attachments, validate_attachment_paths};

#[path = "brief/attachments.rs"]
mod attachments;
#[path = "brief/prompt.rs"]
mod prompt;
#[path = "brief/upload.rs"]
mod upload;

/// Output of a successful Brief tool execution.
#[derive(Debug, Serialize)]
pub struct BriefOutput {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<attachments::ResolvedAttachment>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sent_at: Option<String>,
}

/// Core execution logic, separated from the trait impl for testability.
pub fn tool_brief(
    ctx: &ToolContext,
    message: &str,
    attachments: Option<Vec<String>>,
) -> Result<BriefOutput, ToolError> {
    let sent_at = chrono::Utc::now().to_rfc3339();

    if let Some(ref paths) = attachments {
        if !paths.is_empty() {
            validate_attachment_paths(ctx, paths)?;
            let resolved = resolve_attachments(ctx, paths)?;
            return Ok(BriefOutput {
                message: message.to_string(),
                attachments: Some(resolved),
                sent_at: Some(sent_at),
            });
        }
    }

    Ok(BriefOutput {
        message: message.to_string(),
        attachments: None,
        sent_at: Some(sent_at),
    })
}

pub struct BriefTool;

impl ToolDef for BriefTool {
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
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Read
    }

    fn is_concurrency_safe(&self) -> bool {
        true
    }

    fn model_visible(&self) -> bool {
        true
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let message = required_str(args, "message")?;
        // The `attachments` field is an optional array of strings.
        let attachment_paths: Option<Vec<String>> = match args.get("attachments") {
            Some(v) if v.is_array() && !v.as_array().unwrap().is_empty() => {
                let paths: Result<Vec<String>, _> = v
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|item| {
                        item.as_str().map(String::from).ok_or_else(|| {
                            ToolError::new(
                                "invalid_argument",
                                "each attachment must be a string path",
                            )
                        })
                    })
                    .collect();
                Some(paths?)
            }
            _ => None,
        };

        let result = tool_brief(ctx, message, attachment_paths)?;
        serde_json::to_value(result)
            .map_err(|e| ToolError::new("serialization_failed", e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brief_output_no_attachments_serializes_cleanly() {
        let output = BriefOutput {
            message: "Hello, user!".to_string(),
            attachments: None,
            sent_at: Some("2026-06-25T00:00:00Z".to_string()),
        };
        let value = serde_json::to_value(&output).expect("serialization must succeed");
        assert!(value.is_object());
        assert_eq!(value["message"], "Hello, user!");
        assert!(value.get("attachments").is_none() || value["attachments"].is_null());
        assert_eq!(value["sent_at"], "2026-06-25T00:00:00Z");
    }

    #[test]
    fn brief_output_with_attachments_serializes_cleanly() {
        let output = BriefOutput {
            message: "See attached".to_string(),
            attachments: Some(vec![attachments::ResolvedAttachment {
                path: "/tmp/screenshot.png".to_string(),
                size: 1024,
                is_image: true,
                file_uuid: None,
            }]),
            sent_at: Some("2026-06-25T00:00:00Z".to_string()),
        };
        let value = serde_json::to_value(&output).expect("serialization must succeed");
        let atts = value["attachments"]
            .as_array()
            .expect("attachments must be array");
        assert_eq!(atts.len(), 1);
        assert_eq!(atts[0]["path"], "/tmp/screenshot.png");
        assert_eq!(atts[0]["size"], 1024);
        assert_eq!(atts[0]["isImage"], true);
    }

    #[test]
    fn tool_brief_no_attachments_returns_message() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let result = tool_brief(&ctx, "Hello!", None).expect("must succeed");
        assert_eq!(result.message, "Hello!");
        assert!(result.attachments.is_none());
        assert!(result.sent_at.is_some());
    }

    #[test]
    fn tool_brief_empty_attachments_returns_message() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let result = tool_brief(&ctx, "Hello!", Some(vec![])).expect("must succeed");
        assert_eq!(result.message, "Hello!");
        assert!(result.attachments.is_none());
    }

    #[test]
    fn tool_brief_missing_attachment_returns_error() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let result = tool_brief(&ctx, "See this", Some(vec!["nonexistent.txt".to_string()]));
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "not_found");
    }

    #[test]
    fn brief_tool_execute_parses_args() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let tool = BriefTool;
        let args = serde_json::json!({
            "message": "Test message",
            "status": "normal"
        });
        let result = tool.execute(&ctx, &args).expect("must succeed");
        assert_eq!(result["message"], "Test message");
    }

    #[test]
    fn brief_tool_execute_requires_message() {
        let tmp = tempfile::tempdir().unwrap();
        let ctx = ToolContext::new(tmp.path().to_path_buf());
        let tool = BriefTool;
        let args = serde_json::json!({
            "status": "normal"
        });
        let result = tool.execute(&ctx, &args);
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().error_kind, "invalid_argument");
    }
}
