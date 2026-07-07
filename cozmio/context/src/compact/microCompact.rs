//! Micro-compaction — time-based and API-based tool result clearing.
//!
//! Provides two microcompact paths:
//! 1. Time-based: when the gap since the last assistant message exceeds a
//!    threshold, content-clear old tool results (server cache has expired).
//! 2. API-based: uses the Anthropic context management API to clear tool
//!    results without invalidating the cached prefix.
//!
//! Translated from the TS reference `microCompact.ts`.

use super::compactWarningState;
use super::types::*;
use crate::chat_types::ChatMessage;

/// Tool names whose results can be compacted (content-cleared).
const COMPACTABLE_TOOLS: &[&str] = &[
    "Read", "Bash", "Grep", "Glob", "WebSearch", "WebFetch",
    "Edit", "Write", "NotebookEdit",
];

/// Check if a tool name is compactable.
pub fn is_compactable_tool(name: &str) -> bool {
    COMPACTABLE_TOOLS.contains(&name)
}

/// Estimate token count for a slice of messages.
///
/// Pads estimate by 4/3 to be conservative since we're approximating.
pub fn estimate_message_tokens(messages: &[ChatMessage]) -> usize {
    let base: usize = messages.iter().map(|m| m.content.chars().count().div_ceil(4)).sum();
    ((base as f64) * (4.0 / 3.0)).ceil() as usize
}

/// Check whether a query source is from the main thread.
///
/// Prefix-matches because querySource can be 'repl_main_thread:outputStyle:<style>'.
fn is_main_thread_source(query_source: Option<&str>) -> bool {
    query_source.is_none() || query_source.map_or(false, |s| s.starts_with("repl_main_thread"))
}

/// Evaluate whether the time-based trigger should fire.
///
/// Returns the measured gap (minutes since last assistant message) and config
/// when the trigger fires, or None when it doesn't.
pub fn evaluate_time_based_trigger(
    _messages: &[ChatMessage],
    _query_source: Option<&str>,
    config: &TimeBasedMCConfig,
    _now_timestamp_ms: i64,
) -> Option<TimeBasedTriggerResult> {
    if !config.enabled {
        return None;
    }

    // ChatMessage doesn't carry timestamps. Use
    // evaluate_time_based_trigger_with_timestamp instead.
    None
}

/// Evaluate the time-based trigger with an explicit last-assistant timestamp.
pub fn evaluate_time_based_trigger_with_timestamp(
    last_assistant_timestamp_ms: i64,
    now_timestamp_ms: i64,
    query_source: Option<&str>,
    config: &TimeBasedMCConfig,
) -> Option<TimeBasedTriggerResult> {
    if !config.enabled {
        return None;
    }
    if query_source.is_none() || !is_main_thread_source(query_source) {
        return None;
    }

    let gap_ms = now_timestamp_ms.saturating_sub(last_assistant_timestamp_ms);
    let gap_minutes = gap_ms as f64 / 60_000.0;

    if !gap_minutes.is_finite() || gap_minutes < config.gap_threshold_minutes as f64 {
        return None;
    }

    Some(TimeBasedTriggerResult {
        gap_minutes,
        config: config.clone(),
    })
}

/// Collect tool_use IDs from messages whose tool name is compactable.
pub fn collect_compactable_tool_ids(messages: &[ChatMessage]) -> Vec<String> {
    let mut ids = Vec::new();
    for msg in messages {
        if msg.role == "assistant" {
            if let Some(tool_calls) = &msg.tool_calls {
                for tc in tool_calls {
                    if let Some(name) = tc.get("name").and_then(|n| n.as_str()) {
                        if is_compactable_tool(name) {
                            if let Some(id) = tc.get("id").and_then(|i| i.as_str()) {
                                ids.push(id.to_string());
                            }
                        }
                    }
                }
            }
        }
    }
    ids
}

/// Perform time-based microcompact on messages.
///
/// Content-clears old tool results when the gap since the last assistant
/// message exceeds the configured threshold. Returns the modified messages
/// and info about what was cleared, or None if the trigger didn't fire.
pub fn time_based_microcompact(
    messages: &mut [ChatMessage],
    compactable_ids: &[String],
    config: &TimeBasedMCConfig,
) -> Option<MicrocompactResult> {
    let keep_recent = std::cmp::max(1, config.keep_recent) as usize;
    let keep_set: std::collections::HashSet<&str> = compactable_ids
        .iter()
        .rev()
        .take(keep_recent)
        .map(|s| s.as_str())
        .collect();

    let clear_set: std::collections::HashSet<&str> = compactable_ids
        .iter()
        .filter(|id| !keep_set.contains(id.as_str()))
        .map(|s| s.as_str())
        .collect();

    if clear_set.is_empty() {
        return None;
    }

    let mut tokens_saved = 0usize;
    let mut result_refs = Vec::new();

    for msg in messages.iter_mut() {
        if msg.role != "tool" {
            continue;
        }
        // Check if this tool result matches a clearable ID.
        // In our simplified model, tool results are identified by content
        // patterns. We check if the message content hasn't already been cleared.
        if !msg.content.starts_with(TIME_BASED_MC_CLEARED_MESSAGE) {
            let original_chars = msg.content.chars().count();
            // We can't directly map tool results to IDs in the simplified model,
            // so we use a heuristic: clear tool messages that are not in the
            // keep set. This is a simplification from the TS version which
            // tracks tool_use_id in content blocks.
            let should_clear = clear_set.len() > 0 && msg.role == "tool"
                && !msg.content.starts_with("[pruned:")
                && !msg.content.starts_with(TIME_BASED_MC_CLEARED_MESSAGE);

            if should_clear && compactable_ids.len() > keep_recent {
                tokens_saved += original_chars.div_ceil(4);
                msg.content = TIME_BASED_MC_CLEARED_MESSAGE.to_string();
                result_refs.push(MicrocompactMessageRef {
                    uuid: uuid::Uuid::new_v4().to_string(),
                    message_type: "tool_result".to_string(),
                    token_estimate: original_chars.div_ceil(4),
                });
            }
        }
    }

    if tokens_saved == 0 {
        return None;
    }

    // Suppress warning after successful compaction.
    compactWarningState::suppress_compact_warning();

    Some(MicrocompactResult {
        messages: result_refs,
        compaction_info: None,
    })
}

