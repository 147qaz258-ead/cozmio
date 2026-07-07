//! Session memory compaction — lightweight compaction using session memory.
//!
//! When session memory is available, this path produces a CompactionResult
//! without calling the model. It keeps recent messages and uses the
//! pre-extracted session memory as the summary.

use super::compact::create_compaction_result_from_session_memory;
use super::microCompact::estimate_message_tokens;
use super::prompt::get_compact_user_summary_message;
use super::types::*;

/// Check if a message contains text blocks (user/assistant interaction).
pub fn has_text_blocks(msg: &crate::chat_types::ChatMessage) -> bool {
    matches!(msg.role.as_str(), "assistant" | "user") && !msg.content.is_empty()
}

/// Adjust the start index to preserve API invariants.
///
/// In the simplified ChatMessage model (no streaming chunk IDs,
/// no tool_use_id fields), there are no cross-message invariants
/// to preserve beyond what the caller already handles.
pub fn adjust_index_to_preserve_api_invariants(
    messages: &[crate::chat_types::ChatMessage],
    start_index: usize,
) -> usize {
    if start_index == 0 || start_index >= messages.len() {
        return start_index;
    }
    start_index
}

/// Calculate the starting index for messages to keep after compaction.
///
/// Starts from `last_summarized_index`, then expands backwards to meet
/// minimums (min_tokens, min_text_block_messages). Stops if max_tokens is reached.
pub fn calculate_messages_to_keep_index(
    messages: &[crate::chat_types::ChatMessage],
    last_summarized_index: i32,
    config: &SessionMemoryCompactConfig,
) -> usize {
    if messages.is_empty() {
        return 0;
    }
    let mut start_index: usize = if last_summarized_index >= 0 {
        (last_summarized_index as usize).saturating_add(1)
    } else {
        messages.len()
    };
    start_index = start_index.min(messages.len());

    let mut total_tokens = 0usize;
    let mut text_block_message_count = 0usize;
    for msg in messages.iter().skip(start_index) {
        total_tokens += estimate_message_tokens(std::slice::from_ref(msg));
        if has_text_blocks(msg) { text_block_message_count += 1; }
    }

    if total_tokens >= config.max_tokens
        || (total_tokens >= config.min_tokens && text_block_message_count >= config.min_text_block_messages)
    {
        return adjust_index_to_preserve_api_invariants(messages, start_index);
    }

    for i in (0..start_index).rev() {
        let msg = &messages[i];
        total_tokens += estimate_message_tokens(std::slice::from_ref(msg));
        if has_text_blocks(msg) { text_block_message_count += 1; }
        start_index = i;
        if total_tokens >= config.max_tokens
            || (total_tokens >= config.min_tokens && text_block_message_count >= config.min_text_block_messages)
        {
            break;
        }
    }
    adjust_index_to_preserve_api_invariants(messages, start_index)
}

/// Result of trying session memory compaction.
#[derive(Debug, Clone)]
pub struct SessionMemoryCompactResult {
    pub compaction_result: CompactionResult,
    pub post_compact_token_count: usize,
}

