//! `SendMessage` tool: send a message to a teammate agent.
//!
//! Delivers messages through the `MailboxSender` bridge trait injected
//! into `ToolUseContext`. If no mailbox runtime is available, returns
//! a descriptive error so the caller knows the infrastructure is missing.

use serde_json::Value;

use super::constants::SEND_MESSAGE_TOOL_NAME;
use super::prompt;
use crate::tool_def::{ToolCapability, ToolDef, ToolExecutionKind};
use crate::{ToolContext, ToolError};

pub struct SendMessageTool;

impl ToolDef for SendMessageTool {
    fn name(&self) -> &'static str {
        SEND_MESSAGE_TOOL_NAME
    }

    fn description(&self) -> &'static str {
        prompt::DESCRIPTION
    }

    fn spec(&self) -> &'static once_cell::sync::Lazy<Value> {
        &prompt::SPEC
    }

    fn execution(&self) -> ToolExecutionKind {
        ToolExecutionKind::InProcess
    }

    fn capability(&self) -> ToolCapability {
        ToolCapability::Agent
    }

    fn model_visible(&self) -> bool {
        false
    }

    fn is_concurrency_safe(&self) -> bool {
        false
    }

    fn execute(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let to = args
            .get("to")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "to is required"))?;

        if to.is_empty() {
            return Err(ToolError::new("invalid_argument", "to must not be empty"));
        }

        let message = args
            .get("message")
            .and_then(|v| v.as_str())
            .ok_or_else(|| ToolError::new("invalid_argument", "message is required"))?;

        if message.is_empty() {
            return Err(ToolError::new(
                "invalid_argument",
                "message must not be empty",
            ));
        }

        // Deliver through the runtime bridge trait.
        let sender = ctx.mailbox_sender.as_ref().ok_or_else(|| {
            ToolError::new(
                "runtime_unavailable",
                "mailbox runtime not available: MailboxSender not injected into ToolContext",
            )
        })?;

        sender.send(to, message).map_err(|e| {
            ToolError::new("delivery_failed", format!("mailbox send failed: {}", e))
        })?;

        Ok(serde_json::json!({
            "status": "message_delivered",
            "to": to,
            "message_length": message.len()
        }))
    }
}
