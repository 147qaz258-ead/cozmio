//! Execute an agent-based hook using a multi-turn LLM query.
//!
//! Agent hooks run a full multi-turn conversation with the model, allowing
//! it to use tools to verify conditions. The agent must call the structured
//! output tool to return its result.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::hooks::exec_prompt_hook::{CancellationToken, ChatMessage, HookResult, MessageRole, ModelQuerier};
use crate::hooks::hook_helpers::{add_arguments_to_prompt, HookResponse, SYNTHETIC_OUTPUT_TOOL_NAME};
use crate::hooks::hook_events::HookOutcome;
use crate::hooks::hooks_config_snapshot::HookCommand;
use crate::hooks::session_hooks::{SessionHooksState, clear_session_hooks};

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Configuration for an agent-based hook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentHook {
    /// The prompt template sent to the agent. May contain `$ARGUMENTS`.
    pub prompt: String,
    /// Optional timeout in seconds. Defaults to 60 s.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub timeout: Option<u64>,
    /// Optional model override.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Optional condition expression.
    #[serde(rename = "if", skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

/// Attachment message produced by agent hook execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AgentHookAttachment {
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

/// Error details when an agent hook blocks execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentBlockingError {
    pub blocking_error: String,
    pub command: String,
}

/// Result of executing an agent hook.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentHookResult {
    pub outcome: HookOutcome,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<AgentHookAttachment>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub blocking_error: Option<AgentBlockingError>,
}

// ---------------------------------------------------------------------------
// Agent query trait
// ---------------------------------------------------------------------------

/// Abstraction over the multi-turn agent query mechanism.
#[async_trait::async_trait]
pub trait AgentQuerier: Send + Sync {
    /// Run a multi-turn agent query, yielding messages as they arrive.
    /// Returns the final structured output if the agent produced one.
    async fn query_agent(
        &self,
        system_prompt: &str,
        messages: &[ChatMessage],
        model: &str,
        signal: &CancellationToken,
        max_turns: usize,
    ) -> Result<Option<HookResponse>, AgentHookError>;
}

