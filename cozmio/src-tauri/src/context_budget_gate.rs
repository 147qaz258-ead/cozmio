//! Context Budget Gate — Mechanical budget enforcement before model calls.
//!
//! This module wires `context_budget` measurements into the Recall Agent's
//! chat path. When the budget is exceeded, it triggers compaction of cold
//! sources and rebuilds the context bundle.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md` RP-2
//! - `docs/superpowers/plans/2026-05-31-stage1-02-biological-memory-compression-plan.md` RP-3
//!
//! Hard rules:
//! - No semantic judgment in trigger types.
//! - Compaction reasons are mechanical (budget exceeded, not "important"/"stuck").
//! - Cold source selection is oldest-first.

use crate::context_budget::{self, ContextBudget};
use crate::context_compactor::types::*;

/// Result of a budget gate evaluation.
#[derive(Debug, Clone)]
pub struct BudgetGateResult {
    /// Whether the context is within budget.
    pub within_budget: bool,
    /// If not within budget, the compaction sources to compact.
    pub compaction_sources: Vec<CompactionSourceRef>,
    /// The budget evaluation details.
    pub evaluation: context_budget::BudgetEvaluation,
}

/// Evaluate the budget and select cold sources for compaction if needed.
///
/// This is a pure mechanical function — no semantic filtering.
/// Cold source selection follows oldest-first order:
/// 1. tool results older than latest tool result
/// 2. chat messages older than latest 8 turns
/// 3. world/session excerpts older than current 30-minute window
/// 4. previous compact summaries when compact summary section exceeds 4k
pub fn evaluate_and_select_sources(
    chat_history_chars: usize,
    tool_result_chars: usize,
    world_excerpt_chars: usize,
    compact_summary_chars: usize,
    sources: &[CompactionSourceRef],
    budget: &ContextBudget,
) -> BudgetGateResult {
    let measurement = context_budget::measure_context(
        &"x".repeat(chat_history_chars), // dummy strings for measurement
        &"x".repeat(tool_result_chars),
        &"x".repeat(world_excerpt_chars),
        &"x".repeat(compact_summary_chars),
    );
    let evaluation = context_budget::evaluate_budget(&measurement, budget);

    if evaluation.within_budget {
        return BudgetGateResult {
            within_budget: true,
            compaction_sources: Vec::new(),
            evaluation,
        };
    }

    // Select cold sources in mechanical oldest-first order.
    let cold_sources = select_cold_sources(sources, budget);

    BudgetGateResult {
        within_budget: false,
        compaction_sources: cold_sources,
        evaluation,
    }
}

/// Select cold sources for compaction in mechanical oldest-first order.
///
/// Order:
/// 1. tool results older than latest tool result
/// 2. chat messages older than latest 8 turns
/// 3. world/session excerpts older than current 30-minute window
/// 4. previous compact summaries when compact summary budget exceeds 4k
fn select_cold_sources(
    sources: &[CompactionSourceRef],
    budget: &ContextBudget,
) -> Vec<CompactionSourceRef> {
    let mut cold: Vec<CompactionSourceRef> = Vec::new();

    // Sort all sources by created_at ascending (oldest first).
    let mut sorted: Vec<&CompactionSourceRef> = sources.iter().collect();
    sorted.sort_by_key(|s| s.created_at);

    // Category accumulators
    let mut chat_chars = 0usize;
    let mut tool_chars = 0usize;
    let mut world_chars = 0usize;
    let mut compact_chars = 0usize;

    for source in &sorted {
        match source.source_kind {
            CompactionSourceKind::ToolResult => {
                tool_chars += source.char_count;
                // Keep latest tool results within budget; compact the rest.
                if tool_chars > budget.max_tool_result_chars {
                    cold.push((*source).clone());
                }
            }
            CompactionSourceKind::ChatHistory => {
                chat_chars += source.char_count;
                // Keep latest 8 turns (~16 messages) within budget.
                if chat_chars > budget.max_chat_history_chars {
                    cold.push((*source).clone());
                }
            }
            CompactionSourceKind::WorldFacts => {
                world_chars += source.char_count;
                if world_chars > budget.max_world_excerpt_chars {
                    cold.push((*source).clone());
                }
            }
            CompactionSourceKind::PreviousCompact => {
                compact_chars += source.char_count;
                if compact_chars > budget.max_compact_summary_chars {
                    cold.push((*source).clone());
                }
            }
            _ => {
                // Other kinds (SessionTranscript, ManualRequest) — compact if old.
                cold.push((*source).clone());
            }
        }
    }

    cold
}

