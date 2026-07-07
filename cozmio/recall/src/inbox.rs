//! Dormant recall inbox facade.
//!
//! `cozmio_recall` is the main agent loop/harness, not the owner of memory
//! candidate persistence. The active ownership path is memory/curator:
//! candidate -> decision -> record.
//!
//! Historical reactor call sites still invoke this facade while the read and
//! retrieval API migration finishes. The facade intentionally does not create
//! `memory/inbox` files; curator-owned sources should write their own durable
//! candidates through curator/memory APIs.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxSourceKind {
    UserExplicitMemoryRequest,
    UserCorrectionOrApproval,
    RecallRunCompleted,
    ToolFailure,
    VerificationResult,
    WorldSliceAvailable,
}

impl InboxSourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InboxSourceKind::UserExplicitMemoryRequest => "user_explicit_memory_request",
            InboxSourceKind::UserCorrectionOrApproval => "user_correction_or_approval",
            InboxSourceKind::RecallRunCompleted => "recall_run_completed",
            InboxSourceKind::ToolFailure => "tool_failure",
            InboxSourceKind::VerificationResult => "verification_result",
            InboxSourceKind::WorldSliceAvailable => "world_slice_available",
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InboxItem {
    pub timestamp: String,
    pub source_kind: InboxSourceKind,
    pub raw_text: String,
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub source_display_path: Option<String>,
    pub related_audit_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxWriteResult {
    pub display_path: String,
    pub physical_path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct InboxItemMeta {
    pub session_id: Option<String>,
    pub run_id: Option<String>,
    pub source_display_path: Option<String>,
    pub related_audit_path: Option<String>,
}

pub fn inbox_display_dir() -> &'static str {
    "memory/inbox"
}

fn inbox_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("memory").join("inbox")
}

fn inbox_filename(kind: InboxSourceKind) -> String {
    let now = chrono::Utc::now();
    format!(
        "{}-{}-{}.json",
        now.format("%Y%m%dT%H%M%SZ"),
        ulid::Ulid::new(),
        kind.as_str()
    )
}

pub fn write_inbox_item_from_data_dir(
    data_dir: &Path,
    source_kind: InboxSourceKind,
    raw_text: impl Into<String>,
    meta: InboxItemMeta,
) -> Result<InboxWriteResult, String> {
    let _ = raw_text.into();
    let InboxItemMeta {
        session_id,
        run_id,
        source_display_path,
        related_audit_path,
    } = meta;
    let _ = (session_id, run_id, source_display_path, related_audit_path);
    let dir = inbox_dir(data_dir);
    let filename = inbox_filename(source_kind);
    let physical_path = dir.join(&filename);

    Ok(InboxWriteResult {
        display_path: format!("{}/{}", inbox_display_dir(), filename),
        physical_path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recall_inbox_facade_returns_display_path_but_writes_no_file() {
        let tmp = tempfile::tempdir().unwrap();
        let result = write_inbox_item_from_data_dir(
            tmp.path(),
            InboxSourceKind::RecallRunCompleted,
            "candidate text",
            InboxItemMeta {
                session_id: Some("sess-1".to_string()),
                run_id: Some("run-1".to_string()),
                source_display_path: Some("recall_agent/final_answer".to_string()),
                related_audit_path: None,
            },
        )
        .unwrap();

        assert!(result.display_path.starts_with("memory/inbox/"));
        assert!(
            !result.physical_path.exists(),
            "recall inbox facade must not persist memory/inbox candidates"
        );
        assert!(
            !tmp.path().join("memory").join("inbox").exists(),
            "recall inbox facade must not create the inbox directory"
        );
    }
}
