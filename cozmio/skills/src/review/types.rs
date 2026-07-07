use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewDraftStatus {
    Draft,
    Rejected,
    Exported,
}

impl ReviewDraftStatus {
    pub fn parse(value: &str) -> Result<Self, String> {
        match value {
            "draft" => Ok(Self::Draft),
            "rejected" => Ok(Self::Rejected),
            "exported" => Ok(Self::Exported),
            other => Err(format!("invalid skill draft status: {other}")),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDraftSourceRef {
    pub kind: String,
    pub display_path: String,
    pub span: String,
    pub hash: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDraftSourceEvent {
    pub event_index: usize,
    pub event_kind: String,
    pub ts_ms: Option<i64>,
    pub hash: String,
    pub body: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDraftSourcePacket {
    pub packet_version: u32,
    pub input_kind: String,
    pub session_id: String,
    pub turn_id: Option<String>,
    pub source_refs: Vec<ReviewDraftSourceRef>,
    pub event_count: usize,
    pub truncated: bool,
    pub events: Vec<ReviewDraftSourceEvent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDraft {
    pub draft_id: String,
    pub status: ReviewDraftStatus,
    pub created_at: String,
    pub title: String,
    pub source_packet: ReviewDraftSourcePacket,
    pub source_hashes: Vec<String>,
    pub trigger_conditions: Vec<String>,
    pub non_triggers: Vec<String>,
    pub procedure: Vec<String>,
    pub gotchas: Vec<String>,
    pub counterexamples: Vec<String>,
    pub required_evidence: Vec<String>,
    pub verification: Vec<String>,
    pub open_questions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDraftModelFields {
    pub title: String,
    pub trigger_conditions: Vec<String>,
    pub non_triggers: Vec<String>,
    pub procedure: Vec<String>,
    pub gotchas: Vec<String>,
    pub counterexamples: Vec<String>,
    pub required_evidence: Vec<String>,
    pub verification: Vec<String>,
    pub open_questions: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReviewDraftIndexEntry {
    pub draft_id: String,
    pub status: ReviewDraftStatus,
    pub created_at: String,
    pub title: String,
    pub json_display_path: String,
    pub preview_display_path: String,
    pub source_hashes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReviewDraftRecord {
    pub draft: ReviewDraft,
    pub json_display_path: String,
    pub preview_display_path: String,
    pub preview_markdown: String,
}

#[derive(Debug, Clone)]
pub struct StoredReviewDraft {
    pub record: ReviewDraftRecord,
    pub json_path: PathBuf,
    pub preview_path: PathBuf,
}
