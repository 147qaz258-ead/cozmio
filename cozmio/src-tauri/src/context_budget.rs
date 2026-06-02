//! Context Budget Policy — Mechanical budget management for context bundles.
//!
//! This module defines the budget limits for different parts of the context
//! bundle (chat history, tool results, world excerpts, compact summaries)
//! and provides functions to measure and evaluate whether compaction is needed.
//!
//! All triggers are mechanical budget checks. No semantic filtering of facts.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md`
//! - `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md`

use serde::{Deserialize, Serialize};

/// Budget configuration for context bundles.
///
/// Each field represents a maximum character count for a specific part
/// of the context. When any budget is exceeded, the context compactor
/// should be triggered.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextBudget {
    /// Maximum characters for chat history (user + assistant turns).
    pub max_chat_history_chars: usize,
    /// Maximum characters for tool results (read/grep/glob output).
    pub max_tool_result_chars: usize,
    /// Maximum characters for world excerpts (current.md, days/*.md).
    pub max_world_excerpt_chars: usize,
    /// Maximum characters for compact summaries included in context.
    pub max_compact_summary_chars: usize,
    /// Maximum total characters for the entire context bundle.
    pub max_total_chars: usize,
}

impl Default for ContextBudget {
    fn default() -> Self {
        Self {
            max_chat_history_chars: 32_000,
            max_tool_result_chars: 16_000,
            max_world_excerpt_chars: 8_000,
            max_compact_summary_chars: 4_000,
            max_total_chars: 64_000,
        }
    }
}

/// Measurement of actual character counts in a context bundle.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextMeasurement {
    /// Characters in chat history.
    pub chat_history_chars: usize,
    /// Characters in tool results.
    pub tool_result_chars: usize,
    /// Characters in world excerpts.
    pub world_excerpt_chars: usize,
    /// Characters in compact summaries.
    pub compact_summary_chars: usize,
    /// Total characters across all parts.
    pub total_chars: usize,
}

/// Result of a budget evaluation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BudgetEvaluation {
    /// Whether the budget is within limits.
    pub within_budget: bool,
    /// Which budget categories are exceeded.
    pub exceeded: Vec<BudgetExceeded>,
}

/// A specific budget category that was exceeded.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct BudgetExceeded {
    /// The category name.
    pub category: String,
    /// Actual character count.
    pub actual_chars: usize,
    /// Budget limit.
    pub max_chars: usize,
}

/// Measure the character counts of context bundle components.
pub fn measure_context(
    chat_history: &str,
    tool_results: &str,
    world_excerpt: &str,
    compact_summary: &str,
) -> ContextMeasurement {
    let chat_history_chars = chat_history.chars().count();
    let tool_result_chars = tool_results.chars().count();
    let world_excerpt_chars = world_excerpt.chars().count();
    let compact_summary_chars = compact_summary.chars().count();
    let total_chars = chat_history_chars
        + tool_result_chars
        + world_excerpt_chars
        + compact_summary_chars;

    ContextMeasurement {
        chat_history_chars,
        tool_result_chars,
        world_excerpt_chars,
        compact_summary_chars,
        total_chars,
    }
}

/// Evaluate whether the context measurement is within budget.
///
/// Returns a list of exceeded categories. If the list is empty, the
/// context is within budget.
pub fn evaluate_budget(
    measurement: &ContextMeasurement,
    budget: &ContextBudget,
) -> BudgetEvaluation {
    let mut exceeded = Vec::new();

    if measurement.chat_history_chars > budget.max_chat_history_chars {
        exceeded.push(BudgetExceeded {
            category: "chat_history".to_string(),
            actual_chars: measurement.chat_history_chars,
            max_chars: budget.max_chat_history_chars,
        });
    }
    if measurement.tool_result_chars > budget.max_tool_result_chars {
        exceeded.push(BudgetExceeded {
            category: "tool_result".to_string(),
            actual_chars: measurement.tool_result_chars,
            max_chars: budget.max_tool_result_chars,
        });
    }
    if measurement.world_excerpt_chars > budget.max_world_excerpt_chars {
        exceeded.push(BudgetExceeded {
            category: "world_excerpt".to_string(),
            actual_chars: measurement.world_excerpt_chars,
            max_chars: budget.max_world_excerpt_chars,
        });
    }
    if measurement.compact_summary_chars > budget.max_compact_summary_chars {
        exceeded.push(BudgetExceeded {
            category: "compact_summary".to_string(),
            actual_chars: measurement.compact_summary_chars,
            max_chars: budget.max_compact_summary_chars,
        });
    }
    if measurement.total_chars > budget.max_total_chars {
        exceeded.push(BudgetExceeded {
            category: "total".to_string(),
            actual_chars: measurement.total_chars,
            max_chars: budget.max_total_chars,
        });
    }

    BudgetEvaluation {
        within_budget: exceeded.is_empty(),
        exceeded,
    }
}

