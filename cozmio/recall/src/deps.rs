//! Query loop dependencies (injectable for testing).
//!
//! The query loop depends on external services (model API, tool execution,
//! permission checks, etc.). These are injected via QueryDeps so the loop
//! can be tested in isolation.

use std::path::PathBuf;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// QueryDeps - injected dependencies for the query loop
// ---------------------------------------------------------------------------

/// Dependencies injected into the query loop.
pub struct QueryDeps {
    /// Working directory for the query.
    pub cwd: PathBuf,
    /// Model provider for chat API calls.
    pub call_model: Arc<dyn ChatProvider>,
    /// Tool client for executing HTTP tool calls.
    pub tool_client: Arc<dyn ToolClient>,
    /// Autocompact function. When Some, calls should_auto_compact and
    /// triggers compaction using the TS-ported prompt module.
    pub autocompact: Option<Arc<dyn Fn(&mut Vec<crate::ChatMessage>) -> bool + Send + Sync>>,
    /// Microcompact function. When Some, calls microcompact_messages from
    /// the TS-ported compact module for time-based tool result clearing.
    pub microcompact: Option<Arc<dyn Fn(&mut Vec<crate::ChatMessage>) -> bool + Send + Sync>>,
    /// UUID generator function.
    pub uuid: fn() -> String,
}

impl QueryDeps {
    /// Create production dependencies with real services.
    ///
    /// Wires autocompact and microcompact to the TS-ported compact module
    /// instead of leaving them as None placeholders.
    pub fn production_deps(
        cwd: PathBuf,
        provider: Arc<dyn ChatProvider>,
        tool_client: Arc<dyn ToolClient>,
    ) -> Self {
        Self {
            cwd,
            call_model: provider,
            tool_client,
            autocompact: Some(Arc::new(|messages: &mut Vec<crate::ChatMessage>| -> bool {
                // Convert enum ChatMessage to context ChatMessage for token estimation.
                let ctx_messages: Vec<cozmio_context::chat_types::ChatMessage> = messages
                    .iter()
                    .map(|m| match m {
                        crate::ChatMessage::System { content } => {
                            cozmio_context::chat_types::ChatMessage {
                                role: "system".to_string(),
                                content: content.clone(),
                                thinking: None,
                                tool_calls: None,
                                images: None,
                            }
                        }
                        crate::ChatMessage::User { content } => {
                            cozmio_context::chat_types::ChatMessage {
                                role: "user".to_string(),
                                content: content.clone(),
                                thinking: None,
                                tool_calls: None,
                                images: None,
                            }
                        }
                        crate::ChatMessage::Assistant {
                            content,
                            tool_calls,
                        } => cozmio_context::chat_types::ChatMessage {
                            role: "assistant".to_string(),
                            content: content.clone().unwrap_or_default(),
                            thinking: None,
                            tool_calls: tool_calls.as_ref().map(|tc| {
                                tc.iter()
                                    .filter_map(|t| serde_json::to_value(t).ok())
                                    .collect()
                            }),
                            images: None,
                        },
                        crate::ChatMessage::ToolResult { content, .. } => {
                            cozmio_context::chat_types::ChatMessage {
                                role: "tool".to_string(),
                                content: content.clone(),
                                thinking: None,
                                tool_calls: None,
                                images: None,
                            }
                        }
                    })
                    .collect();
                let token_usage =
                    cozmio_context::compact::microCompact::estimate_message_tokens(&ctx_messages);
                let model_context_window = 128_000;
                let effective_window = cozmio_context::compact::get_effective_context_window(
                    model_context_window,
                    cozmio_context::compact::MAX_OUTPUT_TOKENS_FOR_SUMMARY,
                    None,
                );
                let auto_threshold =
                    cozmio_context::compact::get_auto_compact_threshold(effective_window);
                cozmio_context::compact::should_auto_compact(
                    token_usage,
                    auto_threshold,
                    effective_window,
                    true,
                    Some("repl_main_thread"),
                    0,
                )
            })),
            microcompact: Some(Arc::new(|messages: &mut Vec<crate::ChatMessage>| -> bool {
                // Convert enum ChatMessage to context ChatMessage for microcompact.
                let mut ctx_messages: Vec<cozmio_context::chat_types::ChatMessage> = messages
                    .iter()
                    .map(|m| match m {
                        crate::ChatMessage::System { content } => {
                            cozmio_context::chat_types::ChatMessage {
                                role: "system".to_string(),
                                content: content.clone(),
                                thinking: None,
                                tool_calls: None,
                                images: None,
                            }
                        }
                        crate::ChatMessage::User { content } => {
                            cozmio_context::chat_types::ChatMessage {
                                role: "user".to_string(),
                                content: content.clone(),
                                thinking: None,
                                tool_calls: None,
                                images: None,
                            }
                        }
                        crate::ChatMessage::Assistant {
                            content,
                            tool_calls,
                        } => cozmio_context::chat_types::ChatMessage {
                            role: "assistant".to_string(),
                            content: content.clone().unwrap_or_default(),
                            thinking: None,
                            tool_calls: tool_calls.as_ref().map(|tc| {
                                tc.iter()
                                    .filter_map(|t| serde_json::to_value(t).ok())
                                    .collect()
                            }),
                            images: None,
                        },
                        crate::ChatMessage::ToolResult { content, .. } => {
                            cozmio_context::chat_types::ChatMessage {
                                role: "tool".to_string(),
                                content: content.clone(),
                                thinking: None,
                                tool_calls: None,
                                images: None,
                            }
                        }
                    })
                    .collect();
                let mc_config = cozmio_context::compact::get_default_time_based_mc_config();
                let now_ms = cozmio_context::model_trace::ModelRunTraceWriter::now_ms();
                let result = cozmio_context::compact::microcompact_messages(
                    &mut ctx_messages,
                    Some("repl_main_thread"),
                    &mc_config,
                    None,
                    now_ms,
                );
                let did_compact = !result.messages.is_empty();
                if did_compact {
                    // Write back the modified messages. Microcompact only
                    // changes tool result content (role stays the same).
                    for (i, ctx_msg) in ctx_messages.into_iter().enumerate() {
                        if let Some(msg) = messages.get_mut(i) {
                            match msg {
                                crate::ChatMessage::ToolResult { content, .. } => {
                                    *content = ctx_msg.content;
                                }
                                _ => {}
                            }
                        }
                    }
                }
                did_compact
            })),
            uuid: default_uuid,
        }
    }
}

