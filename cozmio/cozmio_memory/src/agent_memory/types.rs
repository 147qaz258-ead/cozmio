use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentMemory {
    pub id: Option<i64>,
    pub body: String,
    pub layer: String,
    pub lifecycle: String,
    pub source_refs_json: String,
    pub supersedes_id: Option<i64>,
    pub producer: String,
    pub used_count: i64,
    pub last_used_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub rejected_reason: Option<String>,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryOperation {
    pub id: Option<i64>,
    pub memory_id: i64,
    pub operation: String,
    pub layer: String,
    pub lifecycle: String,
    pub body: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExperienceSource {
    pub source_ref: String,
    pub timestamp: Option<String>,
    pub trace_id: Option<String>,
    pub session_id: Option<String>,
    pub event_kind: String,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub factual_text: String,
    pub raw_ref: Option<String>,
    pub artifact_refs_json: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConsolidationRun {
    pub id: Option<i64>,
    pub trigger_kind: String,
    pub route: String,
    pub packet_json: String,
    pub model_name: Option<String>,
    pub output_text: Option<String>,
    pub status: String,
    pub error_text: Option<String>,
    pub created_at: Option<String>,
    pub completed_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryOperationRecord {
    pub id: Option<i64>,
    pub operation_type: String,
    pub target_memory_id: Option<i64>,
    pub resulting_memory_id: Option<i64>,
    pub body: Option<String>,
    pub layer: Option<String>,
    pub source_refs_json: String,
    pub status: String,
    pub error_text: Option<String>,
    pub producer: String,
    pub created_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryWrite {
    pub body: String,
    pub layer: String,
    pub lifecycle: String,
    pub source_refs: Vec<String>,
    pub supersedes_id: Option<i64>,
    pub producer: String,
    pub expires_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HybridRecallResult {
    pub memory: AgentMemory,
    pub score: f32,
    pub source: String,
    pub provider: String,
    pub vector_available: bool,
    pub fallback_reason: Option<String>,
    pub text_score: usize,
    pub vector_score: Option<f32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HybridRecallBatch {
    pub results: Vec<HybridRecallResult>,
    pub provider: String,
    pub vector_available: bool,
    pub fallback_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMemoryEmbeddingRowResult {
    pub memory_id: i64,
    pub status: String,
    pub reason: Option<String>,
    pub dimension: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentMemoryEmbeddingBackfillResult {
    pub embedded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub provider: String,
    pub model: String,
    pub dimension: usize,
    pub failure_reasons: Vec<String>,
    pub rows: Vec<AgentMemoryEmbeddingRowResult>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PendingAgentMemoryEmbedding {
    pub(crate) id: i64,
    pub(crate) body: String,
    pub(crate) embedding_model: Option<String>,
    pub(crate) embedding_dimension: Option<i64>,
    pub(crate) embedding_missing: bool,
}
