#![allow(unused, dead_code, non_snake_case)]
//! Streaming tool executor types and state tracking.
//!
//! Translated from claude-code `StreamingToolExecutor.ts` (TrackedTool,
//! ToolStatus, and the StreamingToolExecutor struct definition).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use super::tool_execution::MessageUpdateLazy;
use super::tool_orchestration::ToolUseBlock;
use crate::tool_context::ToolUseContext;
use crate::tool_def::ToolDef;

// ---------------------------------------------------------------------------
// ToolStatus
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolStatus {
    Queued,
    Executing,
    Completed,
    Yielded,
}

// ---------------------------------------------------------------------------
// TrackedTool
// ---------------------------------------------------------------------------

pub struct TrackedTool {
    pub id: String,
    pub block: ToolUseBlock,
    pub status: ToolStatus,
    pub is_concurrency_safe: bool,
    /// Collected result messages.
    pub results: Vec<Value>,
    /// Progress messages stored separately and yielded immediately.
    pub pending_progress: Vec<Value>,
    /// Context modifiers from tool execution.
    pub context_modifiers: Vec<Box<dyn Fn(&ToolUseContext) -> ToolUseContext + Send + Sync>>,
}

impl std::fmt::Debug for TrackedTool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TrackedTool")
            .field("id", &self.id)
            .field("block", &self.block)
            .field("status", &self.status)
            .field("is_concurrency_safe", &self.is_concurrency_safe)
            .field("results_len", &self.results.len())
            .field("pending_progress_len", &self.pending_progress.len())
            .field("context_modifiers_len", &self.context_modifiers.len())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// MessageUpdate (yielded by the executor)
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct StreamingMessageUpdate {
    pub message: Option<Value>,
    pub new_context: ToolUseContext,
}

// ---------------------------------------------------------------------------
// StreamingToolExecutor
// ---------------------------------------------------------------------------

/// Executes tools as they stream in with concurrency control.
///
/// - Concurrent-safe tools can execute in parallel with other concurrent-safe
///   tools.
/// - Non-concurrent tools must execute alone (exclusive access).
/// - Results are buffered and emitted in the order tools were received.
pub struct StreamingToolExecutor {
    pub(crate) tools: Arc<Mutex<Vec<TrackedTool>>>,
    pub(crate) tool_use_context: Arc<Mutex<ToolUseContext>>,
    pub(crate) has_errored: Arc<Mutex<bool>>,
    pub(crate) errored_tool_description: Arc<Mutex<String>>,
    pub(crate) discarded: Arc<Mutex<bool>>,
    tool_definitions: Vec<&'static dyn ToolDef>,
}

impl StreamingToolExecutor {
    pub fn new(
        tool_definitions: Vec<&'static dyn ToolDef>,
        tool_use_context: ToolUseContext,
    ) -> Self {
        Self {
            tools: Arc::new(Mutex::new(Vec::new())),
            tool_use_context: Arc::new(Mutex::new(tool_use_context)),
            has_errored: Arc::new(Mutex::new(false)),
            errored_tool_description: Arc::new(Mutex::new(String::new())),
            discarded: Arc::new(Mutex::new(false)),
            tool_definitions,
        }
    }

    /// Discards all pending and in-progress tools. Called when streaming
    /// fallback occurs.
    pub async fn discard(&self) {
        *self.discarded.lock().await = true;
    }

    /// Add a tool to the execution queue.
    pub async fn add_tool(&self, block: &ToolUseBlock) {
        let tool_def = self.find_tool_by_name(&block.name);

        if tool_def.is_none() {
            let mut tools = self.tools.lock().await;
            tools.push(TrackedTool {
                id: block.id.clone(),
                block: block.clone(),
                status: ToolStatus::Completed,
                is_concurrency_safe: true,
                pending_progress: Vec::new(),
                results: vec![tool_not_found_message(&block.name, &block.id)],
                context_modifiers: Vec::new(),
            });
            return;
        }

        let is_concurrency_safe = tool_def
            .map(|t| t.is_concurrency_safe_input(&block.input))
            .unwrap_or(false);

        let mut tools = self.tools.lock().await;
        tools.push(TrackedTool {
            id: block.id.clone(),
            block: block.clone(),
            status: ToolStatus::Queued,
            is_concurrency_safe,
            pending_progress: Vec::new(),
            results: Vec::new(),
            context_modifiers: Vec::new(),
        });
    }

    /// Check if a tool can execute based on current concurrency state.
    pub async fn can_execute_tool(&self, is_concurrency_safe: bool) -> bool {
        let tools = self.tools.lock().await;
        let executing: Vec<&TrackedTool> = tools
            .iter()
            .filter(|t| t.status == ToolStatus::Executing)
            .collect();
        executing.is_empty()
            || (is_concurrency_safe && executing.iter().all(|t| t.is_concurrency_safe))
    }

    /// Get any completed results that haven't been yielded yet.
    pub async fn get_completed_results(&self) -> Vec<StreamingMessageUpdate> {
        let mut results = Vec::new();
        if *self.discarded.lock().await {
            return results;
        }

        let mut tools = self.tools.lock().await;
        let ctx = self.tool_use_context.lock().await.clone();

        for tool in tools.iter_mut() {
            // Always yield pending progress messages immediately.
            while !tool.pending_progress.is_empty() {
                let progress = tool.pending_progress.remove(0);
                results.push(StreamingMessageUpdate {
                    message: Some(progress),
                    new_context: ctx.clone(),
                });
            }

            if tool.status == ToolStatus::Yielded {
                continue;
            }

            if tool.status == ToolStatus::Completed {
                tool.status = ToolStatus::Yielded;
                for msg in &tool.results {
                    results.push(StreamingMessageUpdate {
                        message: Some(msg.clone()),
                        new_context: ctx.clone(),
                    });
                }
            } else if tool.status == ToolStatus::Executing && !tool.is_concurrency_safe {
                break;
            }
        }

        results
    }

    /// Check if there are any completed results ready to yield.
    pub async fn has_completed_results(&self) -> bool {
        let tools = self.tools.lock().await;
        tools.iter().any(|t| t.status == ToolStatus::Completed)
    }

    /// Check if there are any tools still executing.
    pub async fn has_executing_tools(&self) -> bool {
        let tools = self.tools.lock().await;
        tools.iter().any(|t| t.status == ToolStatus::Executing)
    }

    /// Check if there are any unfinished tools.
    pub async fn has_unfinished_tools(&self) -> bool {
        let tools = self.tools.lock().await;
        tools.iter().any(|t| t.status != ToolStatus::Yielded)
    }

    /// Get the current tool use context (may have been modified).
    pub async fn get_updated_context(&self) -> ToolUseContext {
        self.tool_use_context.lock().await.clone()
    }

    // -----------------------------------------------------------------------
    // Internal helpers
    // -----------------------------------------------------------------------

    pub(crate) fn find_tool_by_name(&self, name: &str) -> Option<&dyn ToolDef> {
        self.tool_definitions
            .iter()
            .find(|t| t.name() == name)
            .copied()
    }
}

// ---------------------------------------------------------------------------
// Message builders
// ---------------------------------------------------------------------------

fn tool_not_found_message(tool_name: &str, tool_use_id: &str) -> Value {
    serde_json::json!({
        "type": "user",
        "content": [{
            "type": "tool_result",
            "content": format!("<tool_use_error>Error: No such tool available: {}</tool_use_error>", tool_name),
            "is_error": true,
            "tool_use_id": tool_use_id,
        }],
        "toolUseResult": format!("Error: No such tool available: {}", tool_name),
    })
}