// ---------------------------------------------------------------------------
// ChatProvider trait
// ---------------------------------------------------------------------------

use async_trait::async_trait;

/// Chat provider trait for model API calls.
#[async_trait]
pub trait ChatProvider: Send + Sync {
    /// Call the chat API with messages and tools.
    async fn chat(
        &self,
        messages: &[crate::ChatMessage],
        tools: &[crate::ToolCallRequest],
    ) -> Result<crate::ChatMessage, String>;
}

/// No-op chat provider for testing.
pub struct NoopChatProvider;

#[async_trait]
impl ChatProvider for NoopChatProvider {
    async fn chat(
        &self,
        _messages: &[crate::ChatMessage],
        _tools: &[crate::ToolCallRequest],
    ) -> Result<crate::ChatMessage, String> {
        Ok(crate::ChatMessage::Assistant {
            content: Some("Noop response".to_string()),
            tool_calls: None,
        })
    }
}

// ---------------------------------------------------------------------------
// ToolClient trait
// ---------------------------------------------------------------------------

/// Tool client trait for executing tools.
#[async_trait]
pub trait ToolClient: Send + Sync {
    /// Execute a tool by name with the given input.
    async fn execute(
        &self,
        name: &str,
        input: &serde_json::Value,
    ) -> Result<serde_json::Value, String>;
}

/// No-op tool client for testing.
pub struct NoopToolClient;

#[async_trait]
impl ToolClient for NoopToolClient {
    async fn execute(
        &self,
        name: &str,
        _input: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        Ok(serde_json::json!({ "tool": name, "status": "noop" }))
    }
}

// ---------------------------------------------------------------------------
// UUID generator
// ---------------------------------------------------------------------------

/// Default UUID generator using timestamp + counter.
pub fn default_uuid() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let ts = chrono::Utc::now().timestamp_millis();
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("uuid-{:013x}-{:04x}", ts, seq)
}

// ---------------------------------------------------------------------------
// Result types
// ---------------------------------------------------------------------------

/// Result from a model API call.
pub enum CallModelResult {
    Stream(Box<dyn std::any::Any>),
    Error(String),
}

/// Result from a tool execution.
pub struct ToolExecResult {
    pub output: String,
    pub is_error: bool,
}

/// Result from a permission check.
pub enum PermissionResult {
    Allowed,
    Denied { reason: String },
    Ask { message: String },
}
