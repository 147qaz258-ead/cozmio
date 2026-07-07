//! Execute a prompt-based hook using an LLM.
//!
//! Sends a single non-streaming query to the model with a system prompt that
//! forces JSON output matching the `HookResponse` schema. The model decides
//! whether the condition is met (`ok: true`) or not (`ok: false, reason: ...`).

use std::time::Duration;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::hooks::hook_helpers::{add_arguments_to_prompt, HookResponse};
use crate::hooks::hook_events::HookOutcome;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Configuration for a prompt-based hook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptHook {
    /// The prompt template sent to the model. May contain `$ARGUMENTS`.
    pub prompt: String,
    /// Optional timeout in seconds. Defaults to 30 s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    /// Optional model override. Falls back to the small/fast default.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Optional condition expression (e.g. `if=Bash(git *)`).
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

/// Attachment message produced by hook execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum HookAttachment {
    #[serde(rename = "hook_success")]
    Success {
        hook_name: String,
        tool_use_id: String,
        hook_event: String,
        content: String,
    },
    #[serde(rename = "hook_non_blocking_error")]
    NonBlockingError {
        hook_name: String,
        tool_use_id: String,
        hook_event: String,
        stderr: String,
        stdout: String,
        exit_code: i32,
    },
}

/// Error details when a hook blocks execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlockingError {
    pub blocking_error: String,
    pub command: String,
}

/// Result of executing a hook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HookResult {
    /// The outcome classification.
    pub outcome: HookOutcome,
    /// Optional attachment message (success or error details).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<HookAttachment>,
    /// Present when `outcome == Blocking`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocking_error: Option<BlockingError>,
    /// Whether to prevent the parent operation from continuing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prevent_continuation: Option<bool>,
    /// Human-readable reason for blocking (mirrors TS `stopReason`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stop_reason: Option<String>,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors that can occur while executing a prompt hook.
#[derive(Debug, Error)]
pub enum PromptHookError {
    #[error("JSON validation failed: {0}")]
    JsonValidation(String),
    #[error("Schema validation failed: {0}")]
    SchemaValidation(String),
    #[error("Error executing prompt hook: {0}")]
    Execution(String),
    #[error("model query failed: {0}")]
    ModelQuery(String),
    #[error("hook timed out after {0:?}")]
    Timeout(Duration),
    #[error("hook was cancelled")]
    Cancelled,
}

// ---------------------------------------------------------------------------
// Model client trait
// ---------------------------------------------------------------------------

/// Abstraction over the model query mechanism.
///
/// Production implementations call the Ollama / cloud API. Tests inject a
/// stub that returns a fixed response.
#[async_trait::async_trait]
pub trait ModelQuerier: Send + Sync {
    /// Send messages to the model and return the raw text response.
    async fn query_without_streaming(
        &self,
        system_prompt: &str,
        messages: &[ChatMessage],
        model: Option<&str>,
        signal: &CancellationToken,
    ) -> Result<String, PromptHookError>;
}

/// A single chat message (simplified for hook use).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: MessageRole,
    pub content: String,
}

/// Role within a chat message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MessageRole {
    System,
    User,
    Assistant,
}

// ---------------------------------------------------------------------------
// Cancellation token (lightweight alternative to tokio_util::CancellationToken)
// ---------------------------------------------------------------------------

