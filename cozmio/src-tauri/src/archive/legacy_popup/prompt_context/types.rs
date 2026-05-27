use serde::{Deserialize, Serialize};

pub(super) const MAX_RECENT_RECORDS: usize = 18;
pub(super) const MAX_INCLUDED_RECORDS: usize = 6;
pub(super) const MAX_CONTEXT_CHARS: usize = 2400;
pub(super) const MAX_FIELD_CHARS: usize = 180;
pub(super) const ACTION_LOG_TAIL_BYTES: u64 = 64 * 1024;
pub(super) const MAX_RECALLED_MEMORIES: usize = 4;
pub(super) const MAX_MEMORY_CHARS: usize = 260;
pub(super) const MAX_RECENT_FEEDBACK_FACTS: usize = 4;
pub(super) const MAX_RECALLED_EVENTS: usize = 4;
pub(super) const MAX_EVENT_CHARS: usize = 220;
pub(super) const MAX_HOT_CONTEXT_CHARS: usize = 360;
pub(super) const MAX_COMPACT_RUN_GUIDE_CHARS: usize = 520;
pub(super) const MAX_FEEDBACK_ADMISSION_BLOCK_CHARS: usize = 520;
pub(super) const MAX_MEMORY_ADMISSION_BLOCK_CHARS: usize = 720;
pub(super) const MAX_RUN_GUIDE_CHARS: usize = 400;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct RecallAdmissionResult {
    pub trace_id: String,
    pub budget: RecallAdmissionBudget,
    pub memory_recall_facts: Option<MemoryRecallFacts>,
    pub hot_context: HotStableContextAdmission,
    pub feedback_facts: Vec<FeedbackFactAdmission>,
    pub memories: Vec<MemoryAdmission>,
    pub events: Vec<EventAdmission>,
    pub routes: Vec<RecallRouteTrace>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RecallAdmissionBudget {
    pub max_memories: usize,
    pub max_memory_events: usize,
    pub max_recent_feedback_facts: usize,
    pub max_hot_context_chars: usize,
    pub max_memory_chars: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HotStableContextAdmission {
    pub source_type: &'static str,
    pub source_ref: &'static str,
    pub chars: usize,
    pub body: String,
    pub mechanical_reason: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FeedbackFactAdmission {
    pub source_type: &'static str,
    pub source_ref: String,
    pub event_kind: String,
    pub age_seconds: i64,
    pub factual_text: String,
    pub mechanical_score: usize,
    pub mechanical_reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct MemoryRecallFacts {
    pub provider: String,
    pub vector_available: bool,
    pub fallback_reason: Option<String>,
    pub result_count: usize,
    pub lifecycle_skipped_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct MemoryAdmission {
    pub source_type: &'static str,
    pub memory_id: i64,
    pub layer: String,
    pub last_used_at: Option<String>,
    pub source_refs: Vec<String>,
    pub score: f32,
    pub retrieval_source: String,
    pub provider: String,
    pub vector_available: bool,
    pub fallback_reason: Option<String>,
    pub text_score: usize,
    pub vector_score: Option<f32>,
    pub mechanical_reason: String,
    pub body: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct EventAdmission {
    pub source_type: String,
    pub event_id: i64,
    pub timestamp: String,
    pub window_title: Option<String>,
    pub evidence_source: String,
    pub score: f32,
    pub retrieval_source: String,
    pub mechanical_reason: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecallTrace {
    pub trace_id: String,
    pub captured_at: i64,
    pub query_facts: Vec<RecallQueryFact>,
    pub routes: Vec<RecallRouteTrace>,
    pub admitted: Vec<RecallAdmissionTrace>,
    pub not_admitted: Vec<RecallNonAdmissionTrace>,
    #[serde(default)]
    pub lifecycle_skipped_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecallQueryFact {
    pub source_ref: String,
    pub source_type: String,
    pub text_excerpt: String,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecallRouteTrace {
    pub route_name: String,
    pub source_table: String,
    pub provider: String,
    pub vector_available: bool,
    pub fallback_reason: Option<String>,
    pub candidate_count: usize,
    pub duration_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecallAdmissionTrace {
    pub candidate_ref: String,
    pub source_table: String,
    pub source_type: String,
    pub score_text: Option<f32>,
    pub score_vector: Option<f32>,
    pub score_final: f32,
    pub admission_reason: String,
    pub prompt_channel: String,
    pub content_excerpt: String,
    pub window_title: Option<String>,
    pub evidence_source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecallNonAdmissionTrace {
    pub candidate_ref: String,
    pub source_table: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct PopupContextDebug {
    pub final_context: String,
    pub channels: Vec<(String, String)>,
}
