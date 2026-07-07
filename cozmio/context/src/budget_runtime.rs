//! Context Budget Runtime — Per-turn budget snapshot and report writer.
//!
//! Captures a mechanical snapshot of the context bundle's character and
//! estimated-token budget at the point just before the provider call.
//! Writes `verification/stage1/context_budget_report.json` so evaluation
//! scripts can verify budget compliance.
//!
//! All fields are mechanical facts — no semantic interpretation.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-06-02-stage1-14-runtime-context-compressor-and-progressive-loading-plan.md` RP-1

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Token estimation divisor (chars / 4 ≈ tokens for CJK-heavy text).
const TOKEN_CHARS_DIVISOR: f64 = 4.0;

/// Per-turn budget snapshot. One snapshot is written after each Recall turn.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContextBudgetSnapshot {
    /// Session ID for this turn.
    pub session_id: String,
    /// Turn ID (ULID or similar).
    pub turn_id: String,
    /// Unix timestamp in milliseconds when this snapshot was created.
    pub created_at_ms: i64,
    /// Character count of the system prompt.
    pub system_chars: usize,
    /// Character count of chat history (user + assistant messages).
    pub chat_history_chars: usize,
    /// Character count of tool results.
    pub tool_result_chars: usize,
    /// Character count of world excerpts (injected in system prompt).
    pub world_excerpt_chars: usize,
    /// Character count of compact summaries.
    pub compact_summary_chars: usize,
    /// Total character count across all sections.
    pub total_chars: usize,
    /// Estimated token count (total_chars / TOKEN_CHARS_DIVISOR).
    pub estimated_tokens: usize,
    /// Per-section breakdown.
    pub sections: Vec<ContextBudgetSection>,
    /// Status after budget gate evaluation.
    pub budget_status: String,
    /// Whether handoff was loaded in this turn.
    pub handoff_loaded: bool,
    /// Path to the latest handoff file, if any.
    pub handoff_path: Option<String>,
    /// Whether any tool results were pruned in this turn.
    pub tool_results_pruned: bool,
}

/// A single section of the context bundle with its mechanical measurements.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ContextBudgetSection {
    /// Section name (e.g. "system_prompt", "chat_history", "tool_result").
    pub name: String,
    /// Message role if applicable ("system", "user", "assistant", "tool").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Source reference (e.g. trace path, file path, handoff ID).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_ref: Option<String>,
    /// Character count for this section.
    pub chars: usize,
    /// Estimated token count.
    pub estimated_tokens: usize,
    /// File path if this section is backed by a file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// Estimate tokens from character count.
pub fn estimate_tokens(char_count: usize) -> usize {
    (char_count as f64 / TOKEN_CHARS_DIVISOR).ceil() as usize
}

/// Build a budget snapshot from a messages vector.
///
/// Splits messages by role into system / chat / tool sections.
/// World excerpt and compact summary chars are injected from context bundle
/// measurements (passed separately because they're embedded in the system prompt).
pub fn snapshot_messages(
    messages: &[crate::chat_types::ChatMessage],
    session_id: &str,
    turn_id: &str,
    world_excerpt_chars: usize,
    compact_summary_chars: usize,
    handoff_loaded: bool,
    handoff_path: Option<String>,
    tool_results_pruned: bool,
) -> ContextBudgetSnapshot {
    let mut system_chars = 0usize;
    let mut chat_history_chars = 0usize;
    let mut tool_result_chars = 0usize;
    let mut sections: Vec<ContextBudgetSection> = Vec::new();

    for msg in messages {
        let chars = msg.content.chars().count();
        let tokens = estimate_tokens(chars);
        match msg.role.as_str() {
            "system" => {
                system_chars += chars;
                sections.push(ContextBudgetSection {
                    name: "system_prompt".to_string(),
                    role: Some("system".to_string()),
                    source_ref: None,
                    chars,
                    estimated_tokens: tokens,
                    path: None,
                });
            }
            "user" | "assistant" => {
                chat_history_chars += chars;
                sections.push(ContextBudgetSection {
                    name: "chat_history".to_string(),
                    role: Some(msg.role.clone()),
                    source_ref: None,
                    chars,
                    estimated_tokens: tokens,
                    path: None,
                });
            }
            "tool" => {
                tool_result_chars += chars;
                sections.push(ContextBudgetSection {
                    name: "tool_result".to_string(),
                    role: Some("tool".to_string()),
                    source_ref: None,
                    chars,
                    estimated_tokens: tokens,
                    path: None,
                });
            }
            _ => {
                // Other roles counted as system.
                system_chars += chars;
            }
        }
    }

    // Add world excerpt and compact summary sections if non-zero.
    if world_excerpt_chars > 0 {
        sections.push(ContextBudgetSection {
            name: "world_excerpt".to_string(),
            role: None,
            source_ref: None,
            chars: world_excerpt_chars,
            estimated_tokens: estimate_tokens(world_excerpt_chars),
            path: None,
        });
    }
    if compact_summary_chars > 0 {
        sections.push(ContextBudgetSection {
            name: "compact_summary".to_string(),
            role: None,
            source_ref: None,
            chars: compact_summary_chars,
            estimated_tokens: estimate_tokens(compact_summary_chars),
            path: None,
        });
    }

    let total_chars = system_chars
        + chat_history_chars
        + tool_result_chars
        + world_excerpt_chars
        + compact_summary_chars;

    let budget_status =
        if total_chars > crate::budget::ContextBudget::default().max_total_chars {
            "over_budget".to_string()
        } else {
            "within_budget".to_string()
        };

    ContextBudgetSnapshot {
        session_id: session_id.to_string(),
        turn_id: turn_id.to_string(),
        created_at_ms: chrono::Utc::now().timestamp_millis(),
        system_chars,
        chat_history_chars,
        tool_result_chars,
        world_excerpt_chars,
        compact_summary_chars,
        total_chars,
        estimated_tokens: estimate_tokens(total_chars),
        sections,
        budget_status,
        handoff_loaded,
        handoff_path,
        tool_results_pruned,
    }
}

