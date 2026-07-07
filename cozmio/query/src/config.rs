//! Query loop configuration.

use serde::{Deserialize, Serialize};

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
        }
    }
}
