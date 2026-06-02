//! Subagent transcript store — append-only JSONL per subagent.
//!
//! Layout:
//! ```text
//! agents/subagents/<parent-session-id>/agent-<agent-id>.jsonl
//! ```
//!
//! Each line is a `SubagentEvent` serialized as JSON. The file is
//! append-only — no modification, no deletion. Used for replay,
//! audit, and context compression.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-03-subagent-task-runtime-plan.md` RP-2
//! - `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md` §4.3

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use super::types::SubagentEvent;

/// Path resolver for subagent transcripts.
#[derive(Debug, Clone)]
pub struct SubagentTranscriptPaths {
    /// `<data_dir>/agents/subagents/`
    pub subagents_root: PathBuf,
}

impl SubagentTranscriptPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        Self {
            subagents_root: data_dir.join("agents").join("subagents"),
        }
    }

    /// `<subagents_root>/<parent-session-id>/`
    pub fn parent_dir(&self, parent_session_id: &str) -> PathBuf {
        self.subagents_root.join(parent_session_id)
    }

    /// `<subagents_root>/<parent-session-id>/agent-<agent-id>.jsonl`
    pub fn transcript_path(&self, parent_session_id: &str, agent_id: &str) -> PathBuf {
        self.parent_dir(parent_session_id)
            .join(format!("agent-{}.jsonl", agent_id))
    }

    /// Ensure the parent directory exists.
    pub fn ensure_parent_dir(&self, parent_session_id: &str) -> std::io::Result<()> {
        fs::create_dir_all(self.parent_dir(parent_session_id))
    }
}

/// Append one event to a subagent's transcript JSONL file.
///
/// Creates the parent directory if needed. Each call appends one line.
pub fn append_event(
    paths: &SubagentTranscriptPaths,
    parent_session_id: &str,
    agent_id: &str,
    event: &SubagentEvent,
) -> std::io::Result<PathBuf> {
    paths.ensure_parent_dir(parent_session_id)?;

    let path = paths.transcript_path(parent_session_id, agent_id);
    let json = serde_json::to_string(event).map_err(|e| {
        std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string())
    })?;

    let mut f = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    writeln!(f, "{}", json)?;
    f.flush()?;

    Ok(path)
}

/// Read all events from a subagent's transcript.
pub fn read_events(
    paths: &SubagentTranscriptPaths,
    parent_session_id: &str,
    agent_id: &str,
) -> std::io::Result<Vec<SubagentEvent>> {
    let path = paths.transcript_path(parent_session_id, agent_id);
    let content = fs::read_to_string(&path)?;
    let mut events = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<SubagentEvent>(trimmed) {
            Ok(ev) => events.push(ev),
            Err(e) => {
                log::warn!(
                    "[subagent] failed to parse transcript line: {} (parent={}, agent={})",
                    e,
                    parent_session_id,
                    agent_id
                );
            }
        }
    }
    Ok(events)
}

/// Check if a transcript file exists for the given agent.
pub fn transcript_exists(
    paths: &SubagentTranscriptPaths,
    parent_session_id: &str,
    agent_id: &str,
) -> bool {
    paths
        .transcript_path(parent_session_id, agent_id)
        .exists()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::subagent::types::SubagentEvent;

    fn make_paths() -> (tempfile::TempDir, SubagentTranscriptPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = SubagentTranscriptPaths::from_data_dir(tmp.path());
        (tmp, paths)
    }

    #[test]
    fn append_creates_jsonl_file() {
        let (_tmp, paths) = make_paths();
        let ev = SubagentEvent::Directive {
            ts_ms: 1716800000000,
            text: "search for X".into(),
            allowed_tools: vec!["read".into(), "grep".into()],
            max_turns: 8,
        };
        let path = append_event(&paths, "parent-001", "agent-001", &ev).unwrap();
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = content.lines().collect();
        assert_eq!(lines.len(), 1);
        let parsed: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
        assert_eq!(parsed["kind"], "directive");
        assert_eq!(parsed["text"], "search for X");
    }

    #[test]
    fn multiple_appends_accumulate() {
        let (_tmp, paths) = make_paths();
        for i in 0..5 {
            let ev = SubagentEvent::ToolCall {
                ts_ms: 1716800000000 + i * 1000,
                step: i as u32,
                tool_name: "read".into(),
                arguments: serde_json::json!({"path": format!("file-{}", i)}),
            };
            append_event(&paths, "p1", "a1", &ev).unwrap();
        }
        let events = read_events(&paths, "p1", "a1").unwrap();
        assert_eq!(events.len(), 5);
    }

    #[test]
    fn read_events_from_nonexistent_file_returns_empty() {
        let (_tmp, paths) = make_paths();
        let events = read_events(&paths, "no-parent", "no-agent").unwrap();
        assert!(events.is_empty());
    }

    #[test]
    fn transcript_exists_returns_false_for_missing() {
        let (_tmp, paths) = make_paths();
        assert!(!transcript_exists(&paths, "p", "a"));
    }

    #[test]
    fn transcript_exists_returns_true_after_append() {
        let (_tmp, paths) = make_paths();
        let ev = SubagentEvent::Directive {
            ts_ms: 0,
            text: "test".into(),
            allowed_tools: vec![],
            max_turns: 1,
        };
        append_event(&paths, "p", "a", &ev).unwrap();
        assert!(transcript_exists(&paths, "p", "a"));
    }

    #[test]
    fn all_event_kinds_roundtrip() {
        let (_tmp, paths) = make_paths();
        let events = vec![
            SubagentEvent::Directive {
                ts_ms: 100,
                text: "d".into(),
                allowed_tools: vec!["read".into()],
                max_turns: 5,
            },
            SubagentEvent::AssistantMessage {
                ts_ms: 200,
                step: 0,
                content: "thinking...".into(),
            },
            SubagentEvent::ToolCall {
                ts_ms: 300,
                step: 0,
                tool_name: "read".into(),
                arguments: serde_json::json!({"path": "test.md"}),
            },
            SubagentEvent::ToolResult {
                ts_ms: 400,
                step: 0,
                tool_name: "read".into(),
                ok: true,
                duration_ms: 50,
                error: None,
            },
            SubagentEvent::Error {
                ts_ms: 500,
                step: 1,
                message: "timeout".into(),
            },
            SubagentEvent::FinalResult {
                ts_ms: 600,
                steps_used: 2,
                final_text: "done".into(),
                output_path: Some("agents/tasks/t1.output.md".into()),
            },
        ];
        for ev in &events {
            append_event(&paths, "p2", "a2", ev).unwrap();
        }
        let read_back = read_events(&paths, "p2", "a2").unwrap();
        assert_eq!(read_back.len(), 6);
        // Verify first and last.
        assert!(matches!(read_back[0], SubagentEvent::Directive { .. }));
        assert!(matches!(read_back[5], SubagentEvent::FinalResult { .. }));
    }

    #[test]
    fn parent_dir_is_created_automatically() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = SubagentTranscriptPaths::from_data_dir(tmp.path());
        assert!(!paths.subagents_root.exists());
        let ev = SubagentEvent::Directive {
            ts_ms: 0,
            text: "x".into(),
            allowed_tools: vec![],
            max_turns: 1,
        };
        append_event(&paths, "new-parent", "new-agent", &ev).unwrap();
        assert!(paths.parent_dir("new-parent").exists());
    }
}