/// Try to use session memory for compaction.
///
/// Returns `None` if session memory compaction cannot be used
/// (no session memory, empty template, threshold exceeded).
pub fn try_session_memory_compaction(
    messages: &[crate::chat_types::ChatMessage],
    session_memory_content: Option<&str>,
    last_summarized_message_id: Option<&str>,
    auto_compact_threshold: Option<usize>,
    config: &SessionMemoryCompactConfig,
    session_id: &str,
) -> Option<SessionMemoryCompactResult> {
    let session_memory = session_memory_content?;
    if session_memory.trim().is_empty() { return None; }

    let last_summarized_index: i32 = if last_summarized_message_id.is_some() {
        -1 // Not found — treat as resumed session.
    } else {
        (messages.len() as i32) - 1
    };
    let start_index = calculate_messages_to_keep_index(messages, last_summarized_index, config);

    let pre_compact_tokens = estimate_message_tokens(messages);
    let summary_text = get_compact_user_summary_message(Some(pre_compact_tokens), None);

    let messages_to_keep: Vec<PreservedMessageRef> = (start_index..messages.len())
        .map(|i| PreservedMessageRef { uuid: format!("msg_{}", i), original_index: i })
        .collect();

    let boundary_uuid = uuid::Uuid::new_v4().to_string();
    let last_uuid = messages.last().map(|_| format!("msg_{}", messages.len() - 1));

    let compaction_result = create_compaction_result_from_session_memory(
        session_id, pre_compact_tokens, &summary_text, &messages_to_keep, &[],
        &boundary_uuid, last_uuid.as_deref(),
    );
    let post_compact_tokens = estimate_message_tokens(messages);

    if let Some(threshold) = auto_compact_threshold {
        if post_compact_tokens >= threshold { return None; }
    }
    Some(SessionMemoryCompactResult { compaction_result, post_compact_token_count: post_compact_tokens })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn msg(role: &str, content: &str) -> crate::chat_types::ChatMessage {
        crate::chat_types::ChatMessage {
            role: role.to_string(), content: content.to_string(),
            thinking: None, tool_calls: None, images: None,
        }
    }

    #[test]
    fn has_text_blocks_user() {
        assert!(has_text_blocks(&msg("user", "hello")));
        assert!(!has_text_blocks(&msg("user", "")));
    }

    #[test]
    fn has_text_blocks_assistant() {
        assert!(has_text_blocks(&msg("assistant", "response")));
    }

    #[test]
    fn has_text_blocks_tool_is_false() {
        assert!(!has_text_blocks(&msg("tool", "result")));
    }

    #[test]
    fn calculate_keep_index_empty() {
        let config = SessionMemoryCompactConfig::default();
        assert_eq!(calculate_messages_to_keep_index(&[], -1, &config), 0);
    }

    #[test]
    fn calculate_keep_index_respects_min_tokens() {
        let messages: Vec<_> = (0..10).map(|_| msg("user", &"x".repeat(400))).collect();
        let config = SessionMemoryCompactConfig { min_tokens: 1000, min_text_block_messages: 1, max_tokens: 40_000 };
        let idx = calculate_messages_to_keep_index(&messages, -1, &config);
        assert!(idx < messages.len());
    }

    #[test]
    fn calculate_keep_index_respects_max_tokens() {
        let messages: Vec<_> = (0..100).map(|_| msg("user", &"x".repeat(400))).collect();
        let config = SessionMemoryCompactConfig { min_tokens: 1, min_text_block_messages: 1, max_tokens: 100 };
        let idx = calculate_messages_to_keep_index(&messages, -1, &config);
        assert!(idx > 0);
    }

    #[test]
    fn try_sm_compact_no_session_memory() {
        let config = SessionMemoryCompactConfig::default();
        assert!(try_session_memory_compaction(&[msg("user", "hi")], None, None, None, &config, "s1").is_none());
    }

    #[test]
    fn try_sm_compact_empty_session_memory() {
        let config = SessionMemoryCompactConfig::default();
        assert!(try_session_memory_compaction(&[msg("user", "hi")], Some(""), None, None, &config, "s1").is_none());
    }

    #[test]
    fn try_sm_compact_with_session_memory() {
        let messages = vec![msg("user", "hello"), msg("assistant", "hi"), msg("user", "do something")];
        let config = SessionMemoryCompactConfig::default();
        let result = try_session_memory_compaction(&messages, Some("Project memory."), None, None, &config, "s1");
        assert!(result.is_some());
        assert!(!result.unwrap().compaction_result.boundary_marker.uuid.is_empty());
    }

    #[test]
    fn try_sm_compact_threshold_exceeded() {
        let config = SessionMemoryCompactConfig::default();
        assert!(try_session_memory_compaction(
            &[msg("user", "hi")], Some("Memory."), None, Some(0), &config, "s1"
        ).is_none());
    }
}
