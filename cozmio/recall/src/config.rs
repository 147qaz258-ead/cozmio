//! Query loop configuration.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Configuration for the agent query loop.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryConfig {
    /// Maximum number of tool-use turns per query.
    pub max_turns: u32,
    /// Model to use for this query.
    pub model: String,
    /// Whether extended thinking is enabled.
    pub thinking_enabled: bool,
    /// Thinking budget in tokens.
    pub thinking_budget: Option<u32>,
    /// Maximum output tokens per model call.
    pub max_output_tokens: u32,
    /// Whether to use streaming tool execution.
    pub streaming_tool_execution: bool,
    /// System prompt for the query.
    pub system_prompt: Option<String>,
    /// Context summary (from previous compaction).
    pub context_summary: Option<String>,
    /// Permission mode (e.g., "auto", "ask", "bypass").
    pub permission_mode: String,
    /// Query timeout.
    #[serde(skip)]
    pub timeout: Option<Duration>,
}

impl Default for QueryConfig {
    fn default() -> Self {
        Self {
            max_turns: 50,
            model: "default".to_string(),
            thinking_enabled: false,
            thinking_budget: None,
            max_output_tokens: 16384,
            streaming_tool_execution: true,
            system_prompt: None,
            context_summary: None,
            permission_mode: "auto".to_string(),
            timeout: None,
        }
    }
}
