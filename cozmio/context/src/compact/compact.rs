//! Core compaction logic — result construction and message assembly.
//!
//! Provides:
//! - Building post-compact message arrays from CompactionResult
//! - Boundary annotation with preserved segments
//! - Hook instruction merging
//! - Image stripping from messages (for compaction API calls)
//! - PTL (prompt-too-long) head truncation

use super::types::*;

/// Build the base post-compact messages array from a CompactionResult.
///
/// Order: boundary_marker, summary_messages, messages_to_keep, attachments,
/// hook_results. This ensures consistent ordering across all compaction paths.
pub fn build_post_compact_messages(result: &CompactionResult) -> Vec<PreservedMessageRef> {
    let mut messages = Vec::new();
    messages.push(PreservedMessageRef { uuid: result.boundary_marker.uuid.clone(), original_index: 0 });
    for msg in &result.summary_messages {
        messages.push(PreservedMessageRef { uuid: msg.uuid.clone(), original_index: 0 });
    }
    for msg in &result.messages_to_keep {
        messages.push(msg.clone());
    }
    for att in &result.attachments {
        messages.push(PreservedMessageRef { uuid: format!("attachment:{}", att.kind), original_index: 0 });
    }
    for hr in &result.hook_results {
        messages.push(PreservedMessageRef { uuid: hr.uuid.clone(), original_index: 0 });
    }
    messages
}

/// Annotate a compact boundary with relink metadata for preserved messages.
///
/// `anchor_uuid` = what sits immediately before keep[0] in the desired chain:
///   - suffix-preserving (reactive/session-memory): last summary message
///   - prefix-preserving (partial compact): the boundary itself
pub fn annotate_boundary_with_preserved_segment(
    boundary: &mut BoundaryMarker,
    anchor_uuid: &str,
    messages_to_keep: &[PreservedMessageRef],
) {
    if messages_to_keep.is_empty() {
        return;
    }
    boundary.preserved_segment = Some(PreservedSegment {
        head_uuid: messages_to_keep[0].uuid.clone(),
        anchor_uuid: anchor_uuid.to_string(),
        tail_uuid: messages_to_keep.last().map(|m| m.uuid.clone()).unwrap_or_default(),
    });
}

/// Merge user-supplied custom instructions with hook-provided instructions.
///
/// User instructions come first; hook instructions are appended.
/// Empty strings normalize to None.
pub fn merge_hook_instructions(
    user_instructions: Option<&str>,
    hook_instructions: Option<&str>,
) -> Option<String> {
    let user = user_instructions.and_then(|s| if s.trim().is_empty() { None } else { Some(s) });
    let hook = hook_instructions.and_then(|s| if s.trim().is_empty() { None } else { Some(s) });
    match (user, hook) {
        (Some(u), Some(h)) => Some(format!("{}\n\n{}", u, h)),
        (Some(u), None) => Some(u.to_string()),
        (None, Some(h)) => Some(h.to_string()),
        (None, None) => None,
    }
}

/// Estimate tokens from character count (chars / 4, padded by 4/3).
pub fn estimate_tokens_padded(char_count: usize) -> usize {
    let base = char_count.div_ceil(4);
    ((base as f64) * (4.0 / 3.0)).ceil() as usize
}

/// Strip image blocks from user messages before sending for compaction.
///
/// Images are not needed for generating a conversation summary and can
/// cause the compaction API call itself to hit prompt-too-long.
pub fn strip_images_from_messages(messages: &mut [crate::chat_types::ChatMessage]) {
    for message in messages.iter_mut() {
        if message.role != "user" {
            continue;
        }
        if message.images.as_ref().map_or(false, |v| !v.is_empty()) {
            message.images = None;
            if !message.content.contains("[image]") {
                message.content.push_str("\n[image]");
            }
        }
    }
}

/// Drop the oldest API-round groups from messages until token_gap is covered.
///
/// Falls back to dropping 20% of groups when the gap is unparseable.
/// Returns None when nothing can be dropped without leaving an empty summarize set.
pub fn truncate_head_for_ptl_retry(
    messages: &[crate::chat_types::ChatMessage],
    token_gap: Option<usize>,
    group_count: usize,
) -> Option<Vec<usize>> {
    if group_count < 2 {
        return None;
    }
    let drop_count = if let Some(gap) = token_gap {
        let chars_per_group = messages.len().max(1) / group_count.max(1);
        let tokens_per_group = chars_per_group.div_ceil(4);
        std::cmp::max(1, gap.div_ceil(tokens_per_group.max(1)))
    } else {
        std::cmp::max(1, (group_count as f64 * 0.2).floor() as usize)
    };
    let drop_count = std::cmp::min(drop_count, group_count - 1);
    if drop_count < 1 {
        return None;
    }
    let drop_msg_count = std::cmp::min(drop_count * 2, messages.len());
    Some((0..drop_msg_count).collect())
}

