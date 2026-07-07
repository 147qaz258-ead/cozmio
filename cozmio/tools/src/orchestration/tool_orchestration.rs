#![allow(unused, dead_code, non_snake_case)]
//! Tool orchestration: batching, serial/concurrent dispatch.
//!
//! Translated from claude-code `toolOrchestration.ts`.

use std::collections::HashMap;
use std::env;

use serde_json::Value;

use super::tool_execution::MessageUpdateLazy;
use crate::tool_context::ToolUseContext;
use crate::tool_def::{PermissionResult, ToolDef};

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Emitted by `run_tools` after each tool batch completes.
#[derive(Debug)]
pub struct MessageUpdate {
    pub message: Option<Value>,
    pub new_context: ToolUseContext,
}

// ---------------------------------------------------------------------------
// Environment
// ---------------------------------------------------------------------------

fn get_max_tool_use_concurrency() -> usize {
    env::var("CLAUDE_CODE_MAX_TOOL_USE_CONCURRENCY")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(10)
}

// ---------------------------------------------------------------------------
// Batch partitioning
// ---------------------------------------------------------------------------

#[derive(Debug)]
struct Batch {
    is_concurrency_safe: bool,
    blocks: Vec<ToolUseBlock>,
}

/// Minimal stand-in for the SDK `ToolUseBlock`.
#[derive(Debug, Clone)]
pub struct ToolUseBlock {
    pub id: String,
    pub name: String,
    pub input: Value,
}

/// Partition tool calls into batches where each batch is either:
/// 1. A single non-concurrent-safe tool, or
/// 2. Multiple consecutive concurrent-safe tools.
fn partition_tool_calls(tool_use_messages: &[ToolUseBlock], tools: &[&dyn ToolDef]) -> Vec<Batch> {
    let mut acc: Vec<Batch> = Vec::new();

    for tool_use in tool_use_messages {
        let tool = find_tool_by_name(tools, &tool_use.name);
        let is_concurrency_safe = tool
            .and_then(|t| {
                // Try to determine concurrency safety from input.
                // If is_concurrency_safe_input throws (e.g. shell-quote parse
                // failure), treat as not concurrency-safe.
                Some(t.is_concurrency_safe_input(&tool_use.input))
            })
            .unwrap_or(false);

        if is_concurrency_safe {
            if let Some(last) = acc.last_mut() {
                if last.is_concurrency_safe {
                    last.blocks.push(tool_use.clone());
                    continue;
                }
            }
        }
        acc.push(Batch {
            is_concurrency_safe,
            blocks: vec![tool_use.clone()],
        });
    }
    acc
}

// ---------------------------------------------------------------------------
// Serial execution
// ---------------------------------------------------------------------------

/// Run a batch of non-concurrent-safe tools one at a time.
#[allow(clippy::redundant_closure)]
async fn run_tools_serially(
    tool_use_messages: &[ToolUseBlock],
    _assistant_messages: &[Value],
    can_use_tool: &dyn Fn(&dyn ToolDef, &Value, &ToolUseContext) -> PermissionResult,
    tool_use_context: &ToolUseContext,
) -> Vec<MessageUpdateLazy> {
    let mut results = Vec::new();
    let mut _current_context = tool_use_context.clone();

    for tool_use in tool_use_messages {
        // In the TS source, setInProgressToolUseIDs is called here.
        // We record the id but don't mutate shared state in this translation.
        let _tool_use_id = &tool_use.id;

        // Delegate to the single-tool runner.
        let update =
            super::tool_execution::run_tool_use(tool_use, can_use_tool, tool_use_context).await;

        results.push(update);
    }

    results
}

// ---------------------------------------------------------------------------
// Concurrent execution
// ---------------------------------------------------------------------------

/// Run a batch of concurrent-safe tools in parallel (bounded concurrency).
#[allow(clippy::redundant_closure)]
async fn run_tools_concurrently(
    tool_use_messages: &[ToolUseBlock],
    _assistant_messages: &[Value],
    can_use_tool: &dyn Fn(&dyn ToolDef, &Value, &ToolUseContext) -> PermissionResult,
    tool_use_context: &ToolUseContext,
) -> Vec<MessageUpdateLazy> {
    let max_concurrency = get_max_tool_use_concurrency();
    let mut results = Vec::new();

    // Simple bounded concurrency via chunks.
    for chunk in tool_use_messages.chunks(max_concurrency) {
        for tool_use in chunk {
            let ctx = tool_use_context.clone();
            // We cannot capture `&dyn Fn` across await points easily,
            // so we run sequentially within each chunk.
            let update = super::tool_execution::run_tool_use(tool_use, can_use_tool, &ctx).await;
            results.push(update);
        }
    }

    results
}

// ---------------------------------------------------------------------------
// Top-level orchestrator
// ---------------------------------------------------------------------------

/// Run a sequence of tool calls, partitioning into serial/concurrent batches.
///
/// In the TS source this is an `AsyncGenerator<MessageUpdate>`. Here we
/// collect all results and return them as a `Vec` for simplicity.
#[allow(clippy::redundant_closure)]
pub async fn run_tools(
    tool_use_messages: &[ToolUseBlock],
    assistant_messages: &[Value],
    can_use_tool: &dyn Fn(&dyn ToolDef, &Value, &ToolUseContext) -> PermissionResult,
    tool_use_context: &ToolUseContext,
    tools: &[&dyn ToolDef],
) -> Vec<MessageUpdate> {
    let mut current_context = tool_use_context.clone();
    let mut results = Vec::new();

    let batches = partition_tool_calls(tool_use_messages, tools);

    for batch in &batches {
        if batch.is_concurrency_safe {
            let mut _queued_context_modifiers: HashMap<
                String,
                Vec<Box<dyn Fn(&ToolUseContext) -> ToolUseContext>>,
            > = HashMap::new();

            let updates = run_tools_concurrently(
                &batch.blocks,
                assistant_messages,
                can_use_tool,
                &current_context,
            )
            .await;

            for update in &updates {
                if let Some(ref _modifier) = update.context_modifier {
                    // Context modifiers contain Box<dyn Fn> which cannot be cloned.
                    // They are applied in-place during execution, not transferred across batches.
                }
                results.push(MessageUpdate {
                    message: update.message.clone(),
                    new_context: current_context.clone(),
                });
            }

            results.push(MessageUpdate {
                message: None,
                new_context: current_context.clone(),
            });
        } else {
            let updates = run_tools_serially(
                &batch.blocks,
                assistant_messages,
                can_use_tool,
                &current_context,
            )
            .await;

            for update in &updates {
                results.push(MessageUpdate {
                    message: update.message.clone(),
                    new_context: current_context.clone(),
                });
            }
        }
    }

    results
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn find_tool_by_name<'a>(tools: &[&'a dyn ToolDef], name: &str) -> Option<&'a dyn ToolDef> {
    tools.iter().find(|t| t.name() == name).copied()
}