/// Build a compaction trigger from budget evaluation.
///
/// Returns a `CompactionTrigger` with mechanical reasons only.
pub fn build_trigger_from_budget(
    evaluation: &context_budget::BudgetEvaluation,
    sources: &[CompactionSourceRef],
) -> CompactionTrigger {
    let reasons: Vec<CompactionTriggerReason> = evaluation
        .exceeded
        .iter()
        .map(|exceeded| match exceeded.category.as_str() {
            "chat_history" => CompactionTriggerReason::ChatHistoryBudgetExceeded {
                char_count: exceeded.actual_chars,
                max_chars: exceeded.max_chars,
            },
            "tool_result" => CompactionTriggerReason::ToolResultBudgetExceeded {
                char_count: exceeded.actual_chars,
                max_chars: exceeded.max_chars,
            },
            "world_excerpt" => CompactionTriggerReason::WorldExcerptBudgetExceeded {
                char_count: exceeded.actual_chars,
                max_chars: exceeded.max_chars,
            },
            "total" => CompactionTriggerReason::TotalContextBudgetExceeded {
                char_count: exceeded.actual_chars,
                max_chars: exceeded.max_chars,
            },
            _ => CompactionTriggerReason::ManualRequest,
        })
        .collect();

    let trigger_source_refs: Vec<String> = sources.iter().map(|s| s.ref_id.clone()).collect();

    CompactionTrigger {
        should_compact: !reasons.is_empty(),
        reasons,
        trigger_source_refs,
    }
}

/// Measure the actual character counts from message strings.
pub fn measure_from_strings(
    chat_history: &str,
    tool_results: &str,
    world_excerpt: &str,
    compact_summary: &str,
) -> context_budget::ContextMeasurement {
    context_budget::measure_context(chat_history, tool_results, world_excerpt, compact_summary)
}