/// Write the budget snapshot to `verification/stage1/context_budget_report.json`.
///
/// Best-effort: failures are returned but should not abort the session.
pub fn write_budget_report(
    verification_dir: &Path,
    snapshot: &ContextBudgetSnapshot,
) -> Result<(), String> {
    std::fs::create_dir_all(verification_dir)
        .map_err(|e| format!("create verification dir: {}", e))?;
    let report_path = verification_dir.join("context_budget_report.json");
    let json =
        serde_json::to_string_pretty(snapshot).map_err(|e| format!("serialize snapshot: {}", e))?;
    // Atomic write via .tmp + rename.
    let tmp_path = report_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write tmp: {}", e))?;
    std::fs::rename(&tmp_path, &report_path).map_err(|e| format!("rename: {}", e))?;
    Ok(())
}

// ---- RP-2: Tool Result Pruner ----

/// Budget configuration for tool result pruning.
#[derive(Debug, Clone)]
pub struct ToolPruneBudget {
    /// Maximum total characters for all tool results combined.
    pub max_tool_result_chars: usize,
    /// Minimum number of recent tool messages to preserve (never prune these).
    pub keep_recent_count: usize,
}

impl Default for ToolPruneBudget {
    fn default() -> Self {
        Self {
            max_tool_result_chars: 16_000,
            keep_recent_count: 4, // Keep at least the latest round of tool results
        }
    }
}

/// Record of a single tool message that was pruned.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ToolPruneRecord {
    /// Index of the message in the messages vector that was pruned.
    pub message_index: usize,
    /// Original character count before pruning.
    pub original_chars: usize,
    /// Tool name extracted from the message or context.
    pub tool_name: String,
    /// Step index if available.
    pub step: Option<u32>,
    /// Trace reference path for full result retrieval.
    pub trace_ref: Option<String>,
    /// Full result file path for retrieval.
    pub full_result_path: Option<String>,
    /// Unix timestamp when the pruning happened.
    pub pruned_at: i64,
}

