//! Trace journal — extends the trace ledger with transcript linking.
//!
//! The existing `trace_ledger.rs` handles append-only JSONL events
//! with an in-memory cache. This module adds the ability to link
//! trace events to specific transcript files (agent sessions,
//! subagent runs, compaction summaries) while maintaining the same
//! mechanical-only constraint: no semantic labels, no decision
//! fields, no business routing.

use std::path::{Path, PathBuf};

/// A trace journal entry that links a trace event to its transcript file.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct JournalEntry {
    pub trace_id: String,
    pub session_id: Option<String>,
    pub event_kind: String,
    pub source: String,
    pub timestamp: i64,
    /// Path to the related transcript file (e.g. agents/main/<session>.jsonl).
    pub transcript_path: Option<String>,
    /// Optional detail text (not a semantic label).
    pub detail: Option<String>,
}

/// Allowed journal event kinds — only mechanical events, no semantic labels.
const JOURNAL_ALLOWED_KINDS: &[&str] = &[
    "chat_message",
    "tool_call",
    "tool_result",
    "compact_boundary",
    "subagent_spawn",
    "subagent_complete",
    "skill_invoked",
    "profile_update",
    "error",
    "session_start",
    "session_end",
];

/// Validate a journal event kind.
pub fn validate_journal_kind(event_kind: &str) -> Result<(), String> {
    let normalized = event_kind.trim();
    if JOURNAL_ALLOWED_KINDS.contains(&normalized) {
        Ok(())
    } else {
        Err(format!(
            "unsupported journal event kind: '{}'. Allowed: {:?}",
            normalized, JOURNAL_ALLOWED_KINDS
        ))
    }
}

/// Create a new journal entry with validation.
pub fn create_entry(
    trace_id: &str,
    session_id: Option<&str>,
    event_kind: &str,
    source: &str,
    transcript_path: Option<&str>,
    detail: Option<&str>,
) -> Result<JournalEntry, String> {
    validate_journal_kind(event_kind)?;

    Ok(JournalEntry {
        trace_id: trace_id.to_string(),
        session_id: session_id.map(str::to_string),
        event_kind: event_kind.trim().to_string(),
        source: source.to_string(),
        timestamp: chrono::Utc::now().timestamp(),
        transcript_path: transcript_path.map(str::to_string),
        detail: detail.map(str::to_string),
    })
}

/// Append a journal entry to a JSONL file on disk.
pub fn append_to_file(dir: &Path, entry: &JournalEntry) -> Result<PathBuf, String> {
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    fs::create_dir_all(dir).map_err(|e| format!("failed to create journal directory: {e}"))?;

    let file_name = match &entry.session_id {
        Some(sid) => format!("{}.journal.jsonl", sid),
        None => "global.journal.jsonl".to_string(),
    };
    let path = dir.join(&file_name);

    let json =
        serde_json::to_string(entry).map_err(|e| format!("JSON serialization failed: {e}"))?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("failed to open journal file: {e}"))?;

    writeln!(file, "{}", json).map_err(|e| format!("failed to write journal entry: {e}"))?;

    Ok(path)
}

/// Read all journal entries from a JSONL file.
pub fn read_entries(path: &Path) -> Result<Vec<JournalEntry>, String> {
    use std::fs;
    use std::io::{BufRead, BufReader};

    let file = fs::File::open(path).map_err(|e| format!("failed to open journal file: {e}"))?;

    let reader = BufReader::new(file);
    let mut entries = Vec::new();
    for line in reader.lines() {
        let line = line.map_err(|e| format!("failed to read line: {e}"))?;
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let entry: JournalEntry = serde_json::from_str(trimmed)
            .map_err(|e| format!("failed to parse journal entry: {e}"))?;
        entries.push(entry);
    }
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_allowed_kinds() {
        for kind in JOURNAL_ALLOWED_KINDS {
            assert!(
                validate_journal_kind(kind).is_ok(),
                "expected '{}' allowed",
                kind
            );
        }
    }

    #[test]
    fn validate_rejects_semantic_kinds() {
        assert!(validate_journal_kind("decision").is_err());
        assert!(validate_journal_kind("task_stage").is_err());
        assert!(validate_journal_kind("proposal").is_err());
    }

    #[test]
    fn create_entry_valid() {
        let entry = create_entry(
            "trace-1",
            Some("sess-1"),
            "tool_call",
            "recall_agent",
            Some("agents/main/sess-1.jsonl"),
            Some("grep_memory"),
        );
        assert!(entry.is_ok());
        let entry = entry.unwrap();
        assert_eq!(entry.event_kind, "tool_call");
        assert_eq!(
            entry.transcript_path.as_deref(),
            Some("agents/main/sess-1.jsonl")
        );
    }

    #[test]
    fn create_entry_invalid_kind() {
        let entry = create_entry("t1", None, "semantic_analysis", "test", None, None);
        assert!(entry.is_err());
    }

    #[test]
    fn roundtrip_write_read() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();

        let e1 = create_entry(
            "t1",
            Some("s1"),
            "chat_message",
            "main",
            None,
            Some("hello"),
        )
        .expect("create");
        let e2 = create_entry(
            "t2",
            Some("s1"),
            "tool_call",
            "main",
            Some("trace.jsonl"),
            None,
        )
        .expect("create");

        let path = append_to_file(dir, &e1).expect("append e1");
        append_to_file(dir, &e2).expect("append e2");

        let entries = read_entries(&path).expect("read");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].trace_id, "t1");
        assert_eq!(entries[1].event_kind, "tool_call");
    }

    #[test]
    fn global_journal_when_no_session() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let dir = tmp.path();

        let entry =
            create_entry("t1", None, "error", "system", None, Some("oops")).expect("create");
        let path = append_to_file(dir, &entry).expect("append");
        assert!(path
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .contains("global"));
    }
}
