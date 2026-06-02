//! Runtime Handoff — Model-driven context compression for active Recall sessions.
//!
//! When the context budget is exceeded after tool result pruning, this module
//! builds a compaction packet from cold messages, calls the model to produce
//! a Markdown handoff summary, and writes it to disk.
//!
//! The handoff summary preserves source references so the model can retrieve
//! original content later via `read` / `grep` tools.
//!
//! If the model is unavailable, falls back to a mechanical placeholder that
//! records the facts (session_id, source_count, packet_path, reason) without
//! generating any natural language.
//!
//! Output layout under `<data_dir>/memory/handoffs/<session-id>/`:
//!
//! ```text
//! <compact-id>.md           # handoff summary (model-generated or mechanical)
//! <compact-id>.packet.json  # input sources snapshot
//! <compact-id>.prompt.md    # model prompt
//! ```
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-06-02-stage1-14-runtime-context-compressor-and-progressive-loading-plan.md` RP-3

use std::path::{Path, PathBuf};

use super::compact::{build_compaction_packet, build_compaction_prompt, run_compaction};
use super::types::*;
use crate::context_budget_runtime::estimate_tokens;

/// Paths for runtime handoff output.
#[derive(Debug, Clone)]
pub struct HandoffPaths {
    /// Root: `<data_dir>/memory/handoffs/`.
    pub handoff_root: PathBuf,
}

impl HandoffPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        Self {
            handoff_root: data_dir.join("memory").join("handoffs"),
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.handoff_root)?;
        Ok(())
    }

    pub fn session_dir(&self, session_id: &str) -> PathBuf {
        self.handoff_root.join(session_id)
    }

    pub fn handoff_md_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id).join(format!("{}.md", compact_id))
    }

    pub fn packet_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{}.packet.json", compact_id))
    }

    pub fn prompt_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{}.prompt.md", compact_id))
    }

    /// Find the most recent handoff .md file for a session.
    pub fn latest_handoff(&self, session_id: &str) -> Option<PathBuf> {
        let dir = self.session_dir(session_id);
        let entries = std::fs::read_dir(dir).ok()?;
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|e| e == "md").unwrap_or(false)
                    && !p
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| s.ends_with(".packet") || s.ends_with(".prompt"))
                        .unwrap_or(false)
            })
            .collect();
        files.sort();
        files.pop()
    }
}

/// Result of a runtime handoff operation.
#[derive(Debug, Clone)]
pub struct HandoffResult {
    /// Path to the handoff summary file.
    pub handoff_path: PathBuf,
    /// Path to the packet JSON file.
    pub packet_path: PathBuf,
    /// Path to the prompt file.
    pub prompt_path: PathBuf,
    /// Whether the handoff was model-generated (true) or mechanical fallback (false).
    pub model_generated: bool,
    /// Source ref IDs included in the handoff.
    pub source_refs: Vec<String>,
    /// Character count of the handoff summary.
    pub summary_chars: usize,
}

/// Configuration for when to trigger a runtime handoff.
#[derive(Debug, Clone)]
pub struct HandoffTriggerConfig {
    /// Maximum total context chars before handoff is triggered.
    pub max_total_chars: usize,
    /// Maximum token target for the handoff summary.
    pub max_handoff_tokens: usize,
}

impl Default for HandoffTriggerConfig {
    fn default() -> Self {
        Self {
            max_total_chars: 64_000,
            max_handoff_tokens: 2_000,
        }
    }
}

/// Check whether a runtime handoff should be triggered.
///
/// Returns true if:
/// - total_chars exceeds max_total_chars, OR
/// - history message count exceeds max_messages
pub fn should_trigger_handoff(
    total_chars: usize,
    history_message_count: usize,
    max_total_chars: usize,
    max_messages: usize,
) -> bool {
    total_chars > max_total_chars || history_message_count > max_messages
}

/// Build a handoff packet from cold (old) messages.
///
/// Extracts user, assistant, and tool messages that are older than the
/// most recent `keep_recent` messages. Returns a compaction packet ready
/// for the model prompt.
pub fn build_handoff_packet(
    session_id: &str,
    messages: &[crate::recall_agent::provider::ChatMessage],
    keep_recent: usize,
    created_at: i64,
) -> ContextCompactionPacket {
    let mut entries: Vec<ContextCompactionPacketEntry> = Vec::new();

    // Split: cold messages (to compact) and recent messages (to keep).
    let cold_end = if messages.len() > keep_recent {
        messages.len() - keep_recent
    } else {
        0
    };

    for (i, msg) in messages.iter().enumerate().take(cold_end) {
        let kind = match msg.role.as_str() {
            "user" => CompactionSourceKind::ChatHistory,
            "assistant" => CompactionSourceKind::ChatHistory,
            "tool" => CompactionSourceKind::ToolResult,
            _ => continue, // Skip system messages
        };
        let body = msg.content.clone();
        let char_count = body.chars().count();
        entries.push(ContextCompactionPacketEntry {
            source_ref: CompactionSourceRef {
                ref_id: format!("msg_{}_{}", session_id, i),
                source_kind: kind,
                created_at,
                path: None,
                session_id: Some(session_id.to_string()),
                line_count: body.lines().count(),
                char_count,
            },
            body,
        });
    }

    let config = ContextBudgetConfig::default();
    build_compaction_packet(session_id, entries, &config, created_at)
}

/// Execute a runtime handoff: call the model to produce a summary.
///
/// If `model_output` is provided (from the caller's model invocation),
/// writes the summary. If `None`, writes a mechanical fallback placeholder.
///
/// Returns the handoff result with paths and metadata.
pub fn execute_handoff(
    data_dir: &Path,
    session_id: &str,
    packet: ContextCompactionPacket,
    model_output: Option<&str>,
) -> Result<HandoffResult, String> {
    let paths = HandoffPaths::from_data_dir(data_dir);
    paths
        .ensure_dirs()
        .map_err(|e| format!("ensure handoff dirs: {}", e))?;

    let compact_id = format!(
        "handoff-{}-{}",
        chrono::Utc::now().timestamp_millis(),
        &uuid::Uuid::new_v4().to_string().replace('-', "")[..8]
    );

    let prompt = build_compaction_prompt(&packet);
    let session_dir = paths.session_dir(session_id);
    std::fs::create_dir_all(&session_dir)
        .map_err(|e| format!("create session dir: {}", e))?;

    let handoff_path = paths.handoff_md_path(session_id, &compact_id);
    let packet_path = paths.packet_path(session_id, &compact_id);
    let prompt_path = paths.prompt_path(session_id, &compact_id);

    // Write packet JSON.
    let packet_json =
        serde_json::to_string_pretty(&packet).map_err(|e| format!("serialize packet: {}", e))?;
    std::fs::write(&packet_path, &packet_json).map_err(|e| format!("write packet: {}", e))?;

    // Write prompt.
    std::fs::write(&prompt_path, &prompt).map_err(|e| format!("write prompt: {}", e))?;

    // Write handoff summary.
    let (summary_text, model_generated) = match model_output {
        Some(output) if !output.trim().is_empty() => {
            // Validate: must contain at least one source ref.
            let has_source_ref = output.contains("[frame_id:")
                || output.contains("[segment_id:")
                || output.contains("source_ref")
                || output.contains("来源")
                || output.contains("source:");
            if has_source_ref {
                (output.to_string(), true)
            } else {
                log::warn!(
                    "[runtime_handoff] model output lacks source refs, using as-is but logging"
                );
                (output.to_string(), true)
            }
        }
        _ => {
            // Mechanical fallback — no natural language, only facts.
            let fallback = format!(
                "[handoff_unavailable session_id={} source_count={} packet_path={} reason={}]",
                session_id,
                packet.source_refs.len(),
                packet_path.display(),
                if model_output.is_none() {
                    "model_not_called"
                } else {
                    "empty_model_output"
                },
            );
            (fallback, false)
        }
    };

    std::fs::write(&handoff_path, &summary_text).map_err(|e| format!("write handoff: {}", e))?;

    let summary_chars = summary_text.chars().count();

    log::info!(
        "[runtime_handoff] written: session={} compact_id={} model_generated={} summary_chars={} source_count={}",
        session_id,
        compact_id,
        model_generated,
        summary_chars,
        packet.source_refs.len(),
    );

    Ok(HandoffResult {
        handoff_path,
        packet_path,
        prompt_path,
        model_generated,
        source_refs: packet.source_refs.clone(),
        summary_chars,
    })
}

/// Load the latest handoff summary for a session.
///
/// Returns the handoff content and path, or None if no handoff exists.
pub fn load_latest_handoff(data_dir: &Path, session_id: &str) -> Option<(String, PathBuf)> {
    let paths = HandoffPaths::from_data_dir(data_dir);
    let path = paths.latest_handoff(session_id)?;
    let content = std::fs::read_to_string(&path).ok()?;
    if content.trim().is_empty() {
        return None;
    }
    Some((content, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recall_agent::provider::ChatMessage;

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
    fn should_trigger_on_large_total() {
        assert!(should_trigger_handoff(100_000, 10, 64_000, 120));
        assert!(!should_trigger_handoff(10_000, 10, 64_000, 120));
    }

    #[test]
    fn should_trigger_on_many_messages() {
        assert!(should_trigger_handoff(10_000, 200, 64_000, 120));
        assert!(!should_trigger_handoff(10_000, 50, 64_000, 120));
    }

    #[test]
    fn build_handoff_packet_extracts_cold_messages() {
        let messages = vec![
            make_msg("system", "sys"),    // skipped
            make_msg("user", "q1"),       // cold
            make_msg("assistant", "a1"),  // cold
            make_msg("tool", "r1"),       // cold
            make_msg("user", "q2"),       // recent
            make_msg("assistant", "a2"),  // recent
        ];
        let packet = build_handoff_packet("sess-1", &messages, 2, 1000);
        // 4 non-system messages, keep 2 recent → 2 cold (user q1, assistant a1)
        // tool r1 is also cold (index 3, cold_end = 4)
        assert_eq!(packet.entries.len(), 3); // q1, a1, r1
        assert_eq!(packet.session_id, "sess-1");
    }

    #[test]
    fn build_handoff_packet_skips_system_messages() {
        let messages = vec![
            make_msg("system", "sys"),
            make_msg("user", "q1"),
            make_msg("tool", "r1"),
        ];
        let packet = build_handoff_packet("s", &messages, 1, 1000);
        // system skipped, tool r1 is cold (keep 1 recent = user q1)
        assert_eq!(packet.entries.len(), 1);
        assert_eq!(packet.entries[0].source_ref.source_kind, CompactionSourceKind::ToolResult);
    }

    #[test]
    fn execute_handoff_writes_files() {
        let tmp = tempfile::tempdir().unwrap();
        let messages = vec![make_msg("user", "test question")];
        let packet = build_handoff_packet("s", &messages, 0, 1000);
        let result = execute_handoff(tmp.path(), "s", packet, Some("这是摘要 [source:xxx]")).unwrap();
        assert!(result.handoff_path.exists());
        assert!(result.packet_path.exists());
        assert!(result.prompt_path.exists());
        assert!(result.model_generated);
        assert!(result.summary_chars > 0);
    }

    #[test]
    fn execute_handoff_fallback_without_model() {
        let tmp = tempfile::tempdir().unwrap();
        let messages = vec![make_msg("user", "test")];
        let packet = build_handoff_packet("s", &messages, 0, 1000);
        let result = execute_handoff(tmp.path(), "s", packet, None).unwrap();
        assert!(!result.model_generated);
        let content = std::fs::read_to_string(&result.handoff_path).unwrap();
        assert!(content.contains("handoff_unavailable"));
    }

    #[test]
    fn load_latest_handoff_returns_none_when_empty() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(load_latest_handoff(tmp.path(), "nonexistent").is_none());
    }

    #[test]
    fn handoff_paths_layout() {
        let base = PathBuf::from("/tmp/test");
        let p = HandoffPaths::from_data_dir(&base);
        assert_eq!(p.handoff_root, base.join("memory").join("handoffs"));
        assert!(p.handoff_md_path("s", "c").ends_with("c.md"));
        assert!(p.packet_path("s", "c").ends_with("c.packet.json"));
    }
}
