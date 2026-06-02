//! Core compaction logic.
//!
//! This module provides the mechanical functions to:
//! 1. Evaluate whether compaction is needed (budget check).
//! 2. Build a packet from source entries.
//! 3. Build a prompt for the model.
//! 4. Execute compaction (call model, write artifacts).
//!
//! All triggers are mechanical budget checks. No semantic filtering.

use super::paths::ContextCompactorPaths;
use super::types::*;
use std::path::Path;

/// Estimate token count from character count (chars / 4).
fn estimate_tokens(char_count: usize) -> usize {
    char_count.div_ceil(4)
}

/// Generate a unique compact ID.
fn new_compact_id() -> String {
    let now = chrono::Utc::now().timestamp_millis();
    let rand = uuid::Uuid::new_v4().to_string().replace('-', "")[..8].to_string();
    format!("compact-{now}-{rand}")
}

/// Evaluate whether compaction is needed based on budget thresholds.
///
/// This is a pure mechanical check — no semantic filtering.
pub fn evaluate_compaction_trigger(
    sources: &[CompactionSourceRef],
    config: &ContextBudgetConfig,
) -> CompactionTrigger {
    let mut reasons = Vec::new();
    let mut trigger_source_refs = Vec::new();

    // Check per-category budgets
    let mut chat_chars = 0usize;
    let mut tool_chars = 0usize;
    let mut world_chars = 0usize;

    for source in sources {
        match source.source_kind {
            CompactionSourceKind::ChatHistory => chat_chars += source.char_count,
            CompactionSourceKind::ToolResult => tool_chars += source.char_count,
            CompactionSourceKind::WorldFacts => world_chars += source.char_count,
            _ => {}
        }
        trigger_source_refs.push(source.ref_id.clone());
    }

    if chat_chars > config.max_chat_history_chars {
        reasons.push(CompactionTriggerReason::ChatHistoryBudgetExceeded {
            char_count: chat_chars,
            max_chars: config.max_chat_history_chars,
        });
    }
    if tool_chars > config.max_tool_result_chars {
        reasons.push(CompactionTriggerReason::ToolResultBudgetExceeded {
            char_count: tool_chars,
            max_chars: config.max_tool_result_chars,
        });
    }
    if world_chars > config.max_world_excerpt_chars {
        reasons.push(CompactionTriggerReason::WorldExcerptBudgetExceeded {
            char_count: world_chars,
            max_chars: config.max_world_excerpt_chars,
        });
    }

    let total_chars: usize = sources.iter().map(|s| s.char_count).sum();
    if total_chars > config.max_total_context_chars {
        reasons.push(CompactionTriggerReason::TotalContextBudgetExceeded {
            char_count: total_chars,
            max_chars: config.max_total_context_chars,
        });
    }

    trigger_source_refs.sort();
    trigger_source_refs.dedup();

    CompactionTrigger {
        should_compact: !reasons.is_empty(),
        reasons,
        trigger_source_refs,
    }
}

/// Build a compaction packet from source entries.
///
/// Caps total character count to `max_total_context_chars` by truncating
/// entries in order.
pub fn build_compaction_packet(
    session_id: &str,
    entries: Vec<ContextCompactionPacketEntry>,
    config: &ContextBudgetConfig,
    created_at: i64,
) -> ContextCompactionPacket {
    let compact_id = new_compact_id();
    let packet_id = format!("packet-{compact_id}");

    let mut total_line_count = 0usize;
    let mut total_char_count = 0usize;
    let mut capped_entries = Vec::new();

    for entry in entries {
        if total_char_count >= config.max_total_context_chars {
            break;
        }
        let remaining = config.max_total_context_chars - total_char_count;
        let body = take_char_prefix(&entry.body, remaining);
        let line_count = body.lines().count();
        let char_count = body.chars().count();

        total_line_count += line_count;
        total_char_count += char_count;
        capped_entries.push(ContextCompactionPacketEntry {
            source_ref: CompactionSourceRef {
                line_count,
                char_count,
                ..entry.source_ref
            },
            body,
        });
    }

    let source_refs = capped_entries
        .iter()
        .map(|e| e.source_ref.ref_id.clone())
        .collect();

    ContextCompactionPacket {
        packet_id,
        session_id: session_id.to_string(),
        created_at,
        source_refs,
        entries: capped_entries,
        total_line_count,
        total_char_count,
        token_estimate: estimate_tokens(total_char_count),
    }
}