/// Prune cold (old) tool result messages from the messages vector.
///
/// Keeps the most recent `keep_recent_count` tool messages intact.
/// Older tool messages are replaced with mechanical placeholders that
/// preserve trace references for later retrieval.
///
/// Returns a list of prune records describing what was replaced.
///
/// This is a pure function — no semantic filtering. Selection is
/// mechanical: oldest tool messages first.
pub fn prune_cold_tool_messages(
    messages: &mut Vec<crate::chat_types::ChatMessage>,
    budget: &ToolPruneBudget,
    trace_dir: Option<&Path>,
) -> Vec<ToolPruneRecord> {
    // Find all tool message indices (in order).
    let tool_indices: Vec<usize> = messages
        .iter()
        .enumerate()
        .filter(|(_, m)| m.role == "tool")
        .map(|(i, _)| i)
        .collect();

    // If we have fewer tool messages than the keep count, nothing to prune.
    if tool_indices.len() <= budget.keep_recent_count {
        return Vec::new();
    }

    // Calculate total tool result chars.
    let total_tool_chars: usize = tool_indices
        .iter()
        .map(|&i| messages[i].content.chars().count())
        .sum();

    // If within budget, nothing to prune.
    if total_tool_chars <= budget.max_tool_result_chars {
        return Vec::new();
    }

    // Determine which tool messages to prune (oldest first, preserve recent).
    let prune_count = tool_indices.len() - budget.keep_recent_count;
    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut records = Vec::new();

    for &idx in tool_indices.iter().take(prune_count) {
        let original_chars = messages[idx].content.chars().count();

        // Try to extract tool name from the message content prefix.
        // Tool results often start with a tool name or structured output.
        let tool_name = extract_tool_name_from_content(&messages[idx].content);

        // Build trace ref and full result path placeholders.
        let trace_ref = trace_dir.map(|d| format!("{}/trace.jsonl", d.display()));
        let full_result_path = None; // Will be set when trace integration is wired.

        // Replace with mechanical placeholder.
        let placeholder = format!(
            "[tool_result_pruned tool={} original_chars={} trace_ref={} full_result_path={} pruned_at={}]",
            tool_name,
            original_chars,
            trace_ref.as_deref().unwrap_or("none"),
            full_result_path.as_deref().unwrap_or("none"),
            now_ms,
        );

        records.push(ToolPruneRecord {
            message_index: idx,
            original_chars,
            tool_name,
            step: None,
            trace_ref,
            full_result_path,
            pruned_at: now_ms,
        });

        messages[idx].content = placeholder;
    }

    records
}

