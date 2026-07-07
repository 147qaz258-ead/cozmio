//! Agent query loop: the core orchestration engine.
//!
//! The query loop is an async generator that:
//! 1. Calls the model with the current conversation + tools
//! 2. Parses tool_use blocks from the response
//! 3. Executes tools (concurrently for read-only, serially for writes)
//! 4. Feeds tool results back to the model
//! 5. Repeats until the model stops requesting tools

// Core modules
pub mod config;
pub mod deps;
pub mod query_loop;
pub mod token_budget;

// API modules
pub mod api_auth;
pub mod api_handlers;
pub mod api_server;
pub mod api_tool_registry;
pub mod api_tools;

// Stop hooks
pub mod stop_hooks;
pub mod stop_hooks_pipeline;
pub mod stop_hooks_stubs;

// Reactor context (RP-4)
pub mod reactor_context;

// Compaction policy and trace (RP-9)
pub mod compaction_policy;

// Core runtime modules (referenced by reactor_context.rs and api_*.rs)
pub mod commands;
mod inbox;
pub mod mailbox;
pub mod paths;
pub mod provider;
pub mod raw_chunk;
pub mod reactor;
pub mod runtime;
pub mod runtime_event;
pub mod tool_client;
pub mod trace;
pub mod warmup;

// Session lifecycle and supporting modules
pub mod context_bundle;
mod context_spine;
#[cfg(test)]
mod memory_extraction;
pub mod perception;
pub mod perception_tiers;
pub mod runtime_context;
pub mod session;
pub mod session_store;

// ---------------------------------------------------------------------------
// Re-exports from modules
// ---------------------------------------------------------------------------

// Re-export query_loop function and types
pub use query_loop::{query_loop, query_loop_streaming, ContinueReason, Terminal};

// Re-export config types
pub use config::QueryConfig;

// Re-export deps types
pub use deps::{ChatProvider, NoopChatProvider, NoopToolClient, QueryDeps, ToolClient};

// Re-export token budget types
pub use token_budget::{BudgetStatus, BudgetTracker, TokenBudget};

// ---------------------------------------------------------------------------
// Stream events (yielded from the query loop)
// ---------------------------------------------------------------------------

use serde::{Deserialize, Serialize};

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
    System {
        content: String,
    },
    User {
        content: String,
    },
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

// ---------------------------------------------------------------------------
// Trait definitions for ReactorContext dependency injection
// ---------------------------------------------------------------------------

use async_trait::async_trait;

/// Tool registry trait for looking up and executing tools.
#[async_trait]
pub trait ToolRegistry: Send + Sync {
    fn list_tools(&self) -> Vec<ToolCallRequest>;
    async fn execute_tool(&self, name: &str, input: &serde_json::Value) -> Result<String, String>;
}

/// Permission checker trait for tool access control.
pub trait PermissionChecker: Send + Sync {
    fn check(&self, tool_name: &str, input: &serde_json::Value) -> bool;
}

/// Perception reader trait for screen/capture data.
pub trait PerceptionReader: Send + Sync {
    fn read_perception(&self) -> Result<String, String>;
}

/// Memory reader trait for recall/retrieval.
pub trait MemoryReader: Send + Sync {
    fn read_memory(&self, query: &str) -> Result<String, String>;
}

/// Context builder trait for assembling the system prompt.
pub trait ContextBuilder: Send + Sync {
    fn build_context(&self) -> Result<String, String>;
}

/// Trace writer trait for JSONL diagnostic trace.
pub trait TraceWriter: Send + Sync {
    fn write_event(&self, event: &str) -> Result<(), String>;
}

/// Hook executor trait for pre/post tool hooks.
#[async_trait]
pub trait HookExecutor: Send + Sync {
    async fn execute_pre_hook(&self, tool_name: &str, input: &serde_json::Value) -> bool;
    async fn execute_post_hook(&self, tool_name: &str, output: &str) -> String;
}

// ---------------------------------------------------------------------------
// Noop implementations for builder defaults
// ---------------------------------------------------------------------------

pub struct NoopToolRegistry;
pub struct NoopPermissionChecker;
pub struct NoopPerceptionReader;
pub struct NoopMemoryReader;
pub struct NoopContextBuilder;
pub struct NoopTraceWriter;
pub struct NoopHookExecutor;

#[async_trait]
impl ToolRegistry for NoopToolRegistry {
    fn list_tools(&self) -> Vec<ToolCallRequest> {
        vec![]
    }
    async fn execute_tool(
        &self,
        _name: &str,
        _input: &serde_json::Value,
    ) -> Result<String, String> {
        Err("no tool registry configured".to_string())
    }
}

impl PermissionChecker for NoopPermissionChecker {
    fn check(&self, _tool_name: &str, _input: &serde_json::Value) -> bool {
        true
    }
}

impl PerceptionReader for NoopPerceptionReader {
    fn read_perception(&self) -> Result<String, String> {
        Ok(String::new())
    }
}

impl MemoryReader for NoopMemoryReader {
    fn read_memory(&self, _query: &str) -> Result<String, String> {
        Ok(String::new())
    }
}

impl ContextBuilder for NoopContextBuilder {
    fn build_context(&self) -> Result<String, String> {
        Ok(String::new())
    }
}

impl TraceWriter for NoopTraceWriter {
    fn write_event(&self, _event: &str) -> Result<(), String> {
        Ok(())
    }
}

#[async_trait]
impl HookExecutor for NoopHookExecutor {
    async fn execute_pre_hook(&self, _tool_name: &str, _input: &serde_json::Value) -> bool {
        true
    }
    async fn execute_post_hook(&self, _tool_name: &str, output: &str) -> String {
        output.to_string()
    }
}
