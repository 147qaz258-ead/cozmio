use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Input / Output types
// ---------------------------------------------------------------------------

/// Source quote extracted from an event
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceQuote {
    pub source_event_id: String,
    pub quote: String,
}

/// The factual input material sent to the distillation backend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistillationMaterial {
    pub trace_id: String,
    pub session_id: Option<String>,
    pub events: Vec<FactualEvent>,
}

/// A single factual event in the distillation material
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FactualEvent {
    pub event_id: String,
    pub timestamp: String,
    pub source: String,
    pub window_title: Option<String>,
    pub content: String,
}

/// The artifact returned by the distillation backend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DistillationArtifact {
    pub memory_text: String,
    pub memory_kind: String,
    pub source_event_ids: Vec<String>,
    pub source_quotes: Vec<SourceQuote>,
    pub producer_notes: Option<String>,
    pub abstain_reason: Option<String>,
    pub embed: bool,
}

/// Result of calling the distillation backend
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum DistillationResult {
    Artifact(DistillationArtifact),
    Abstained { reason: String },
    Error { message: String },
}

// ---------------------------------------------------------------------------
// Raw JSON response from backend (before validation)
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub(super) struct RawBackendResponse {
    pub(super) memory_text: Option<String>,
    pub(super) memory_kind: Option<String>,
    pub(super) source_event_ids: Option<Vec<String>>,
    pub(super) source_quotes: Option<Vec<SourceQuote>>,
    pub(super) producer_notes: Option<String>,
    pub(super) abstain_reason: Option<String>,
    pub(super) embed: Option<bool>,
}