/// Build a prompt for the model to produce a compact summary.
///
/// The prompt asks for a plain-text summary — no JSON, no schema, no
/// structured fields. The model decides what to keep.
pub fn build_compaction_prompt(packet: &ContextCompactionPacket) -> String {
    let source_refs_json =
        serde_json::to_string_pretty(&packet.source_refs).unwrap_or_else(|_| "[]".to_string());
    let entries = packet
        .entries
        .iter()
        .map(|entry| {
            format!(
                "SOURCE_REF: {}\nSOURCE_KIND: {:?}\nBODY:\n{}",
                entry.source_ref.ref_id, entry.source_ref.source_kind, entry.body
            )
        })
        .collect::<Vec<_>>()
        .join("\n---\n");

    format!(
        r#"你正在执行 Cozmio 的上下文压缩。

你的任务是把下面的源材料压缩成一段简洁的中文摘要，帮助未来的对话能快速恢复上下文。

规则：
- 只保留对未来继续工作有用的信息：用户在做什么、关键决定、文件路径、错误、下一步。
- 保留 source_refs 引用（如 [frame_id:XXX] 或 [segment_id:XXX]），方便后续检索。
- 不要输出 JSON、schema、后端字段、生命周期指令。
- 不要编造用户意图。只压缩已有事实。
- 输出纯文本 Markdown，不是结构化数据。

源材料统计：
- packet_id: {packet_id}
- session_id: {session_id}
- created_at: {created_at}
- source_count: {source_count}
- total_line_count: {total_line_count}
- total_char_count: {total_char_count}
- token_estimate: {token_estimate}

可用 source_refs：
{source_refs_json}

源材料：
{entries}
"#,
        packet_id = packet.packet_id,
        session_id = packet.session_id,
        created_at = packet.created_at,
        source_count = packet.entries.len(),
        total_line_count = packet.total_line_count,
        total_char_count = packet.total_char_count,
        token_estimate = packet.token_estimate,
    )
}

/// Execute a compaction run: write packet, prompt, and (if model output
/// provided) summary to disk.
///
/// This function does NOT call the model — it only writes artifacts.
/// The caller is responsible for calling the model with the prompt and
/// passing the response text.
pub fn run_compaction(
    paths: &ContextCompactorPaths,
    session_id: &str,
    packet: ContextCompactionPacket,
    prompt: &str,
    model_output: Option<&str>,
    created_at: i64,
) -> ContextCompactionResult {
    let compact_id = new_compact_id();
    let session_dir = paths.session_dir(session_id);

    if let Err(e) = std::fs::create_dir_all(&session_dir) {
        return ContextCompactionResult {
            status: CompactionResultStatus::Failed,
            packet_path: None,
            prompt_path: None,
            summary_path: None,
            source_refs: packet.source_refs,
            session_id: session_id.to_string(),
            compact_id,
            executed_at: created_at,
            failure_reason: Some(format!("create_dir_failed: {e}")),
        };
    }

    // Write packet JSON
    let packet_path = paths.packet_path(session_id, &compact_id);
    if let Err(e) = write_json(&packet_path, &packet) {
        return ContextCompactionResult {
            status: CompactionResultStatus::Failed,
            packet_path: None,
            prompt_path: None,
            summary_path: None,
            source_refs: packet.source_refs,
            session_id: session_id.to_string(),
            compact_id,
            executed_at: created_at,
            failure_reason: Some(format!("write_packet_failed: {e}")),
        };
    }

    // Write prompt
    let prompt_path = paths.prompt_path(session_id, &compact_id);
    if let Err(e) = std::fs::write(&prompt_path, prompt) {
        return ContextCompactionResult {
            status: CompactionResultStatus::Failed,
            packet_path: Some(packet_path.display().to_string()),
            prompt_path: None,
            summary_path: None,
            source_refs: packet.source_refs,
            session_id: session_id.to_string(),
            compact_id,
            executed_at: created_at,
            failure_reason: Some(format!("write_prompt_failed: {e}")),
        };
    }

    // Write summary if model output is provided
    let summary_path = if let Some(output) = model_output {
        let summary_path = paths.summary_path(session_id, &compact_id);
        let source_refs_json =
            serde_json::to_string(&packet.source_refs).unwrap_or_else(|_| "[]".to_string());
        let summary_content = format!(
            "# Context Compact Summary\n\nsource_refs: {source_refs_json}\nsession_id: {session_id}\ncompact_id: {compact_id}\ncreated_at: {created_at}\n\n{output}\n",
        );
        match std::fs::write(&summary_path, summary_content) {
            Ok(()) => Some(summary_path.display().to_string()),
            Err(e) => {
                return ContextCompactionResult {
                    status: CompactionResultStatus::Failed,
                    packet_path: Some(packet_path.display().to_string()),
                    prompt_path: Some(prompt_path.display().to_string()),
                    summary_path: None,
                    source_refs: packet.source_refs,
                    session_id: session_id.to_string(),
                    compact_id,
                    executed_at: created_at,
                    failure_reason: Some(format!("write_summary_failed: {e}")),
                };
            }
        }
    } else {
        None
    };

    let status = if summary_path.is_some() {
        CompactionResultStatus::Applied
    } else {
        CompactionResultStatus::Skipped
    };

    ContextCompactionResult {
        status,
        packet_path: Some(packet_path.display().to_string()),
        prompt_path: Some(prompt_path.display().to_string()),
        summary_path,
        source_refs: packet.source_refs,
        session_id: session_id.to_string(),
        compact_id,
        executed_at: created_at,
        failure_reason: None,
    }
}

