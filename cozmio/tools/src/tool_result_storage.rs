//! Shared provenance and storage contracts for large tool results.
//!
//! This module is intentionally contract-only in this slice. Handlers opt into
//! it as they add persisted output support.

use std::path::Path;

use serde::{Deserialize, Serialize};

pub const MAX_INLINE_RESULT_CHARS: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultRange {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_line: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub start_byte: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end_byte: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolResultProvenance {
    pub tool_name: String,
    pub requested_ref: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resolved_ref: Option<String>,
    pub source_kind: String,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trace_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<ResultRange>,
    pub truncated: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_size: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub persisted_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersistedToolResult {
    pub tool_name: String,
    pub original_size: usize,
    pub persisted_path: String,
    pub created_at: String,
    pub session_id: String,
    pub step: u32,
}

impl ToolResultProvenance {
    pub fn new(
        tool_name: impl Into<String>,
        requested_ref: impl Into<String>,
        source_kind: impl Into<String>,
    ) -> Self {
        Self {
            tool_name: tool_name.into(),
            requested_ref: requested_ref.into(),
            resolved_ref: None,
            source_kind: source_kind.into(),
            created_at: chrono::Utc::now().to_rfc3339(),
            trace_id: None,
            session_id: None,
            range: None,
            truncated: false,
            original_size: None,
            persisted_path: None,
        }
    }

    pub fn with_resolved_ref(mut self, resolved_ref: impl Into<String>) -> Self {
        self.resolved_ref = Some(resolved_ref.into());
        self
    }

    pub fn with_trace_id(mut self, trace_id: impl Into<String>) -> Self {
        self.trace_id = Some(trace_id.into());
        self
    }

    pub fn with_session_id(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }

    pub fn with_range(mut self, range: ResultRange) -> Self {
        self.range = Some(range);
        self
    }

    pub fn with_truncation(
        mut self,
        original_size: usize,
        persisted_path: impl Into<String>,
    ) -> Self {
        self.truncated = true;
        self.original_size = Some(original_size);
        self.persisted_path = Some(persisted_path.into());
        self
    }
}

pub fn should_persist_result(result_chars: usize, _tool_name: &str) -> bool {
    result_chars > MAX_INLINE_RESULT_CHARS
}

pub fn persist_tool_result(
    data_dir: &Path,
    session_id: &str,
    step: u32,
    tool_name: &str,
    result: &str,
) -> Result<PersistedToolResult, String> {
    let safe_session_id = safe_path_segment(session_id);
    let safe_tool_name = safe_path_segment(tool_name);
    let dir = data_dir.join("tool_results").join(&safe_session_id);
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("create tool_results dir {} failed: {e}", dir.display()))?;

    let filename = format!("step_{step:04}_{safe_tool_name}.txt");
    let path = dir.join(&filename);
    std::fs::write(&path, result)
        .map_err(|e| format!("write persisted tool result {} failed: {e}", path.display()))?;

    Ok(PersistedToolResult {
        tool_name: tool_name.to_string(),
        original_size: result.len(),
        persisted_path: format!("tool_results/{safe_session_id}/{filename}"),
        created_at: chrono::Utc::now().to_rfc3339(),
        session_id: session_id.to_string(),
        step,
    })
}

pub fn build_persisted_reference(persisted: &PersistedToolResult) -> String {
    format!(
        "<persisted-output path=\"{}\" size=\"{}\" tool=\"{}\" />",
        persisted.persisted_path, persisted.original_size, persisted.tool_name
    )
}

fn safe_path_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "unknown".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read::tool_read, ToolContext};

    #[test]
    fn provenance_records_required_source_fields() {
        let provenance = ToolResultProvenance::new("edit", "memory/test.md", "file")
            .with_resolved_ref("C:/tmp/memory/test.md")
            .with_trace_id("trace-1")
            .with_session_id("session-1");

        assert_eq!(provenance.tool_name, "edit");
        assert_eq!(provenance.requested_ref, "memory/test.md");
        assert_eq!(provenance.source_kind, "file");
        assert!(provenance.created_at.contains('T'));
        assert_eq!(
            provenance.resolved_ref.as_deref(),
            Some("C:/tmp/memory/test.md")
        );
        assert_eq!(provenance.trace_id.as_deref(), Some("trace-1"));
        assert_eq!(provenance.session_id.as_deref(), Some("session-1"));
        assert!(!provenance.truncated);
    }

    #[test]
    fn provenance_records_truncation_and_persisted_path() {
        let provenance = ToolResultProvenance::new("bash", "cargo check", "command")
            .with_truncation(20_000, "tool_results/session/step_1_bash.txt");

        assert!(provenance.truncated);
        assert_eq!(provenance.original_size, Some(20_000));
        assert_eq!(
            provenance.persisted_path.as_deref(),
            Some("tool_results/session/step_1_bash.txt")
        );
    }

    #[test]
    fn should_persist_result_uses_inline_limit() {
        assert!(!should_persist_result(MAX_INLINE_RESULT_CHARS, "grep"));
        assert!(should_persist_result(MAX_INLINE_RESULT_CHARS + 1, "grep"));
    }

    #[test]
    fn persist_tool_result_writes_readable_alias_path() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().to_path_buf();
        std::fs::create_dir_all(data_dir.join("state").join("world")).unwrap();
        std::fs::create_dir_all(data_dir.join("memory")).unwrap();

        let persisted = persist_tool_result(
            &data_dir,
            "session/with spaces",
            7,
            "grep:content",
            "full result",
        )
        .unwrap();

        assert_eq!(persisted.session_id, "session/with spaces");
        assert!(persisted.persisted_path.starts_with("tool_results/"));
        assert!(persisted.persisted_path.contains("session_with_spaces"));
        assert!(persisted.persisted_path.contains("grep_content"));

        let ctx = ToolContext::new(data_dir);
        let read_back = tool_read(&ctx, &persisted.persisted_path, None, None).unwrap();
        assert!(
            read_back.content.contains("full result"),
            "got: {}",
            read_back.content
        );
    }

    #[test]
    fn build_persisted_reference_points_at_readable_path() {
        let persisted = PersistedToolResult {
            tool_name: "bash".to_string(),
            original_size: 42,
            persisted_path: "tool_results/s/step_0001_bash.txt".to_string(),
            created_at: "2026-06-19T00:00:00Z".to_string(),
            session_id: "s".to_string(),
            step: 1,
        };

        let reference = build_persisted_reference(&persisted);
        assert!(reference.contains("path=\"tool_results/s/step_0001_bash.txt\""));
        assert!(reference.contains("size=\"42\""));
        assert!(reference.contains("tool=\"bash\""));
    }
}
