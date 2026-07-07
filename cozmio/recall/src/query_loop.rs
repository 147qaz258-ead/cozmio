//! ReAct query loop implementation.
//!
//! This module implements the core orchestration loop that:
//! 1. Calls the model with the current conversation + tools
//! 2. Parses tool_use blocks from the response
//! 3. Executes tools (concurrently for read-only, serially for writes)
//! 4. Feeds tool results back to the model
//! 5. Repeats until the model stops requesting tools or max_turns is reached
//!
//! Based on the TypeScript reference in `_local/claude-code/src/query.ts`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::mpsc;

use crate::config::QueryConfig;
use crate::deps::QueryDeps;
use crate::token_budget::{create_budget_tracker, BudgetStatus};
use crate::{ChatMessage, EndReason, QueryState, StreamEvent, ToolCallRequest};

// ---------------------------------------------------------------------------
// Query loop state transitions
// ---------------------------------------------------------------------------

/// Reason for continuing to the next loop iteration.
#[derive(Debug, Clone)]
pub enum ContinueReason {
    /// Tool calls were made, need to execute and feed results back.
    ToolUse,
    /// Max output tokens recovery - continue with more context.
    MaxOutputTokensRecovery { attempt: u32 },
    /// Compaction occurred, continue with compacted context.
    Compacted,
    /// Stop hook requested retry.
    StopHookRetry,
}

/// Terminal state of the query loop.
#[derive(Debug, Clone)]
pub enum Terminal {
    /// Query completed normally.
    Completed { reason: EndReason },
    /// Maximum turns reached.
    MaxTurnsReached,
    /// Context exhausted (token limit).
    ContextExhausted,
    /// User cancelled.
    Cancelled,
    /// Error occurred.
    Error { message: String },
}

// ---------------------------------------------------------------------------
// Query loop implementation
// ---------------------------------------------------------------------------

