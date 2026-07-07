//! Agent query loop: the core orchestration engine.
//!
//! The query loop is an async generator that:
//! 1. Calls the model with the current conversation + tools
//! 2. Parses tool_use blocks from the response
//! 3. Executes tools (concurrently for read-only, serially for writes)
//! 4. Feeds tool results back to the model
//! 5. Repeats until the model stops requesting tools

pub mod config;
pub mod deps;
pub mod query_loop;
pub mod api_auth;
pub mod api_handlers;
pub mod api_server;
pub mod api_tool_registry;
pub mod api_tools;
pub mod stop_hooks;
pub mod stop_hooks_pipeline;
pub mod stop_hooks_stubs;
pub mod token_budget;

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// Re-export query_loop function
pub use query_loop::{query_loop, query_loop_streaming, Terminal, ContinueReason};

// ---------------------------------------------------------------------------
// Stream events (yielded from the query loop)
// ---------------------------------------------------------------------------

/// Events yielded by the query loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum StreamEvent {
    /// Model is producing text output.
    AssistantContent { text: String },
    /// Model is thinking (extended thinking mode).
    AssistantThinking { text: String },
    /// Model requests a tool call.
    ToolUse {
        id: String,
        name: String,
        input: serde_json::Value,
    },
    /// Tool execution result.
    ToolResult {
        id: String,
        output: String,
        is_error: bool,
    },
    /// Context was compacted.
    Compacted { summary: String },
    /// Query loop ended.
    EndTurn { reason: EndReason },
    /// Error occurred.
    Error { message: String },
}

/// Why the query loop ended.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    /// Model produced a final text response without tool calls.
    EndTurn,
    /// Maximum turns reached.
    MaxTurns,
    /// Context window exhausted.
    ContextExhausted,
    /// User cancelled.
    Cancelled,
    /// Error.
    Error,
}

// ---------------------------------------------------------------------------
// Query loop state
// ---------------------------------------------------------------------------

/// Mutable state carried across loop iterations.
#[derive(Debug, Clone)]
pub struct QueryState {
    /// Conversation messages.
    pub messages: Vec<ChatMessage>,
    /// Current turn count.
    pub turn_count: u32,
    /// Maximum turns allowed.
    pub max_turns: u32,
    /// Whether the loop should continue.
    pub should_continue: bool,
}

/// A single chat message.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "role", rename_all = "snake_case")]
pub enum ChatMessage {
    System { content: String },
    User { content: String },
    Assistant {
        content: Option<String>,
        tool_calls: Option<Vec<ToolCallRequest>>,
    },
    ToolResult {
        tool_call_id: String,
        content: String,
        is_error: bool,
    },
}

/// A tool call request from the model.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolCallRequest {
    pub id: String,
    pub name: String,
    pub input: serde_json::Value,
}

impl Default for QueryState {
    fn default() -> Self {
        Self {
            messages: Vec::new(),
            turn_count: 0,
            max_turns: 50,
            should_continue: true,
        }
    }
}