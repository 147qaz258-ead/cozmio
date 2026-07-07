//! Mechanical micro-compaction for old tool result messages.

use crate::chat_types::ChatMessage;

#[derive(Debug, Clone, Copy)]
pub struct MicroCompactBudget {
    pub max_tool_result_chars: usize,
    pub keep_recent_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPruneRecord {
    pub index: usize,
    pub original_chars: usize,
}

impl Default for MicroCompactBudget {
    fn default() -> Self {
        Self {
            max_tool_result_chars: 16_000,
            keep_recent_count: 4,
        }
    }
}

pub fn should_trigger_micro_compact(messages: &[ChatMessage], budget: &MicroCompactBudget) -> bool {
    total_tool_result_chars(messages) > budget.max_tool_result_chars
}

pub fn micro_compact(
    messages: &mut [ChatMessage],
    budget: &MicroCompactBudget,
) -> Vec<ToolPruneRecord> {
    let tool_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter_map(|(idx, msg)| (msg.role == "tool").then_some(idx))
        .collect();

    let prune_count = tool_indices.len().saturating_sub(budget.keep_recent_count);
    let mut records = Vec::new();
    for idx in tool_indices.into_iter().take(prune_count) {
        let original_chars = messages[idx].content.chars().count();
        if messages[idx].content.starts_with("[pruned:") {
            continue;
        }
        messages[idx].content = format!(
            "[pruned: tool_result message_index={} original_chars={} - use trace/run log or persisted-output path when available]",
            idx, original_chars
        );
        records.push(ToolPruneRecord {
            index: idx,
            original_chars,
        });
    }
    records
}

fn total_tool_result_chars(messages: &[ChatMessage]) -> usize {
    messages
        .iter()
        .filter(|msg| msg.role == "tool")
        .map(|msg| msg.content.chars().count())
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tool(content: impl Into<String>) -> ChatMessage {
        ChatMessage {
            role: "tool".to_string(),
            content: content.into(),
            thinking: None,
            tool_calls: None,
            images: None,
        }
    }

    fn user(content: impl Into<String>) -> ChatMessage {
        ChatMessage {
            role: "user".to_string(),
            content: content.into(),
            thinking: None,
            tool_calls: None,
            images: None,
        }
    }

    #[test]
    fn micro_compact_no_trigger_when_under_budget() {
        let messages = vec![user("hi"), tool("short")];
        let budget = MicroCompactBudget {
            max_tool_result_chars: 100,
            keep_recent_count: 4,
        };
        assert!(!should_trigger_micro_compact(&messages, &budget));
    }

    #[test]
    fn micro_compact_keeps_recent() {
        let mut messages = vec![
            tool("a".repeat(10)),
            tool("b".repeat(10)),
            tool("c".repeat(10)),
            tool("d".repeat(10)),
            tool("e".repeat(10)),
        ];
        let budget = MicroCompactBudget {
            max_tool_result_chars: 1,
            keep_recent_count: 2,
        };
        let records = micro_compact(&mut messages, &budget);
        assert_eq!(records.len(), 3);
        assert!(messages[0].content.starts_with("[pruned:"));
        assert!(messages[1].content.starts_with("[pruned:"));
        assert!(messages[2].content.starts_with("[pruned:"));
        assert_eq!(messages[3].content, "dddddddddd");
        assert_eq!(messages[4].content, "eeeeeeeeee");
    }

    #[test]
    fn micro_compact_stubs_old() {
        let mut messages = vec![user("hi"), tool("old result"), tool("recent")];
        let budget = MicroCompactBudget {
            max_tool_result_chars: 1,
            keep_recent_count: 1,
        };
        let records = micro_compact(&mut messages, &budget);
        assert_eq!(
            records,
            vec![ToolPruneRecord {
                index: 1,
                original_chars: 10
            }]
        );
        assert!(messages[1].content.contains("original_chars=10"));
        assert_eq!(messages[2].content, "recent");
    }
}