/// Extract a tool name from a tool result content string.
///
/// Tries to find a tool name prefix like `[tool_name]` or a JSON
/// structure with a "tool" field. Falls back to "unknown".
///
/// This is mechanical pattern matching — no semantic interpretation.
fn extract_tool_name_from_content(content: &str) -> String {
    let trimmed = content.trim();
    // Try bracket prefix: [tool_name]
    if trimmed.starts_with('[') {
        if let Some(end) = trimmed.find(']') {
            let name = &trimmed[1..end];
            if !name.contains(' ') && name.len() < 50 {
                return name.to_string();
            }
        }
    }
    // Try JSON with "tool" field.
    if trimmed.starts_with('{') {
        if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(name) = v.get("tool").and_then(|t| t.as_str()) {
                return name.to_string();
            }
        }
    }
    "unknown".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat_types::ChatMessage;

    fn make_msg(role: &str, content: &str) -> ChatMessage {
        ChatMessage {
            role: role.to_string(),
            content: content.to_string(),
            thinking: None,
            tool_calls: None,
            images: None,
        }
    }

    #[test]
    fn snapshot_counts_roles_correctly() {
        let messages = vec![
            make_msg("system", "system prompt here"),
            make_msg("user", "hello"),
            make_msg("assistant", "hi there"),
            make_msg("tool", "tool result data"),
        ];
        let snapshot = snapshot_messages(&messages, "sess-1", "turn-1", 0, 0, false, None, false);
        assert_eq!(snapshot.system_chars, 16); // "system prompt here"
        assert_eq!(snapshot.chat_history_chars, 5 + 8); // "hello" + "hi there"
        assert_eq!(snapshot.tool_result_chars, 15); // "tool result data"
        assert_eq!(snapshot.total_chars, 16 + 13 + 15);
        assert_eq!(snapshot.session_id, "sess-1");
        assert_eq!(snapshot.turn_id, "turn-1");
    }

    #[test]
    fn snapshot_includes_world_and_compact() {
        let messages = vec![make_msg("system", "prompt")];
        let snapshot = snapshot_messages(&messages, "s", "t", 500, 300, false, None, false);
        assert_eq!(snapshot.world_excerpt_chars, 500);
        assert_eq!(snapshot.compact_summary_chars, 300);
        assert!(snapshot.total_chars >= 800);
    }

    #[test]
    fn snapshot_sections_have_correct_roles() {
        let messages = vec![
            make_msg("system", "sys"),
            make_msg("user", "ask"),
            make_msg("tool", "data"),
        ];
        let snapshot = snapshot_messages(&messages, "s", "t", 0, 0, false, None, false);
        let roles: Vec<Option<&str>> = snapshot
            .sections
            .iter()
            .map(|s| s.role.as_deref())
            .collect();
        assert!(roles.contains(&Some("system")));
        assert!(roles.contains(&Some("user")));
        assert!(roles.contains(&Some("tool")));
    }

    #[test]
    fn snapshot_no_semantic_fields() {
        let messages = vec![make_msg("system", "test")];
        let snapshot = snapshot_messages(&messages, "s", "t", 0, 0, false, None, false);
        let json = serde_json::to_string(&snapshot).unwrap();
        assert!(!json.contains("important"));
        assert!(!json.contains("urgency"));
        assert!(!json.contains("stuck"));
        assert!(!json.contains("intent"));
        assert!(!json.contains("is_focused"));
    }

    #[test]
    fn snapshot_estimates_tokens() {
        assert_eq!(estimate_tokens(0), 0);
        assert_eq!(estimate_tokens(4), 1);
        assert_eq!(estimate_tokens(100), 25);
        assert_eq!(estimate_tokens(101), 26);
    }

    #[test]
    fn snapshot_handoff_fields() {
        let messages = vec![];
        let snapshot = snapshot_messages(
            &messages,
            "s",
            "t",
            0,
            0,
            true,
            Some("~/.cozmio/memory/handoffs/sess/compact.md".to_string()),
            true,
        );
        assert!(snapshot.handoff_loaded);
        assert_eq!(
            snapshot.handoff_path.as_deref(),
            Some("~/.cozmio/memory/handoffs/sess/compact.md")
        );
        assert!(snapshot.tool_results_pruned);
    }

    #[test]
    fn write_budget_report_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        let snapshot = snapshot_messages(&[], "s", "t", 0, 0, false, None, false);
        write_budget_report(dir.path(), &snapshot).unwrap();
        let path = dir.path().join("context_budget_report.json");
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        let parsed: ContextBudgetSnapshot = serde_json::from_str(&content).unwrap();
        assert_eq!(parsed.session_id, "s");
    }

    // ---- RP-2: Tool Result Pruner tests ----

    #[test]
    fn prune_does_nothing_when_within_budget() {
        let mut messages = vec![
            make_msg("system", "prompt"),
            make_msg("user", "question"),
            make_msg("tool", "small result"),
        ];
        let budget = ToolPruneBudget {
            max_tool_result_chars: 1000,
            keep_recent_count: 2,
        };
        let records = prune_cold_tool_messages(&mut messages, &budget, None);
        assert!(records.is_empty());
        assert_eq!(messages[2].content, "small result");
    }

    #[test]
    fn prune_preserves_recent_tool_messages() {
        let mut messages = vec![
            make_msg("system", "prompt"),
            make_msg("tool", &"x".repeat(5000)), // old
            make_msg("tool", &"y".repeat(5000)), // old
            make_msg("tool", &"z".repeat(5000)), // recent
            make_msg("tool", &"w".repeat(5000)), // recent
        ];
        let budget = ToolPruneBudget {
            max_tool_result_chars: 8000,
            keep_recent_count: 2,
        };
        let records = prune_cold_tool_messages(&mut messages, &budget, None);
        assert_eq!(records.len(), 2); // 2 old ones pruned
                                      // Recent ones should be intact.
        assert_eq!(messages[3].content, "z".repeat(5000));
        assert_eq!(messages[4].content, "w".repeat(5000));
        // Old ones should be replaced with placeholder.
        assert!(messages[1].content.starts_with("[tool_result_pruned"));
        assert!(messages[2].content.starts_with("[tool_result_pruned"));
    }

    #[test]
    fn prune_extracts_tool_name_from_bracket_prefix() {
        assert_eq!(
            extract_tool_name_from_content("[read] file content"),
            "read"
        );
        assert_eq!(extract_tool_name_from_content("[grep] results"), "grep");
        assert_eq!(
            extract_tool_name_from_content("no brackets here"),
            "unknown"
        );
    }

    #[test]
    fn prune_extracts_tool_name_from_json() {
        let json = r#"{"tool": "read", "content": "file data"}"#;
        assert_eq!(extract_tool_name_from_content(json), "read");
    }

    #[test]
    fn prune_record_has_correct_fields() {
        let mut messages = vec![
            make_msg("tool", &"x".repeat(5000)),
            make_msg("tool", &"y".repeat(5000)),
            make_msg("tool", &"z".repeat(5000)),
        ];
        let budget = ToolPruneBudget {
            max_tool_result_chars: 5000,
            keep_recent_count: 1,
        };
        let records = prune_cold_tool_messages(&mut messages, &budget, None);
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].original_chars, 5000);
        assert_eq!(records[0].message_index, 0);
        assert!(records[0].pruned_at > 0);
    }

    #[test]
    fn prune_within_keep_count_does_nothing() {
        let mut messages = vec![make_msg("tool", "result1"), make_msg("tool", "result2")];
        let budget = ToolPruneBudget {
            max_tool_result_chars: 1, // Very small budget
            keep_recent_count: 2,     // But keep 2
        };
        let records = prune_cold_tool_messages(&mut messages, &budget, None);
        assert!(records.is_empty()); // Nothing pruned because we keep all 2
    }
}