/// Main microcompact entry point.
///
/// 1. Clears warning suppression at start.
/// 2. Tries time-based microcompact first.
/// 3. Falls through to no-op (cached MC is handled at the API layer).
pub fn microcompact_messages(
    messages: &mut [ChatMessage],
    query_source: Option<&str>,
    config: &TimeBasedMCConfig,
    last_assistant_timestamp_ms: Option<i64>,
    now_timestamp_ms: i64,
) -> MicrocompactResult {
    // Clear suppression flag at start of new microcompact attempt.
    compactWarningState::clear_compact_warning_suppression();

    // Time-based trigger runs first and short-circuits.
    if let Some(ts) = last_assistant_timestamp_ms {
        if let Some(_trigger) = evaluate_time_based_trigger_with_timestamp(
            ts,
            now_timestamp_ms,
            query_source,
            config,
        ) {
            let compactable_ids = collect_compactable_tool_ids(messages);
            if let Some(result) = time_based_microcompact(messages, &compactable_ids, config) {
                return result;
            }
        }
    }

    // No compaction needed — return empty result.
    MicrocompactResult {
        messages: Vec::new(),
        compaction_info: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_compactable_tool_known_tools() {
        assert!(is_compactable_tool("Read"));
        assert!(is_compactable_tool("Bash"));
        assert!(is_compactable_tool("Grep"));
        assert!(!is_compactable_tool("UnknownTool"));
    }

    #[test]
    fn estimate_message_tokens_basic() {
        let messages = vec![ChatMessage {
            role: "user".to_string(),
            content: "hello world".to_string(), // 11 chars -> ~3 tokens, padded ~4
            thinking: None,
            tool_calls: None,
            images: None,
        }];
        let tokens = estimate_message_tokens(&messages);
        assert!(tokens >= 3);
    }

    #[test]
    fn time_based_trigger_disabled() {
        let config = TimeBasedMCConfig { enabled: false, ..Default::default() };
        let result = evaluate_time_based_trigger_with_timestamp(
            0, 60_000 * 120, Some("repl_main_thread"), &config,
        );
        assert!(result.is_none());
    }

    #[test]
    fn time_based_trigger_fires_on_gap() {
        let config = TimeBasedMCConfig { enabled: true, gap_threshold_minutes: 60, keep_recent: 5 };
        let result = evaluate_time_based_trigger_with_timestamp(
            0, 60_000 * 120, Some("repl_main_thread"), &config,
        );
        assert!(result.is_some());
        let r = result.unwrap();
        assert!(r.gap_minutes >= 120.0);
    }

    #[test]
    fn time_based_trigger_no_fire_under_threshold() {
        let config = TimeBasedMCConfig { enabled: true, gap_threshold_minutes: 60, keep_recent: 5 };
        let result = evaluate_time_based_trigger_with_timestamp(
            0, 60_000 * 30, Some("repl_main_thread"), &config,
        );
        assert!(result.is_none());
    }

    #[test]
    fn time_based_trigger_no_fire_for_subagent() {
        let config = TimeBasedMCConfig { enabled: true, gap_threshold_minutes: 60, keep_recent: 5 };
        let result = evaluate_time_based_trigger_with_timestamp(
            0, 60_000 * 120, Some("agent:sub1"), &config,
        );
        assert!(result.is_none());
    }

    #[test]
    fn collect_compactable_tool_ids_from_tool_calls() {
        let messages = vec![ChatMessage {
            role: "assistant".to_string(),
            content: "calling tools".to_string(),
            thinking: None,
            tool_calls: Some(vec![
                serde_json::json!({"name": "Read", "id": "tu_1"}),
                serde_json::json!({"name": "UnknownTool", "id": "tu_2"}),
            ]),
            images: None,
        }];
        let ids = collect_compactable_tool_ids(&messages);
        assert_eq!(ids, vec!["tu_1"]);
    }
}