/// Errors from agent hook execution.
#[derive(Debug, thiserror::Error)]
pub enum AgentHookError {
    #[error("agent hook timed out after {0:?}")]
    Timeout(Duration),
    #[error("agent hook was cancelled")]
    Cancelled,
    #[error("agent hook did not return structured output within {0} turns")]
    MaxTurns(usize),
    #[error("agent hook error: {0}")]
    Execution(String),
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const DEFAULT_AGENT_HOOK_TIMEOUT_SECS: u64 = 60;
const MAX_AGENT_TURNS: usize = 50;

// ---------------------------------------------------------------------------
// exec_agent_hook
// ---------------------------------------------------------------------------

/// Execute an agent-based hook using a multi-turn LLM query.
///
/// The agent can use tools to inspect the codebase and verify conditions.
/// It must call the structured output tool to return its result.
pub async fn exec_agent_hook(
    hook: &AgentHook,
    hook_name: &str,
    hook_event: &str,
    json_input: &str,
    signal: &CancellationToken,
    querier: &dyn AgentQuerier,
    tool_use_id: Option<&str>,
) -> AgentHookResult {
    let effective_tool_use_id = tool_use_id
        .map(|s| s.to_owned())
        .unwrap_or_else(|| format!("hook-{}", Uuid::new_v4()));

    let hook_start_time = Instant::now();

    // Replace $ARGUMENTS with the JSON input.
    let processed_prompt = add_arguments_to_prompt(&hook.prompt, json_input);
    tracing::debug!("Hooks: Processing agent hook with prompt: {}", processed_prompt);

    let user_message = ChatMessage {
        role: MessageRole::User,
        content: processed_prompt,
    };
    let agent_messages = vec![user_message];

    tracing::debug!(
        "Hooks: Starting agent query with {} messages",
        agent_messages.len(),
    );

    let timeout_secs = hook.timeout.unwrap_or(DEFAULT_AGENT_HOOK_TIMEOUT_SECS);
    let timeout_dur = Duration::from_secs(timeout_secs);

    // Query with timeout + cancellation via tokio::select!
    let query_result = tokio::select! {
        result = querier.query_agent(
            "", // system prompt is built by the querier
            &agent_messages,
            hook.model.as_deref().unwrap_or(""),
            signal,
            MAX_AGENT_TURNS,
        ) => result,
        _ = tokio::time::sleep(timeout_dur) => {
            return AgentHookResult {
                outcome: HookOutcome::Cancelled,
                message: None,
                blocking_error: None,
            };
        }
    };

    // If the external signal was cancelled, return cancelled.
    if signal.is_cancelled() {
        return AgentHookResult {
            outcome: HookOutcome::Cancelled,
            message: None,
            blocking_error: None,
        };
    }

    match query_result {
        Ok(Some(structured_output)) => {
            if !structured_output.ok {
                let reason = structured_output.reason.as_deref().unwrap_or("unspecified");
                tracing::debug!("Hooks: Agent hook condition was not met: {}", reason);
                return AgentHookResult {
                    outcome: HookOutcome::Success,
                    message: None,
                    blocking_error: Some(AgentBlockingError {
                        blocking_error: format!("Agent hook condition was not met: {}", reason),
                        command: hook.prompt.clone(),
                    }),
                };
            }

            tracing::debug!("Hooks: Agent hook condition was met");
            AgentHookResult {
                outcome: HookOutcome::Success,
                message: Some(AgentHookAttachment::Success {
                    hook_name: hook_name.to_owned(),
                    tool_use_id: effective_tool_use_id,
                    hook_event: hook_event.to_owned(),
                    content: String::new(),
                }),
                blocking_error: None,
            }
        }
        Ok(None) => {
            // Agent finished without calling structured output tool.
            tracing::debug!("Hooks: Agent hook did not return structured output");
            AgentHookResult {
                outcome: HookOutcome::Cancelled,
                message: None,
                blocking_error: None,
            }
        }
        Err(AgentHookError::MaxTurns(turns)) => {
            tracing::debug!(
                "Hooks: Agent hook did not complete within {} turns",
                turns,
            );
            AgentHookResult {
                outcome: HookOutcome::Cancelled,
                message: None,
                blocking_error: None,
            }
        }
        Err(AgentHookError::Cancelled) => AgentHookResult {
            outcome: HookOutcome::Cancelled,
            message: None,
            blocking_error: None,
        },
        Err(e) => {
            let error_msg = e.to_string();
            tracing::debug!("Hooks: Agent hook error: {}", error_msg);
            AgentHookResult {
                outcome: HookOutcome::Error,
                message: Some(AgentHookAttachment::NonBlockingError {
                    hook_name: hook_name.to_owned(),
                    tool_use_id: effective_tool_use_id,
                    hook_event: hook_event.to_owned(),
                    stderr: format!("Error executing agent hook: {}", error_msg),
                    stdout: String::new(),
                    exit_code: 1,
                }),
                blocking_error: None,
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct StubAgentQuerier {
        response: Option<HookResponse>,
        error: Option<AgentHookError>,
    }

    #[async_trait::async_trait]
    impl AgentQuerier for StubAgentQuerier {
        async fn query_agent(
            &self,
            _system_prompt: &str,
            _messages: &[ChatMessage],
            _model: &str,
            _signal: &CancellationToken,
            _max_turns: usize,
        ) -> Result<Option<HookResponse>, AgentHookError> {
            if let Some(ref e) = self.error {
                return Err(e.clone());
            }
            Ok(self.response.clone())
        }
    }

    #[tokio::test]
    async fn success_when_ok_true() {
        let hook = AgentHook {
            prompt: "verify".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubAgentQuerier {
            response: Some(HookResponse { ok: true, reason: None }),
            error: None,
        };
        let signal = CancellationToken::new();
        let result = exec_agent_hook(&hook, "test", "Stop", "{}", &signal, &querier, None).await;
        assert_eq!(result.outcome, HookOutcome::Success);
        assert!(result.blocking_error.is_none());
    }

    #[tokio::test]
    async fn blocking_when_ok_false() {
        let hook = AgentHook {
            prompt: "verify".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubAgentQuerier {
            response: Some(HookResponse {
                ok: false,
                reason: Some("not allowed".into()),
            }),
            error: None,
        };
        let signal = CancellationToken::new();
        let result = exec_agent_hook(&hook, "test", "Stop", "{}", &signal, &querier, None).await;
        assert!(result.blocking_error.is_some());
    }

    #[tokio::test]
    async fn cancelled_when_no_output() {
        let hook = AgentHook {
            prompt: "verify".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubAgentQuerier {
            response: None,
            error: None,
        };
        let signal = CancellationToken::new();
        let result = exec_agent_hook(&hook, "test", "Stop", "{}", &signal, &querier, None).await;
        assert_eq!(result.outcome, HookOutcome::Cancelled);
    }

    #[tokio::test]
    async fn error_on_execution_failure() {
        let hook = AgentHook {
            prompt: "verify".into(),
            timeout: None,
            model: None,
            condition: None,
        };
        let querier = StubAgentQuerier {
            response: None,
            error: Some(AgentHookError::Execution("boom".into())),
        };
        let signal = CancellationToken::new();
        let result = exec_agent_hook(&hook, "test", "Stop", "{}", &signal, &querier, None).await;
        assert_eq!(result.outcome, HookOutcome::Error);
    }
}
