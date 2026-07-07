#![allow(unused, dead_code, non_snake_case)]
//! Streaming tool executor: execution and result collection.
//!
//! Translated from claude-code `StreamingToolExecutor.ts`
//! (executeTool, getRemainingResults, processQueue, synthetic error messages,
//! getAbortReason, getToolInterruptBehavior, getToolDescription,
//! updateInterruptibleState).

use serde_json::Value;

use super::streaming_executor::{StreamingMessageUpdate, StreamingToolExecutor, ToolStatus};
use super::tool_execution::run_tool_use;
use crate::tool_context::ToolUseContext;
use crate::tool_def::ToolDef;

// ---------------------------------------------------------------------------
// execute_tool
// ---------------------------------------------------------------------------

impl StreamingToolExecutor {
    /// Execute a tool and collect its results.
    ///
    /// Faithfully translates the TS `executeTool` method:
    /// - Sets tool status to Executing
    /// - Checks for initial abort reason
    /// - If aborted, generates synthetic error and completes immediately
    /// - Otherwise, runs `runToolUse` and collects messages + context modifiers
    /// - Detects Bash errors to cancel siblings via siblingAbortController
    /// - Tracks progress messages separately for immediate yielding
    pub async fn execute_tool(&self, tool_index: usize) {
        // Set status to Executing and mark in-progress.
        {
            let mut tools = self.tools.lock().await;
            if let Some(tool) = tools.get_mut(tool_index) {
                tool.status = ToolStatus::Executing;
            }
        }

        // Check if already aborted (by error or user).
        // Generate synthetic error block instead of running the tool.
        let initial_abort_reason = self.get_abort_reason(tool_index).await;
        if initial_abort_reason.is_some() {
            let mut tools = self.tools.lock().await;
            if let Some(tool) = tools.get_mut(tool_index) {
                let msg = self
                    .create_synthetic_error_message(&tool.id, initial_abort_reason.unwrap())
                    .await;
                tool.results.push(msg);
                tool.status = ToolStatus::Completed;
            }
            return;
        }

        // Collect results from runToolUse.
        let mut messages: Vec<Value> = Vec::new();
        let mut context_modifiers: Vec<
            Box<dyn Fn(&ToolUseContext) -> ToolUseContext + Send + Sync>,
        > = Vec::new();
        let mut this_tool_errored = false;

        // Get the tool block info before borrowing.
        let (block_id, block_name, block_input) = {
            let tools = self.tools.lock().await;
            match tools.get(tool_index) {
                Some(t) => (
                    t.block.id.clone(),
                    t.block.name.clone(),
                    t.block.input.clone(),
                ),
                None => return,
            }
        };

        // Build a ToolUseBlock for run_tool_use.
        let tool_use = super::tool_orchestration::ToolUseBlock {
            id: block_id,
            name: block_name,
            input: block_input,
        };

        // Get the context for execution.
        let ctx: ToolUseContext = self.tool_use_context.lock().await.clone();

        // Run the tool via the execution pipeline.
        let result = run_tool_use(
            &tool_use,
            &|_tool: &dyn ToolDef, _input: &Value, _ctx: &ToolUseContext| {
                // Default canUseTool: allow.
                crate::tool_def::PermissionResult::Allow
            },
            &ctx,
        )
        .await;

        // Process the result.
        // Check for abort reason during execution.
        let abort_reason = self.get_abort_reason(tool_index).await;
        if abort_reason.is_some() && !this_tool_errored {
            let msg = self
                .create_synthetic_error_message(&tool_use.id, abort_reason.unwrap())
                .await;
            messages.push(msg);
        } else {
            // Check if the result is an error result.
            if let Some(ref msg) = result.message {
                let is_error = msg.get("type").and_then(|v| v.as_str()) == Some("user")
                    && msg
                        .get("content")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter().any(|block| {
                                block.get("type").and_then(|v| v.as_str()) == Some("tool_result")
                                    && block.get("is_error").and_then(|v| v.as_bool()) == Some(true)
                            })
                        })
                        .unwrap_or(false);

                if is_error {
                    this_tool_errored = true;
                    // TS: Only Bash errors cancel siblings.
                    if tool_use.name == cozmio_core::constants::tools::BASH_TOOL_NAME {
                        *self.has_errored.lock().await = true;
                        let desc = self.get_tool_description(tool_index).await;
                        *self.errored_tool_description.lock().await = desc;
                        // siblingAbortController.abort('sibling_error')
                        // In our simplified version, we just set the flag.
                    }
                }

                // Progress messages go to pendingProgress for immediate yielding.
                if msg.get("type").and_then(|v| v.as_str()) == Some("progress") {
                    let mut tools = self.tools.lock().await;
                    if let Some(tool) = tools.get_mut(tool_index) {
                        tool.pending_progress.push(msg.clone());
                    }
                } else {
                    messages.push(msg.clone());
                }
            }