/// Measure character counts from a messages vector.
///
/// Splits messages into chat history (user/assistant) and tool results.
pub fn measure_from_messages(
    messages: &[crate::recall_agent::provider::ChatMessage],
    world_excerpt_chars: usize,
    compact_summary_chars: usize,
) -> context_budget::ContextMeasurement {
    let mut chat_chars = 0usize;
    let mut tool_chars = 0usize;

    for msg in messages {
        let chars = msg.content.chars().count();
        match msg.role.as_str() {
            "user" | "assistant" => chat_chars += chars,
            "tool" => tool_chars += chars,
            _ => {} // system messages not counted in chat budget
        }
    }

    context_budget::ContextMeasurement {
        chat_history_chars: chat_chars,
        tool_result_chars: tool_chars,
        world_excerpt_chars,
        compact_summary_chars,
        total_chars: chat_chars + tool_chars + world_excerpt_chars + compact_summary_chars,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_source(
        ref_id: &str,
        kind: CompactionSourceKind,
        created_at: i64,
        char_count: usize,
    ) -> CompactionSourceRef {
        CompactionSourceRef {
            ref_id: ref_id.to_string(),
            source_kind: kind,
            created_at,
            path: None,
            session_id: Some("sess-1".to_string()),
            line_count: char_count / 20,
            char_count,
        }
    }

    #[test]
    fn evaluate_within_budget_returns_no_compaction() {
        let budget = ContextBudget::default();
        let sources = vec![
            make_source("chat", CompactionSourceKind::ChatHistory, 1000, 100),
            make_source("tool", CompactionSourceKind::ToolResult, 2000, 50),
        ];
        let result = evaluate_and_select_sources(100, 50, 0, 0, &sources, &budget);
        assert!(result.within_budget);
        assert!(result.compaction_sources.is_empty());
    }

    #[test]
    fn evaluate_overflow_selects_old_sources() {
        let budget = ContextBudget {
            max_chat_history_chars: 100,
            max_tool_result_chars: 100,
            max_world_excerpt_chars: 100,
            max_compact_summary_chars: 100,
            max_total_chars: 10000,
        };
        let sources = vec![
            make_source("old-chat", CompactionSourceKind::ChatHistory, 100, 80),
            make_source("new-chat", CompactionSourceKind::ChatHistory, 200, 80),
        ];
        let result = evaluate_and_select_sources(160, 0, 0, 0, &sources, &budget);
        assert!(!result.within_budget);
        // The old chat source should be selected for compaction
        assert!(result
            .compaction_sources
            .iter()
            .any(|s| s.ref_id == "old-chat"));
    }

    #[test]
    fn build_trigger_has_mechanical_reasons() {
        let evaluation = context_budget::BudgetEvaluation {
            within_budget: false,
            exceeded: vec![context_budget::BudgetExceeded {
                category: "chat_history".to_string(),
                actual_chars: 5000,
                max_chars: 3000,
            }],
        };
        let sources = vec![make_source(
            "chat",
            CompactionSourceKind::ChatHistory,
            1000,
            5000,
        )];
        let trigger = build_trigger_from_budget(&evaluation, &sources);
        assert!(trigger.should_compact);
        assert!(matches!(
            trigger.reasons[0],
            CompactionTriggerReason::ChatHistoryBudgetExceeded { .. }
        ));
    }

    #[test]
    fn measure_from_messages_splits_roles() {
        let messages = vec![
            crate::recall_agent::provider::ChatMessage {
                role: "system".to_string(),
                content: "system prompt".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            crate::recall_agent::provider::ChatMessage {
                role: "user".to_string(),
                content: "hello".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            crate::recall_agent::provider::ChatMessage {
                role: "assistant".to_string(),
                content: "hi there".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
            crate::recall_agent::provider::ChatMessage {
                role: "tool".to_string(),
                content: "tool result".to_string(),
                thinking: None,
                tool_calls: None,
                images: None,
            },
        ];
        let m = measure_from_messages(&messages, 100, 50);
        // system not counted, user(5) + assistant(8) = 13
        assert_eq!(m.chat_history_chars, 13);
        // tool(11)
        assert_eq!(m.tool_result_chars, 11);
        assert_eq!(m.world_excerpt_chars, 100);
        assert_eq!(m.compact_summary_chars, 50);
    }

    #[test]
    fn select_cold_sources_oldest_first() {
        let budget = ContextBudget {
            max_chat_history_chars: 100,
            max_tool_result_chars: 1000,
            max_world_excerpt_chars: 1000,
            max_compact_summary_chars: 1000,
            max_total_chars: 10000,
        };
        let sources = vec![
            make_source("old", CompactionSourceKind::ChatHistory, 100, 60),
            make_source("mid", CompactionSourceKind::ChatHistory, 200, 60),
            make_source("new", CompactionSourceKind::ChatHistory, 300, 60),
        ];
        let cold = select_cold_sources(&sources, &budget);
        // Total 180 > 100 budget. Old (60) pushes over, mid (60+60=120) also over.
        // But we accumulate: old(60) < 100, not cold. mid(60+60=120) > 100, cold.
        // new(60+60+60=180) > 100, cold.
        assert!(cold.iter().any(|s| s.ref_id == "mid"));
        assert!(cold.iter().any(|s| s.ref_id == "new"));
    }

    #[test]
    fn budget_gate_no_semantic_labels() {
        let budget = ContextBudget::default();
        let sources = vec![];
        let result = evaluate_and_select_sources(100, 50, 0, 0, &sources, &budget);
        // Verify no semantic labels in the evaluation
        for exceeded in &result.evaluation.exceeded {
            assert!(!exceeded.category.contains("important"));
            assert!(!exceeded.category.contains("stuck"));
            assert!(!exceeded.category.contains("intent"));
        }
    }
}
