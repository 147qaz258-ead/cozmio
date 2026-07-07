//! Token budget management for the query loop.
//!
//! Tracks token usage and triggers compaction when the context
//! window approaches its limit.

use serde::{Deserialize, Serialize};

/// Token budget for a query session.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenBudget {
    /// Maximum context window tokens.
    pub max_context_tokens: u32,
    /// Tokens used so far.
    pub used_tokens: u32,
    /// Threshold (0.0-1.0) at which to trigger auto-compact.
    pub compact_threshold: f32,
}

impl Default for TokenBudget {
    fn default() -> Self {
        Self {
            max_context_tokens: 200_000,
            used_tokens: 0,
            compact_threshold: 0.8,
        }
    }
}

impl TokenBudget {
    /// Check if auto-compact should be triggered.
    pub fn should_compact(&self) -> bool {
        if self.max_context_tokens == 0 {
            return false;
        }
        let ratio = self.used_tokens as f32 / self.max_context_tokens as f32;
        ratio >= self.compact_threshold
    }

    /// Get remaining tokens.
    pub fn remaining(&self) -> u32 {
        self.max_context_tokens.saturating_sub(self.used_tokens)
    }

    /// Record token usage.
    pub fn record_usage(&mut self, tokens: u32) {
        self.used_tokens += tokens;
    }
}