/// Create a CompactionResult from session memory content.
///
/// Used by session memory compaction to produce the same result shape
/// as full compaction without calling the model.
pub fn create_compaction_result_from_session_memory(
    _session_id: &str,
    pre_compact_token_count: usize,
    summary_text: &str,
    messages_to_keep: &[PreservedMessageRef],
    hook_result_uuids: &[String],
    boundary_uuid: &str,
    last_pre_compact_uuid: Option<&str>,
) -> CompactionResult {
    let summary_uuid = uuid::Uuid::new_v4().to_string();
    let boundary_marker = BoundaryMarker {
        uuid: boundary_uuid.to_string(),
        trigger: CompactTrigger::Auto,
        pre_compact_tokens: pre_compact_token_count,
        last_pre_compact_uuid: last_pre_compact_uuid.map(|s| s.to_string()),
        preserved_segment: if messages_to_keep.is_empty() { None } else {
            Some(PreservedSegment {
                head_uuid: messages_to_keep[0].uuid.clone(),
                anchor_uuid: summary_uuid.clone(),
                tail_uuid: messages_to_keep.last().map(|m| m.uuid.clone()).unwrap_or_default(),
            })
        },
        pre_compact_discovered_tools: None,
        user_feedback: None,
        messages_summarized: None,
    };
    let summary_messages = vec![SummaryMessage {
        uuid: summary_uuid, is_transcript_only: true, is_compact_summary: true, summarize_metadata: None,
    }];
    let hook_results: Vec<HookResultRef> = hook_result_uuids.iter()
        .map(|uuid| HookResultRef { uuid: uuid.clone() }).collect();
    let summary_tokens = estimate_tokens_padded(summary_text.chars().count());
    CompactionResult {
        boundary_marker, summary_messages, attachments: Vec::new(), hook_results,
        messages_to_keep: messages_to_keep.to_vec(), user_display_message: None,
        pre_compact_token_count: Some(pre_compact_token_count),
        post_compact_token_count: Some(summary_tokens),
        true_post_compact_token_count: Some(summary_tokens),
        compaction_usage: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_boundary(uuid: &str) -> BoundaryMarker {
        BoundaryMarker {
            uuid: uuid.to_string(), trigger: CompactTrigger::Auto, pre_compact_tokens: 1000,
            last_pre_compact_uuid: None, preserved_segment: None,
            pre_compact_discovered_tools: None, user_feedback: None, messages_summarized: None,
        }
    }

    #[test]
    fn merge_hook_instructions_both() {
        assert_eq!(merge_hook_instructions(Some("user"), Some("hook")).as_deref(), Some("user\n\nhook"));
    }

    #[test]
    fn merge_hook_instructions_user_only() {
        assert_eq!(merge_hook_instructions(Some("user"), None).as_deref(), Some("user"));
    }

    #[test]
    fn merge_hook_instructions_hook_only() {
        assert_eq!(merge_hook_instructions(None, Some("hook")).as_deref(), Some("hook"));
    }

    #[test]
    fn merge_hook_instructions_empty_strings() {
        assert_eq!(merge_hook_instructions(Some(""), Some("")), None);
    }

    #[test]
    fn annotate_boundary_no_preserved() {
        let mut boundary = test_boundary("b1");
        annotate_boundary_with_preserved_segment(&mut boundary, "anchor", &[]);
        assert!(boundary.preserved_segment.is_none());
    }

    #[test]
    fn annotate_boundary_with_preserved() {
        let mut boundary = test_boundary("b1");
        let kept = vec![
            PreservedMessageRef { uuid: "h1".to_string(), original_index: 0 },
            PreservedMessageRef { uuid: "h2".to_string(), original_index: 1 },
        ];
        annotate_boundary_with_preserved_segment(&mut boundary, "anchor", &kept);
        let seg = boundary.preserved_segment.as_ref().unwrap();
        assert_eq!(seg.head_uuid, "h1");
        assert_eq!(seg.anchor_uuid, "anchor");
        assert_eq!(seg.tail_uuid, "h2");
    }

    #[test]
    fn build_post_compact_messages_ordering() {
        let result = CompactionResult {
            boundary_marker: BoundaryMarker {
                uuid: "boundary".to_string(), trigger: CompactTrigger::Manual,
                pre_compact_tokens: 1000, last_pre_compact_uuid: None, preserved_segment: None,
                pre_compact_discovered_tools: None, user_feedback: None, messages_summarized: None,
            },
            summary_messages: vec![SummaryMessage {
                uuid: "summary".to_string(), is_transcript_only: true,
                is_compact_summary: true, summarize_metadata: None,
            }],
            attachments: vec![AttachmentRef { kind: "file".to_string(), token_estimate: 100 }],
            hook_results: vec![HookResultRef { uuid: "hook".to_string() }],
            messages_to_keep: vec![PreservedMessageRef { uuid: "kept".to_string(), original_index: 5 }],
            user_display_message: None, pre_compact_token_count: Some(1000),
            post_compact_token_count: Some(500), true_post_compact_token_count: None,
            compaction_usage: None,
        };
        let msgs = build_post_compact_messages(&result);
        assert_eq!(msgs.len(), 5);
        assert_eq!(msgs[0].uuid, "boundary");
        assert_eq!(msgs[1].uuid, "summary");
        assert_eq!(msgs[2].uuid, "kept");
    }

    #[test]
    fn estimate_tokens_padded_is_conservative() {
        let tokens = estimate_tokens_padded(1000);
        assert!(tokens >= 250);
    }

    #[test]
    fn truncate_head_returns_none_for_few_groups() {
        let messages = vec![crate::chat_types::ChatMessage {
            role: "user".to_string(), content: "hi".to_string(),
            thinking: None, tool_calls: None, images: None,
        }];
        assert!(truncate_head_for_ptl_retry(&messages, Some(1000), 1).is_none());
    }
}
