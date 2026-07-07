//! Message grouping by API round boundaries.
//!
//! Groups messages at API-round boundaries: one group per API round-trip.
//! A boundary fires when a NEW assistant response begins (different
//! message.id from the prior assistant). For well-formed conversations
//! this is an API-safe split point — the API contract requires every
//! tool_use to be resolved before the next assistant turn.
//!
//! Translated from the TS reference `grouping.ts`.

use crate::chat_types::ChatMessage;

/// A group of messages belonging to a single API round-trip.
#[derive(Debug, Clone)]
pub struct MessageGroup {
    pub messages: Vec<usize>, // indices into the original message array
}

/// Group messages by API round boundaries.
///
/// A boundary fires when a new assistant message appears with a different
/// tool_calls or content structure than the previous one (indicating a new
/// API round). In Cozmio's simplified message model, we detect this by
/// tracking assistant message indices.
///
/// This replaces the prior human-turn grouping with finer-grained API-round
/// grouping, allowing reactive compact to operate on single-prompt agentic
/// sessions where the entire workload is one human turn.
pub fn group_messages_by_api_round(messages: &[ChatMessage]) -> Vec<MessageGroup> {
    let mut groups: Vec<MessageGroup> = Vec::new();
    let mut current_indices: Vec<usize> = Vec::new();
    let mut last_was_assistant = false;

    for (i, msg) in messages.iter().enumerate() {
        if msg.role == "assistant" {
            // New boundary: if we've seen an assistant before and have
            // accumulated messages, start a new group.
            if last_was_assistant && !current_indices.is_empty() {
                groups.push(MessageGroup { messages: current_indices });
                current_indices = Vec::new();
            }
            current_indices.push(i);
            last_was_assistant = true;
        } else {
            current_indices.push(i);
            if msg.role == "user" {
                // Tool results follow assistant; user message starts a new
                // turn but stays in the same group until the next assistant.
                last_was_assistant = false;
            }
        }
    }

    if !current_indices.is_empty() {
        groups.push(MessageGroup { messages: current_indices });
    }

    // If we ended up with zero groups (all system messages), return one group.
    if groups.is_empty() && !messages.is_empty() {
        groups.push(MessageGroup {
            messages: (0..messages.len()).collect(),
        });
    }

    groups
}

/// Count the number of API rounds (groups) in a message list.
pub fn count_api_rounds(messages: &[ChatMessage]) -> usize {
    group_messages_by_api_round(messages).len()
}

/// Estimate token count for a slice of messages.
fn estimate_tokens_for_messages(messages: &[ChatMessage]) -> usize {
    messages.iter().map(|m| m.content.chars().count().div_ceil(4)).sum()
}

/// Select which groups to drop for PTL (prompt-too-long) retry.
///
/// Drops the oldest groups until the estimated token gap is covered.
/// Returns the indices of groups to drop, or None if nothing can be dropped.
pub fn select_groups_to_drop(
    messages: &[ChatMessage],
    groups: &[MessageGroup],
    token_gap: usize,
) -> Option<Vec<usize>> {
    if groups.len() < 2 {
        return None;
    }

    let mut acc = 0usize;
    let mut drop_count = 0;

    for (gi, group) in groups.iter().enumerate() {
        let group_tokens: usize = group.messages.iter()
            .filter_map(|&idx| messages.get(idx))
            .map(|m| m.content.chars().count().div_ceil(4))
            .sum();
        acc += group_tokens;
        drop_count = gi + 1;
        if acc >= token_gap {
            break;
        }
    }

    // Keep at least one group.
    drop_count = std::cmp::min(drop_count, groups.len() - 1);
    if drop_count < 1 {
        None
    } else {
        Some((0..drop_count).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }
    }

    #[test]
    fn single_round_no_split() {
        let messages = vec![
            msg("user", "hello"),
            msg("assistant", "hi"),
        ];
        let groups = group_messages_by_api_round(&messages);
        assert_eq!(groups.len(), 1);
    }

    #[test]
    fn multiple_rounds_split() {
        let messages = vec![
            msg("user", "q1"),
            msg("assistant", "a1"),
            msg("user", "q2"),
            msg("assistant", "a2"),
        ];
        let groups = group_messages_by_api_round(&messages);
        // Two API rounds: [q1, a1] and [assistant a2 (new boundary), q2 before it]
        // Actually with our logic: q1 -> current=[0], a1 -> current=[0,1]
        // q2 -> current=[0,1,2], a2 -> boundary! push [0,1,2], new=[3]
        // Final: push [3] => groups = [[0,1,2], [3]]
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn tool_results_stay_with_assistant() {
        let messages = vec![
            msg("assistant", "tool_call"),
            msg("tool", "result"),
            msg("assistant", "continuation"),
        ];
        let groups = group_messages_by_api_round(&messages);
        // First boundary at assistant, then tool stays, then second assistant
        // creates a new group.
        assert!(groups.len() >= 2);
    }

    #[test]
    fn select_groups_basic() {
        let messages = vec![
            msg("assistant", &"x".repeat(400)),
            msg("tool", "result"),
            msg("assistant", "short"),
            msg("user", "ok"),
        ];
        let groups = group_messages_by_api_round(&messages);
        let to_drop = select_groups_to_drop(&messages, &groups, 50);
        assert!(to_drop.is_some());
        // Should drop the first group (largest)
        assert!(to_drop.unwrap().contains(&0));
    }

    #[test]
    fn select_groups_returns_none_for_single_group() {
        let messages = vec![msg("user", "hi")];
        let groups = group_messages_by_api_round(&messages);
        let to_drop = select_groups_to_drop(&messages, &groups, 100);
        assert!(to_drop.is_none());
    }
}