/// Suggest which parts of the context to compact first.
///
/// Returns the categories in priority order (highest overflow first).
/// This is a mechanical suggestion — the caller decides what to do.
pub fn compaction_priority(
    measurement: &ContextMeasurement,
    budget: &ContextBudget,
) -> Vec<(&'static str, usize)> {
    let mut overflows: Vec<(&str, usize)> = Vec::new();

    if measurement.chat_history_chars > budget.max_chat_history_chars {
        overflows.push((
            "chat_history",
            measurement.chat_history_chars - budget.max_chat_history_chars,
        ));
    }
    if measurement.tool_result_chars > budget.max_tool_result_chars {
        overflows.push((
            "tool_result",
            measurement.tool_result_chars - budget.max_tool_result_chars,
        ));
    }
    if measurement.world_excerpt_chars > budget.max_world_excerpt_chars {
        overflows.push((
            "world_excerpt",
            measurement.world_excerpt_chars - budget.max_world_excerpt_chars,
        ));
    }
    if measurement.compact_summary_chars > budget.max_compact_summary_chars {
        overflows.push((
            "compact_summary",
            measurement.compact_summary_chars - budget.max_compact_summary_chars,
        ));
    }

    overflows.sort_by(|a, b| b.1.cmp(&a.1));
    overflows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_budget_has_reasonable_limits() {
        let budget = ContextBudget::default();
        assert!(budget.max_chat_history_chars > 0);
        assert!(budget.max_tool_result_chars > 0);
        assert!(budget.max_world_excerpt_chars > 0);
        assert!(budget.max_compact_summary_chars > 0);
        assert!(budget.max_total_chars > 0);
        assert!(budget.max_total_chars >= budget.max_chat_history_chars);
    }

    #[test]
    fn measure_context_counts_chars_correctly() {
        let m = measure_context("hello", "world", "foo", "bar");
        assert_eq!(m.chat_history_chars, 5);
        assert_eq!(m.tool_result_chars, 5);
        assert_eq!(m.world_excerpt_chars, 3);
        assert_eq!(m.compact_summary_chars, 3);
        assert_eq!(m.total_chars, 16);
    }

    #[test]
    fn evaluate_budget_within_limits() {
        let budget = ContextBudget::default();
        let m = measure_context("short", "short", "short", "short");
        let eval = evaluate_budget(&m, &budget);
        assert!(eval.within_budget);
        assert!(eval.exceeded.is_empty());
    }

    #[test]
    fn evaluate_budget_detects_chat_overflow() {
        let budget = ContextBudget {
            max_chat_history_chars: 10,
            ..Default::default()
        };
        let m = measure_context(&"x".repeat(20), "", "", "");
        let eval = evaluate_budget(&m, &budget);
        assert!(!eval.within_budget);
        assert_eq!(eval.exceeded.len(), 1);
        assert_eq!(eval.exceeded[0].category, "chat_history");
    }

    #[test]
    fn evaluate_budget_detects_total_overflow() {
        let budget = ContextBudget {
            max_chat_history_chars: 1000,
            max_tool_result_chars: 1000,
            max_world_excerpt_chars: 1000,
            max_compact_summary_chars: 1000,
            max_total_chars: 10,
        };
        let m = measure_context("aaaa", "bbbb", "cccc", "dddd");
        let eval = evaluate_budget(&m, &budget);
        assert!(!eval.within_budget);
        assert!(eval.exceeded.iter().any(|e| e.category == "total"));
    }

    #[test]
    fn compaction_priority_returns_highest_overflow_first() {
        let budget = ContextBudget {
            max_chat_history_chars: 10,
            max_tool_result_chars: 100,
            max_world_excerpt_chars: 1000,
            max_compact_summary_chars: 1000,
            max_total_chars: 10000,
        };
        let m = measure_context(&"x".repeat(50), &"y".repeat(200), "", "");
        let priority = compaction_priority(&m, &budget);
        assert_eq!(priority.len(), 2);
        assert_eq!(priority[0].0, "tool_result"); // 100 overflow > 40 overflow
        assert_eq!(priority[1].0, "chat_history");
    }

    #[test]
    fn compaction_priority_empty_when_within_budget() {
        let budget = ContextBudget::default();
        let m = measure_context("a", "b", "c", "d");
        let priority = compaction_priority(&m, &budget);
        assert!(priority.is_empty());
    }
}
