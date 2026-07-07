//! Tool orchestration: execution, hooks, streaming, and concurrency.
//!
//! Translated from claude-code TypeScript sources (RP-13).

// Tool execution pipeline (split from 1746-line TS file)
pub mod tool_execution;
pub mod tool_execution_check;
pub mod tool_execution_helpers;
pub mod tool_execution_messages;
pub mod tool_execution_run;
pub mod tool_execution_types;

// MCP server lookup helpers
pub mod mcp_helpers;

// Tool orchestration: batching, serial/concurrent dispatch
pub mod tool_orchestration;

// Streaming tool executor (split from 531-line TS file)
pub mod streaming_executor;
pub mod streaming_executor_ops;

// Tool hooks (split from 651-line TS file)
pub mod tool_hooks;
pub mod tool_hooks_post;
pub mod tool_hooks_pre;
pub mod tool_hooks_resolve;