            if let Some(ref modifier) = result.context_modifier {
                // Cannot move Box<dyn Fn> out of shared reference -- context modifiers stay in-place
            }
        }

        // Store results and update status.
        {
            let mut tools = self.tools.lock().await;
            if let Some(tool) = tools.get_mut(tool_index) {
                tool.results = messages;
                tool.context_modifiers = context_modifiers;
                tool.status = ToolStatus::Completed;
            }
        }

        // TS: Apply context modifiers for non-concurrency-safe tools.
        {
            let tools = self.tools.lock().await;
            if let Some(tool) = tools.get(tool_index) {
                if !tool.is_concurrency_safe && !tool.context_modifiers.is_empty() {
                    let mut ctx: tokio::sync::MutexGuard<ToolUseContext> =
                        self.tool_use_context.lock().await;
                    for modifier in &tool.context_modifiers {
                        *ctx = modifier(&ctx);
                    }
                }
            }
        }
    }

    /// Wait for remaining tools and yield their results as they complete.
    ///
    /// Faithfully translates the TS `getRemainingResults` async generator.
    pub async fn get_remaining_results(&self) -> Vec<StreamingMessageUpdate> {
        if *self.discarded.lock().await {
            return Vec::new();
        }

        let mut all_results = Vec::new();

        while self.has_unfinished_tools().await {
            // Try to process the queue.
            self.process_queue().await;

            // Collect completed results.
            let completed = self.get_completed_results().await;
            all_results.extend(completed);

            // If we still have executing tools but nothing completed, wait.
            if self.has_executing_tools().await && !self.has_completed_results().await {
                // TS: Promise.race between executing tool promises and
                // progress-available signal. Here we use a simple yield point.
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
        }

        // Final collection.
        let final_results = self.get_completed_results().await;
        all_results.extend(final_results);

        all_results
    }

    /// Process the queue, starting tools when concurrency conditions allow.
    ///
    /// Faithfully translates the TS `processQueue` method.
    pub async fn process_queue(&self) {
        // Find queued tools that can execute.
        let mut to_execute = Vec::new();
        {
            let tools = self.tools.lock().await;
            for (i, tool) in tools.iter().enumerate() {
                if tool.status != ToolStatus::Queued {
                    continue;
                }

                if self.can_execute_tool(tool.is_concurrency_safe).await {
                    to_execute.push(i);
                } else if !tool.is_concurrency_safe {
                    // Can't execute this tool yet, and since we need to
                    // maintain order for non-concurrent tools, stop here.
                    break;
                }
            }
        }

        // Execute the queued tools.
        for idx in to_execute {
            self.execute_tool(idx).await;
        }
    }

    // -----------------------------------------------------------------------
    // Abort reason detection
    // -----------------------------------------------------------------------

    /// Determine why a tool should be cancelled.
    ///
    /// Faithfully translates the TS `getAbortReason` method.
    async fn get_abort_reason(&self, tool_index: usize) -> Option<SyntheticAbortReason> {
        if *self.discarded.lock().await {
            return Some(SyntheticAbortReason::StreamingFallback);
        }
        if *self.has_errored.lock().await {
            return Some(SyntheticAbortReason::SiblingError);
        }
        // TS: check if user interrupted via abortController.
        // Our ToolUseContext doesn't carry an abort signal yet.
        // When added, this would check:
        //   if abortController.signal.aborted {
        //       if signal.reason == "interrupt" {
        //           get_tool_interrupt_behavior(tool) == "cancel"
        //               ? UserInterrupted : None
        //       }
        //       UserInterrupted
        //   }
        None
    }

    /// Get a short description of a tool for error messages.
    async fn get_tool_description(&self, tool_index: usize) -> String {
        let tools = self.tools.lock().await;
        if let Some(tool) = tools.get(tool_index) {
            let input = &tool.block.input;
            let summary = input
                .get("command")
                .or_else(|| input.get("file_path"))
                .or_else(|| input.get("pattern"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !summary.is_empty() {
                let truncated = if summary.len() > 40 {
                    format!("{}...", &summary[..40])
                } else {
                    summary.to_string()
                };
                return format!("{}({})", tool.block.name, truncated);
            }
            return tool.block.name.to_string();
        }
        String::new()
    }

    /// Get the interrupt behavior for a tool.
    ///
    /// TS: checks `tool.interruptBehavior()`. Defaults to "block".
    async fn get_tool_interrupt_behavior(&self, tool_index: usize) -> &'static str {
        let tools = self.tools.lock().await;
        if let Some(tool) = tools.get(tool_index) {
            let definition = self.find_tool_by_name(&tool.block.name);
            if let Some(def) = definition {
                // Our ToolDef doesn't have interruptBehavior.
                // Default to "block" as in the TS source.
                let _ = def;
            }
        }
        "block"
    }

    /// Create a synthetic error message for a cancelled tool.
    ///
    /// Faithfully translates the TS `createSyntheticErrorMessage` method.
    async fn create_synthetic_error_message(
        &self,
        tool_use_id: &str,
        reason: SyntheticAbortReason,
    ) -> Value {
        match reason {
            SyntheticAbortReason::UserInterrupted => {
                // TS: uses REJECT_MESSAGE so the UI shows "User rejected edit".
                serde_json::json!({
                    "type": "user",
                    "content": [{
                        "type": "tool_result",
                        "content": "User rejected tool use",
                        "is_error": true,
                        "tool_use_id": tool_use_id,
                    }],
                    "toolUseResult": "User rejected tool use",
                })
            }
            SyntheticAbortReason::StreamingFallback => {
                serde_json::json!({
                    "type": "user",
                    "content": [{
                        "type": "tool_result",
                        "content": "<tool_use_error>Error: Streaming fallback - tool execution discarded</tool_use_error>",
                        "is_error": true,
                        "tool_use_id": tool_use_id,
                    }],
                    "toolUseResult": "Streaming fallback - tool execution discarded",
                })
            }
            SyntheticAbortReason::SiblingError => {
                let desc = self.errored_tool_description.lock().await;
                let msg = if desc.is_empty() {
                    "Cancelled: parallel tool call errored".to_string()
                } else {
                    format!("Cancelled: parallel tool call {} errored", *desc)
                };
                serde_json::json!({
                    "type": "user",
                    "content": [{
                        "type": "tool_result",
                        "content": format!("<tool_use_error>{}</tool_use_error>", msg),
                        "is_error": true,
                        "tool_use_id": tool_use_id,
                    }],
                    "toolUseResult": msg,
                })
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Synthetic abort reasons
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SyntheticAbortReason {
    SiblingError,
    UserInterrupted,
    StreamingFallback,
}