/// A cooperative cancellation token.
#[derive(Debug, Clone)]
pub struct CancellationToken {
    cancelled: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

impl CancellationToken {
    pub fn new() -> Self {
        Self {
            cancelled: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn cancel(&self) {
        self.cancelled
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Returns a future that resolves when the token is cancelled.
    /// Polls at the given interval (milliseconds).
    pub async fn cancelled(&self) {
        while !self.is_cancelled() {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
    }
}

impl Default for CancellationToken {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// System prompt
// ---------------------------------------------------------------------------

const HOOK_SYSTEM_PROMPT: &str = "\
You are evaluating a hook in Claude Code.

Your response must be a JSON object matching one of the following schemas:
1. If the condition is met, return: {\"ok\": true}
2. If the condition is not met, return: {\"ok\": false, \"reason\": \"Reason for why it is not met\"}";

// ---------------------------------------------------------------------------
// Default timeout
// ---------------------------------------------------------------------------

const DEFAULT_PROMPT_HOOK_TIMEOUT_SECS: u64 = 30;

// ---------------------------------------------------------------------------
// exec_prompt_hook
// ---------------------------------------------------------------------------

/// Execute a prompt-based hook by querying the model once.
///
/// The model receives the processed prompt (with `$ARGUMENTS` substituted)
/// and must return a JSON object matching the `HookResponse` schema.
pub async fn exec_prompt_hook(
    hook: &PromptHook,
    hook_name: &str,
    hook_event: &str,
    json_input: &str,
    signal: &CancellationToken,
    model_querier: &dyn ModelQuerier,
    messages: Option<&[ChatMessage]>,
    tool_use_id: Option<&str>,
) -> HookResult {
    let effective_tool_use_id = tool_use_id
        .map(|s| s.to_owned())
        .unwrap_or_else(|| format!("hook-{}", Uuid::new_v4()));

    // Replace $ARGUMENTS with the JSON input.
    let processed_prompt = add_arguments_to_prompt(&hook.prompt, json_input);
    tracing::debug!("Hooks: Processing prompt hook with prompt: {}", processed_prompt);

    // Build the message list: optional history + new user message.
    let user_message = ChatMessage {
        role: MessageRole::User,
        content: processed_prompt,
    };
    let messages_to_query: Vec<ChatMessage> = match messages {
        Some(prev) if !prev.is_empty() => {
            let mut v = prev.to_vec();
            v.push(user_message);
            v
        }
        _ => vec![user_message],
    };

    tracing::debug!(
        "Hooks: Querying model with {} messages",
        messages_to_query.len()
    );

    let timeout_secs = hook.timeout.unwrap_or(DEFAULT_PROMPT_HOOK_TIMEOUT_SECS);
    let timeout_dur = Duration::from_secs(timeout_secs);

    // Query with timeout + cancellation via tokio::select!
    let query_result = tokio::select! {
        result = model_querier.query_without_streaming(
            HOOK_SYSTEM_PROMPT,
            &messages_to_query,
            hook.model.as_deref(),
            signal,
        ) => result,
        _ = tokio::time::sleep(timeout_dur) => {
            return HookResult {
                outcome: HookOutcome::Cancelled,
                message: None,
                blocking_error: None,
                prevent_continuation: None,
                stop_reason: None,
            };
        }
    };

    // If the external signal was cancelled, return cancelled.
    if signal.is_cancelled() {
        return HookResult {
            outcome: HookOutcome::Cancelled,
            message: None,
            blocking_error: None,
            prevent_continuation: None,
            stop_reason: None,
        };
    }

    match query_result {
        Ok(full_response) => parse_hook_response(
            &full_response,
            hook,
            hook_name,
            hook_event,
            &effective_tool_use_id,
        ),
        Err(PromptHookError::Cancelled) => HookResult {
            outcome: HookOutcome::Cancelled,
            message: None,
            blocking_error: None,
            prevent_continuation: None,
            stop_reason: None,
        },
        Err(e) => {
            let error_msg = e.to_string();
            tracing::debug!("Hooks: Prompt hook error: {}", error_msg);
            HookResult {
                outcome: HookOutcome::Error,
                message: Some(HookAttachment::NonBlockingError {
                    hook_name: hook_name.to_owned(),
                    tool_use_id: effective_tool_use_id,
                    hook_event: hook_event.to_owned(),
                    stderr: format!("Error executing prompt hook: {}", error_msg),
                    stdout: String::new(),
                    exit_code: 1,
                }),
                blocking_error: None,
                prevent_continuation: None,
                stop_reason: None,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Response parsing
// ---------------------------------------------------------------------------

/// Parse the model's raw text response into a `HookResult`.
fn parse_hook_response(
    full_response: &str,
    hook: &PromptHook,
    hook_name: &str,
    hook_event: &str,
    tool_use_id: &str,
) -> HookResult {
    let trimmed = full_response.trim();
    tracing::debug!("Hooks: Model response: {}", trimmed);

    // Step 1: parse as JSON.
    let json_value: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(v) => v,
        Err(_) => {
            tracing::debug!("Hooks: error parsing response as JSON: {}", trimmed);
            return HookResult {
                outcome: HookOutcome::Error,
                message: Some(HookAttachment::NonBlockingError {
                    hook_name: hook_name.to_owned(),
                    tool_use_id: tool_use_id.to_owned(),
                    hook_event: hook_event.to_owned(),
                    stderr: "JSON validation failed".to_owned(),
                    stdout: trimmed.to_owned(),
                    exit_code: 1,
                }),
                blocking_error: None,
                prevent_continuation: None,
                stop_reason: None,
            };
        }
    };

    // Step 2: validate against HookResponse schema.
    let parsed: HookResponse = match serde_json::from_value(json_value) {
        Ok(r) => r,
        Err(e) => {
            tracing::debug!(
                "Hooks: model response does not conform to expected schema: {}",
                e
            );
            return HookResult {
                outcome: HookOutcome::Error,
                message: Some(HookAttachment::NonBlockingError {
                    hook_name: hook_name.to_owned(),
                    tool_use_id: tool_use_id.to_owned(),
                    hook_event: hook_event.to_owned(),
                    stderr: format!("Schema validation failed: {}", e),
                    stdout: trimmed.to_owned(),
                    exit_code: 1,
                }),
                blocking_error: None,
                prevent_continuation: None,
                stop_reason: None,
            };
        }
    };

    // Step 3: interpret the result.
    if !parsed.ok {
        let reason = parsed.reason.as_deref().unwrap_or("unspecified");
        tracing::debug!("Hooks: Prompt hook condition was not met: {}", reason);
        HookResult {
            outcome: HookOutcome::Success, // blocking is a valid outcome
            blocking_error: Some(BlockingError {
                blocking_error: format!("Prompt hook condition was not met: {}", reason),
                command: hook.prompt.clone(),
            }),
            prevent_continuation: Some(true),
            stop_reason: parsed.reason.clone(),
            message: None,
        }
    } else {
        tracing::debug!("Hooks: Prompt hook condition was met");
        HookResult {
            outcome: HookOutcome::Success,
            message: Some(HookAttachment::Success {
                hook_name: hook_name.to_owned(),
                tool_use_id: tool_use_id.to_owned(),
                hook_event: hook_event.to_owned(),
                content: String::new(),
            }),
            blocking_error: None,
            prevent_continuation: None,
            stop_reason: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// Stub model querier that returns a fixed response.
    struct StubQuerier {
        response: String,
    }

    #[async_trait::async_trait]
    impl ModelQuerier for StubQuerier {
        async fn query_without_streaming(
            &self,
            _system_prompt: &str,
            _messages: &[ChatMessage],
            _model: Option<&str>,
            _signal: &CancellationToken,
        ) -> Result<String, PromptHookError> {
            Ok(self.response.clone())
        }
    }

    #[tokio::test]
    async fn success_when_ok_true() {
        let hook = PromptHook {
            prompt: "Is it ok?".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubQuerier {
            response: r#"{"ok": true}"#.into(),
        };
        let signal = CancellationToken::new();
        let result = exec_prompt_hook(
            &hook,
            "test_hook",
            "PreToolUse",
            "{}",
            &signal,
            &querier,
            None,
            None,
        )
        .await;
        assert_eq!(result.outcome, HookOutcome::Success);
        assert!(result.blocking_error.is_none());
    }

    #[tokio::test]
    async fn blocking_when_ok_false() {
        let hook = PromptHook {
            prompt: "Is it ok?".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubQuerier {
            response: r#"{"ok": false, "reason": "not allowed"}"#.into(),
        };
        let signal = CancellationToken::new();
        let result = exec_prompt_hook(
            &hook,
            "test_hook",
            "PreToolUse",
            "{}",
            &signal,
            &querier,
            None,
            None,
        )
        .await;
        assert!(result.blocking_error.is_some());
        assert_eq!(result.prevent_continuation, Some(true));
    }

    #[tokio::test]
    async fn error_on_invalid_json() {
        let hook = PromptHook {
            prompt: "Is it ok?".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubQuerier {
            response: "not json".into(),
        };
        let signal = CancellationToken::new();
        let result = exec_prompt_hook(
            &hook,
            "test_hook",
            "PreToolUse",
            "{}",
            &signal,
            &querier,
            None,
            None,
        )
        .await;
        assert_eq!(result.outcome, HookOutcome::Error);
    }

    #[tokio::test]
    async fn cancellation_returns_cancelled() {
        let hook = PromptHook {
            prompt: "Is it ok?".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let signal = CancellationToken::new();
        signal.cancel();
        let querier = StubQuerier {
            response: r#"{"ok": true}"#.into(),
        };
        let result = exec_prompt_hook(
            &hook,
            "test_hook",
            "PreToolUse",
            "{}",
            &signal,
            &querier,
            None,
            None,
        )
        .await;
        assert_eq!(result.outcome, HookOutcome::Cancelled);
    }

    #[test]
    fn parse_hook_response_ok_true() {
        let hook = PromptHook {
            prompt: "test".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let result = parse_hook_response(
            r#"{"ok": true}"#,
            &hook,
            "h",
            "e",
            "tid",
        );
        assert_eq!(result.outcome, HookOutcome::Success);
        assert!(result.blocking_error.is_none());
    }

    #[test]
    fn parse_hook_response_ok_false() {
        let hook = PromptHook {
            prompt: "test".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let result = parse_hook_response(
            r#"{"ok": false, "reason": "nope"}"#,
            &hook,
            "h",
            "e",
            "tid",
        );
        assert!(result.blocking_error.is_some());
        assert_eq!(result.stop_reason, Some("nope".to_owned()));
    }
}