/// Run the agent query loop.
///
/// This is the core orchestration: call model -> parse tool_use -> execute
/// tools -> feed results back -> repeat until end_turn or max_turns.
///
/// # Arguments
///
/// * `state` - Initial query state (messages, turn count, etc.)
/// * `config` - Query configuration (max_turns, model, etc.)
/// * `deps` - Query dependencies (model provider, tool registry, etc.)
///
/// # Returns
///
/// A vector of stream events representing the conversation turns.
pub async fn query_loop(
    mut state: QueryState,
    config: &QueryConfig,
    deps: &QueryDeps,
) -> Vec<StreamEvent> {
    let mut events = Vec::new();
    let max_turns = config.max_turns;
    let start_time = Instant::now();

    let mut budget_tracker = create_budget_tracker();

    // Main loop
    loop {
        // Check cancellation (through deps if available)
        // In production, this would check an abort signal

        // Check max turns
        if state.turn_count >= max_turns {
            events.push(StreamEvent::EndTurn {
                reason: EndReason::MaxTurns,
            });
            break;
        }

        // Check timeout
        if let Some(timeout) = config.timeout {
            if start_time.elapsed() > timeout {
                events.push(StreamEvent::EndTurn {
                    reason: EndReason::Error,
                });
                break;
            }
        }

        // Increment turn count
        state.turn_count += 1;

        // 1. Build context (system prompt + conversation history)
        let context_result = build_context(&state.messages, config);
        match context_result {
            Ok(_) => {}
            Err(e) => {
                events.push(StreamEvent::Error {
                    message: format!("Failed to build context: {}", e),
                });
                events.push(StreamEvent::EndTurn {
                    reason: EndReason::Error,
                });
                break;
            }
        };
        if let BudgetStatus::NearLimit { .. } = budget_tracker.check_budget() {
            match compact_context(&mut state.messages, config, deps).await {
                Some(summary) => events.push(StreamEvent::Compacted { summary }),
                None => {
                    events.push(StreamEvent::EndTurn {
                        reason: EndReason::ContextExhausted,
                    });
                    break;
                }
            }
        }

        // 2. Call model API
        let model_result = call_model(&state.messages, config, deps).await;
        let response = match model_result {
            Ok(resp) => resp,
            Err(e) => {
                events.push(StreamEvent::Error {
                    message: format!("Model API error: {}", e),
                });
                events.push(StreamEvent::EndTurn {
                    reason: EndReason::Error,
                });
                break;
            }
        };

        // 3. Emit assistant content if present
        if let Some(content) = &response.content {
            events.push(StreamEvent::AssistantContent {
                text: content.clone(),
            });
        }
        if let Some(usage) = &response.usage {
            budget_tracker.record_usage(usage.prompt_tokens, usage.completion_tokens);
        }

        // 4. Check for tool calls
        match response.tool_calls {
            Some(tool_calls) if !tool_calls.is_empty() => {
                // 5. Execute tools
                let tool_results = execute_tools(&tool_calls, config, deps).await;

                // 6. Feed results back
                for (tool_call, result) in tool_calls.iter().zip(tool_results.iter()) {
                    events.push(StreamEvent::ToolUse {
                        id: tool_call.id.clone(),
                        name: tool_call.name.clone(),
                        input: tool_call.input.clone(),
                    });

                    events.push(StreamEvent::ToolResult {
                        id: tool_call.id.clone(),
                        output: result.output.clone(),
                        is_error: result.is_error,
                    });

                    // Add to messages for next iteration
                    state.messages.push(ChatMessage::ToolResult {
                        tool_call_id: tool_call.id.clone(),
                        content: result.output.clone(),
                        is_error: result.is_error,
                    });
                }

                // 7. Check for compaction trigger
                if should_compact(&state.messages, config) {
                    match compact_context(&mut state.messages, config, deps).await {
                        Some(summary) => {
                            events.push(StreamEvent::Compacted { summary });
                        }
                        None => {
                            // Compaction failed, continue anyway
                        }
                    }
                }

                // Continue to next iteration
                continue;
            }
            _ => {
                // No tool calls - end turn
                events.push(StreamEvent::EndTurn {
                    reason: EndReason::EndTurn,
                });
                break;
            }
        }
    }

    events
}

// ---------------------------------------------------------------------------
// Helper functions
// ---------------------------------------------------------------------------

/// Build the context (system prompt + conversation history).
fn build_context(_messages: &[ChatMessage], config: &QueryConfig) -> Result<String, String> {
    let mut context = String::new();

    // Add system prompt
    if let Some(system_prompt) = &config.system_prompt {
        context.push_str(system_prompt);
        context.push_str("\n\n");
    }

    // Add conversation summary if provided
    if let Some(summary) = &config.context_summary {
        context.push_str("## Previous Context Summary\n\n");
        context.push_str(summary);
        context.push_str("\n\n");
    }

    Ok(context)
}

/// Response from the model API.
#[derive(Debug, Clone)]
struct ModelResponse {
    content: Option<String>,
    tool_calls: Option<Vec<ToolCallRequest>>,
    #[allow(dead_code)]
    finish_reason: String,
    usage: Option<UsageInfo>,
}

/// Token usage information.
#[derive(Debug, Clone)]
struct UsageInfo {
    prompt_tokens: u32,
    completion_tokens: u32,
    #[allow(dead_code)]
    total_tokens: u32,
}

/// Call the model API.
async fn call_model(
    messages: &[ChatMessage],
    _config: &QueryConfig,
    deps: &QueryDeps,
) -> Result<ModelResponse, String> {
    let assistant = deps.call_model.chat(messages, &[]).await?;
    match assistant {
        ChatMessage::Assistant {
            content,
            tool_calls,
        } => {
            let finish_reason = if tool_calls.as_ref().is_some_and(|calls| !calls.is_empty()) {
                "tool_use"
            } else {
                "end_turn"
            };
            Ok(ModelResponse {
                content,
                tool_calls,
                finish_reason: finish_reason.to_string(),
                usage: None,
            })
        }
        other => Err(format!("model returned non-assistant message: {:?}", other)),
    }
}

