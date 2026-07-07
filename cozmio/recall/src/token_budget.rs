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

/// Budget tracker for tracking token usage across the query loop.
#[derive(Debug, Clone, Default)]
pub struct BudgetTracker {
    budget: TokenBudget,
}

/// Create a new budget tracker.
pub fn create_budget_tracker() -> BudgetTracker {
    BudgetTracker::default()
}

impl BudgetTracker {
    /// Check if the budget is exhausted.
    pub fn check_budget(&self) -> BudgetStatus {
        if self.budget.should_compact() {
            BudgetStatus::NearLimit {
                remaining: self.budget.remaining(),
            }
        } else {
            BudgetStatus::Ok {
                remaining: self.budget.remaining(),
            }
        }
    }

    /// Record token usage.
    pub fn record_usage(&mut self, prompt_tokens: u32, completion_tokens: u32) {
        self.budget.record_usage(prompt_tokens + completion_tokens);
    }

    /// Get current budget.
    pub fn budget(&self) -> &TokenBudget {
        &self.budget
    }

    /// Get mutable budget.
    pub fn budget_mut(&mut self) -> &mut TokenBudget {
        &mut self.budget
    }
}

/// Budget check result.
#[derive(Debug, Clone)]
pub enum BudgetStatus {
    /// Budget is ok, plenty of tokens remaining.
    Ok { remaining: u32 },
    /// Budget is near limit, consider compacting.
    NearLimit { remaining: u32 },
    /// Budget is exhausted, must compact or stop.
    Exhausted,
}

/// Check if token budget allows continuing.
pub fn check_token_budget(tracker: &BudgetTracker) -> bool {
    match tracker.check_budget() {
        BudgetStatus::Exhausted => false,
        _ => true,
    }
}