fn take_char_prefix(value: &str, max_chars: usize) -> String {
    value.chars().take(max_chars).collect()
}

fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let body = serde_json::to_string_pretty(value).map_err(|e| e.to_string())?;
    std::fs::write(path, body).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_source(
        ref_id: &str,
        kind: CompactionSourceKind,
        char_count: usize,
    ) -> CompactionSourceRef {
        CompactionSourceRef {
            ref_id: ref_id.to_string(),
            source_kind: kind,
            created_at: 1000,
            path: None,
            session_id: Some("sess-1".to_string()),
            line_count: char_count / 20,
            char_count,
        }
    }

    fn make_entry(ref_id: &str, kind: CompactionSourceKind, body: &str) -> ContextCompactionPacketEntry {
        ContextCompactionPacketEntry {
            source_ref: CompactionSourceRef {
                ref_id: ref_id.to_string(),
                source_kind: kind,
                created_at: 1000,
                path: None,
                session_id: Some("sess-1".to_string()),
                line_count: body.lines().count(),
                char_count: body.chars().count(),
            },
            body: body.to_string(),
        }
    }

    #[test]
    fn evaluate_trigger_no_compaction_when_under_budget() {
        let config = ContextBudgetConfig::default();
        let sources = vec![
            make_source("chat", CompactionSourceKind::ChatHistory, 1000),
            make_source("tool", CompactionSourceKind::ToolResult, 500),
        ];
        let trigger = evaluate_compaction_trigger(&sources, &config);
        assert!(!trigger.should_compact);
        assert!(trigger.reasons.is_empty());
    }

    #[test]
    fn evaluate_trigger_fires_on_chat_budget_exceeded() {
        let config = ContextBudgetConfig {
            max_chat_history_chars: 100,
            ..Default::default()
        };
        let sources = vec![make_source(
            "chat",
            CompactionSourceKind::ChatHistory,
            200,
        )];
        let trigger = evaluate_compaction_trigger(&sources, &config);
        assert!(trigger.should_compact);
        assert!(matches!(
            trigger.reasons[0],
            CompactionTriggerReason::ChatHistoryBudgetExceeded { .. }
        ));
    }

    #[test]
    fn evaluate_trigger_fires_on_total_budget_exceeded() {
        let config = ContextBudgetConfig {
            max_total_context_chars: 100,
            max_chat_history_chars: 10000,
            max_tool_result_chars: 10000,
            max_world_excerpt_chars: 10000,
        };
        let sources = vec![
            make_source("chat", CompactionSourceKind::ChatHistory, 60),
            make_source("tool", CompactionSourceKind::ToolResult, 60),
        ];
        let trigger = evaluate_compaction_trigger(&sources, &config);
        assert!(trigger.should_compact);
        assert!(matches!(
            trigger.reasons[0],
            CompactionTriggerReason::TotalContextBudgetExceeded { .. }
        ));
    }

    #[test]
    fn build_packet_caps_to_max_chars() {
        let config = ContextBudgetConfig {
            max_total_context_chars: 100,
            ..Default::default()
        };
        let entries = vec![
            make_entry("a", CompactionSourceKind::ChatHistory, &"x".repeat(80)),
            make_entry("b", CompactionSourceKind::ToolResult, &"y".repeat(80)),
        ];
        let packet = build_compaction_packet("sess-1", entries, &config, 2000);
        assert!(packet.total_char_count <= 100);
        // Second entry should be truncated or excluded
        assert!(packet.entries.len() <= 2);
    }

    #[test]
    fn build_prompt_contains_source_refs_and_entries() {
        let entries = vec![make_entry(
            "chat:1",
            CompactionSourceKind::ChatHistory,
            "用户问了什么",
        )];
        let config = ContextBudgetConfig::default();
        let packet = build_compaction_packet("sess-1", entries, &config, 2000);
        let prompt = build_compaction_prompt(&packet);
        assert!(prompt.contains("chat:1"));
        assert!(prompt.contains("用户问了什么"));
        assert!(prompt.contains("source_refs"));
    }

    #[test]
    fn run_compaction_writes_packet_and_prompt() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = ContextCompactorPaths::from_data_dir(tmp.path());
        let entries = vec![make_entry(
            "test",
            CompactionSourceKind::ChatHistory,
            "test body",
        )];
        let config = ContextBudgetConfig::default();
        let packet = build_compaction_packet("sess-1", entries, &config, 2000);
        let prompt = build_compaction_prompt(&packet);
        let result = run_compaction(&paths, "sess-1", packet, &prompt, None, 2000);

        assert_eq!(result.status, CompactionResultStatus::Skipped);
        assert!(result.packet_path.is_some());
        assert!(result.prompt_path.is_some());
        assert!(result.summary_path.is_none());

        // Verify files exist
        let packet_file = std::path::PathBuf::from(result.packet_path.unwrap());
        let prompt_file = std::path::PathBuf::from(result.prompt_path.unwrap());
        assert!(packet_file.exists());
        assert!(prompt_file.exists());
    }

    #[test]
    fn run_compaction_writes_summary_when_model_output_provided() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = ContextCompactorPaths::from_data_dir(tmp.path());
        let entries = vec![make_entry(
            "test",
            CompactionSourceKind::ChatHistory,
            "test body",
        )];
        let config = ContextBudgetConfig::default();
        let packet = build_compaction_packet("sess-1", entries, &config, 2000);
        let prompt = build_compaction_prompt(&packet);
        let summary = "# 压缩摘要\n\n用户在测试。";
        let result = run_compaction(&paths, "sess-1", packet, &prompt, Some(summary), 2000);

        assert_eq!(result.status, CompactionResultStatus::Applied);
        assert!(result.summary_path.is_some());

        let summary_file = std::path::PathBuf::from(result.summary_path.unwrap());
        assert!(summary_file.exists());
        let content = std::fs::read_to_string(&summary_file).unwrap();
        assert!(content.contains("用户在测试"));
        assert!(content.contains("source_refs"));
    }

    #[test]
    fn run_compaction_preserves_source_refs_in_summary() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = ContextCompactorPaths::from_data_dir(tmp.path());
        let entries = vec![make_entry(
            "ref:abc",
            CompactionSourceKind::ToolResult,
            "tool output",
        )];
        let config = ContextBudgetConfig::default();
        let packet = build_compaction_packet("sess-1", entries, &config, 2000);
        let prompt = build_compaction_prompt(&packet);
        let result = run_compaction(
            &paths,
            "sess-1",
            packet,
            &prompt,
            Some("summary text"),
            2000,
        );

        let summary_file = std::path::PathBuf::from(result.summary_path.unwrap());
        let content = std::fs::read_to_string(&summary_file).unwrap();
        assert!(content.contains("ref:abc"));
    }
}