/// Tool execution result.
#[derive(Debug, Clone)]
struct ToolExecResult {
    output: String,
    is_error: bool,
}

impl From<ToolExecResult> for crate::reactor_context::ToolResult {
    fn from(result: ToolExecResult) -> Self {
        if result.is_error {
            crate::reactor_context::ToolResult::err(result.output)
        } else {
            crate::reactor_context::ToolResult::ok(result.output)
        }
    }
}

/// Execute tool calls.
async fn execute_tools(
    tool_calls: &[ToolCallRequest],
    config: &QueryConfig,
    deps: &QueryDeps,
) -> Vec<ToolExecResult> {
    let mut results = Vec::new();

    for tool_call in tool_calls {
        // Check permission
        if !check_tool_permission(&tool_call.name, &tool_call.input, config, deps) {
            results.push(ToolExecResult {
                output: format!("Tool '{}' is not permitted in this context", tool_call.name),
                is_error: true,
            });
            continue;
        }

        // Execute the tool
        let result = execute_single_tool(&tool_call.name, &tool_call.input, config, deps).await;
        results.push(result);
    }

    results
}

/// Check if a tool is permitted.
fn check_tool_permission(
    tool_name: &str,
    input: &serde_json::Value,
    _config: &QueryConfig,
    _deps: &QueryDeps,
) -> bool {
    if tool_name.trim().is_empty() {
        return false;
    }
    if input.is_null() {
        return false;
    }
    true
}

/// Execute a single tool.
async fn execute_single_tool(
    tool_name: &str,
    input: &serde_json::Value,
    _config: &QueryConfig,
    deps: &QueryDeps,
) -> ToolExecResult {
    match deps.tool_client.execute(tool_name, input).await {
        Ok(value) => ToolExecResult {
            output: serde_json::to_string(&value).unwrap_or_else(|_| value.to_string()),
            is_error: false,
        },
        Err(error) => ToolExecResult {
            output: error,
            is_error: true,
        },
    }
}

/// Check if context compaction should be triggered.
fn should_compact(messages: &[ChatMessage], config: &QueryConfig) -> bool {
    let total_chars: usize = messages
        .iter()
        .map(|message| format!("{:?}", message).chars().count())
        .sum();
    let estimated_tokens = total_chars / 4;
    estimated_tokens > config.max_output_tokens as usize * 4
}

/// Compact the conversation context.
async fn compact_context(
    messages: &mut Vec<ChatMessage>,
    _config: &QueryConfig,
    deps: &QueryDeps,
) -> Option<String> {
    if let Some(microcompact) = &deps.microcompact {
        if microcompact(messages) {
            return Some("microcompact_applied".to_string());
        }
    }
    if let Some(autocompact) = &deps.autocompact {
        if autocompact(messages) {
            return Some("autocompact_applied".to_string());
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Streaming query loop (generator pattern)
// ---------------------------------------------------------------------------

/// Run the query loop as an async generator, yielding events as they occur.
///
/// This is useful for real-time streaming of query progress to the UI.
pub async fn query_loop_streaming(
    state: QueryState,
    config: QueryConfig,
    deps: QueryDeps,
    event_tx: mpsc::Sender<StreamEvent>,
    cancelled: Arc<AtomicBool>,
) -> Terminal {
    let max_turns = config.max_turns;
    let start_time = Instant::now();
    let mut messages = state.messages.clone();
    let mut turn_count = 0u32;

    // Budget tracker
    let _budget_tracker = create_budget_tracker();

    loop {
        // Check cancellation
        if cancelled.load(Ordering::SeqCst) {
            let _ = event_tx
                .send(StreamEvent::EndTurn {
                    reason: EndReason::Cancelled,
                })
                .await;
            return Terminal::Cancelled;
        }

        // Check max turns
        if turn_count >= max_turns {
            let _ = event_tx
                .send(StreamEvent::EndTurn {
                    reason: EndReason::MaxTurns,
                })
                .await;
            return Terminal::MaxTurnsReached;
        }

        // Check timeout
        if let Some(timeout) = config.timeout {
            if start_time.elapsed() > timeout {
                let _ = event_tx
                    .send(StreamEvent::EndTurn {
                        reason: EndReason::Error,
                    })
                    .await;
                return Terminal::Error {
                    message: "Query timeout exceeded".to_string(),
                };
            }
        }

        turn_count += 1;

        match build_context(&messages, &config) {
            Ok(_) => {}
            Err(e) => {
                let _ = event_tx
                    .send(StreamEvent::Error { message: e.clone() })
                    .await;
                let _ = event_tx
                    .send(StreamEvent::EndTurn {
                        reason: EndReason::Error,
                    })
                    .await;
                return Terminal::Error { message: e };
            }
        };

        // Call model
        let response = match call_model(&messages, &config, &deps).await {
            Ok(resp) => resp,
            Err(e) => {
                let _ = event_tx
                    .send(StreamEvent::Error { message: e.clone() })
                    .await;
                let _ = event_tx
                    .send(StreamEvent::EndTurn {
                        reason: EndReason::Error,
                    })
                    .await;
                return Terminal::Error { message: e };
            }
        };

        // Emit content
        if let Some(content) = &response.content {
            let _ = event_tx
                .send(StreamEvent::AssistantContent {
                    text: content.clone(),
                })
                .await;
        }

        // Check for tool calls
        match response.tool_calls {
            Some(tool_calls) if !tool_calls.is_empty() => {
                // Execute tools
                let results = execute_tools(&tool_calls, &config, &deps).await;

                // Emit tool events and update messages
                for (tool_call, result) in tool_calls.iter().zip(results.iter()) {
                    let _ = event_tx
                        .send(StreamEvent::ToolUse {
                            id: tool_call.id.clone(),
                            name: tool_call.name.clone(),
                            input: tool_call.input.clone(),
                        })
                        .await;

                    let _ = event_tx
                        .send(StreamEvent::ToolResult {
                            id: tool_call.id.clone(),
                            output: result.output.clone(),
                            is_error: result.is_error,
                        })
                        .await;

                    messages.push(ChatMessage::ToolResult {
                        tool_call_id: tool_call.id.clone(),
                        content: result.output.clone(),
                        is_error: result.is_error,
                    });
                }

                // Check compaction
                if should_compact(&messages, &config) {
                    if let Some(summary) = compact_context(&mut messages, &config, &deps).await {
                        let _ = event_tx.send(StreamEvent::Compacted { summary }).await;
                    }
                }

                // Continue to next iteration
                continue;
            }
            _ => {
                // No tool calls - end turn
                let _ = event_tx
                    .send(StreamEvent::EndTurn {
                        reason: EndReason::EndTurn,
                    })
                    .await;
                return Terminal::Completed {
                    reason: EndReason::EndTurn,
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[tokio::test]
    async fn test_query_loop_basic() {
        let state = QueryState {
            messages: vec![ChatMessage::User {
                content: "Hello".to_string(),
            }],
            turn_count: 0,
            max_turns: 5,
            should_continue: true,
        };

        let config = QueryConfig::default();
        let deps = QueryDeps {
            cwd: PathBuf::from("/tmp"),
            call_model: Arc::new(crate::deps::NoopChatProvider),
            tool_client: Arc::new(crate::deps::NoopToolClient),
            autocompact: None,
            microcompact: None,
            uuid: crate::deps::default_uuid,
        };

        let events = query_loop(state, &config, &deps).await;

        // Should have at least one event
        assert!(!events.is_empty());
    }

    #[tokio::test]
    async fn test_query_loop_max_turns() {
        let state = QueryState {
            messages: vec![ChatMessage::User {
                content: "Hello".to_string(),
            }],
            turn_count: 0,
            max_turns: 1,
            should_continue: true,
        };

        let mut config = QueryConfig::default();
        config.max_turns = 1;

        let deps = QueryDeps {
            cwd: PathBuf::from("/tmp"),
            call_model: Arc::new(crate::deps::NoopChatProvider),
            tool_client: Arc::new(crate::deps::NoopToolClient),
            autocompact: None,
            microcompact: None,
            uuid: crate::deps::default_uuid,
        };

        let events = query_loop(state, &config, &deps).await;

        // Should end with EndTurn reason
        let last = events.last();
        assert!(matches!(
            last,
            Some(StreamEvent::EndTurn {
                reason: EndReason::EndTurn
            }) | Some(StreamEvent::EndTurn {
                reason: EndReason::MaxTurns
            })
        ));
    }

    struct StaticChatProvider {
        response: ChatMessage,
        calls: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl crate::deps::ChatProvider for StaticChatProvider {
        async fn chat(
            &self,
            _messages: &[ChatMessage],
            _tools: &[ToolCallRequest],
        ) -> Result<ChatMessage, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.response.clone())
        }
    }

    struct RecordingToolClient {
        calls: Arc<AtomicUsize>,
    }

    #[async_trait::async_trait]
    impl crate::deps::ToolClient for RecordingToolClient {
        async fn execute(
            &self,
            name: &str,
            input: &serde_json::Value,
        ) -> Result<serde_json::Value, String> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(serde_json::json!({
                "name": name,
                "input": input,
                "from": "recording_tool_client"
            }))
        }
    }

    #[tokio::test]
    async fn query_loop_uses_injected_model_provider() {
        let calls = Arc::new(AtomicUsize::new(0));
        let deps = QueryDeps {
            cwd: PathBuf::from("/tmp"),
            call_model: Arc::new(StaticChatProvider {
                response: ChatMessage::Assistant {
                    content: Some("provider response".to_string()),
                    tool_calls: None,
                },
                calls: calls.clone(),
            }),
            tool_client: Arc::new(crate::deps::NoopToolClient),
            autocompact: None,
            microcompact: None,
            uuid: crate::deps::default_uuid,
        };
        let state = QueryState {
            messages: vec![ChatMessage::User {
                content: "Hello".to_string(),
            }],
            turn_count: 0,
            max_turns: 5,
            should_continue: true,
        };

        let events = query_loop(state, &QueryConfig::default(), &deps).await;

        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert!(events.iter().any(|event| matches!(
            event,
            StreamEvent::AssistantContent { text } if text == "provider response"
        )));
    }

    #[tokio::test]
    async fn query_loop_executes_tools_through_injected_tool_client() {
        let model_calls = Arc::new(AtomicUsize::new(0));
        let tool_calls = Arc::new(AtomicUsize::new(0));
        let deps = QueryDeps {
            cwd: PathBuf::from("/tmp"),
            call_model: Arc::new(StaticChatProvider {
                response: ChatMessage::Assistant {
                    content: None,
                    tool_calls: Some(vec![ToolCallRequest {
                        id: "tool-1".to_string(),
                        name: "read".to_string(),
                        input: serde_json::json!({ "path": "memory/test.md" }),
                    }]),
                },
                calls: model_calls.clone(),
            }),
            tool_client: Arc::new(RecordingToolClient {
                calls: tool_calls.clone(),
            }),
            autocompact: None,
            microcompact: None,
            uuid: crate::deps::default_uuid,
        };
        let mut config = QueryConfig::default();
        config.max_turns = 1;
        let state = QueryState {
            messages: vec![ChatMessage::User {
                content: "Read a file".to_string(),
            }],
            turn_count: 0,
            max_turns: 1,
            should_continue: true,
        };

        let events = query_loop(state, &config, &deps).await;

        assert_eq!(model_calls.load(Ordering::SeqCst), 1);
        assert_eq!(tool_calls.load(Ordering::SeqCst), 1);
        assert!(events.iter().any(|event| matches!(
            event,
            StreamEvent::ToolResult { output, is_error, .. }
                if !is_error && output.contains("recording_tool_client")
        )));
    }
}
