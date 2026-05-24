use cozmio_memory::ExperienceSource;
use serde::{Deserialize, Serialize};

pub(crate) const DEFAULT_PRODUCER: &str = "local-popup-agent";
pub(crate) const IDLE_CONSOLIDATION_COOLDOWN_SECS: i64 = 300;

pub(crate) const REMEMBER_EPISODE: &str = "remember_episode";
pub(crate) const REMEMBER_REFLECTION: &str = "remember_reflection";
pub(crate) const REMEMBER_SKILL: &str = "remember_skill";
pub(crate) const UPDATE_HOT_CONTEXT: &str = "update_hot_context";
pub(crate) const REMOVE_OR_SUPERSEDE: &str = "remove_or_supersede";
pub(crate) const ABSTAIN: &str = "abstain";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationSourceInput {
    pub source_kind: String,
    pub source_text: String,
    pub source_ref: Option<String>,
    pub timestamp: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationSource {
    pub source_ref: String,
    pub source_kind: String,
    pub source_text: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RelatedMemory {
    pub memory_id: String,
    pub layer: String,
    pub body: String,
    pub source_refs: Vec<String>,
    #[serde(default)]
    pub use_count: Option<i64>,
    #[serde(default)]
    pub last_used_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationPacket {
    pub packet_id: String,
    pub created_at: i64,
    pub sources: Vec<ConsolidationSource>,
    #[serde(default)]
    pub related_memories: Vec<RelatedMemory>,
    #[serde(default)]
    pub current_hot_context: String,
}

/// Statistics for procedure recall - returned by get_procedure_recall_stats
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcedureRecallStats {
    pub total_procedures: usize,
    pub active_procedures: usize,
    pub total_use_count: usize,
    pub top_procedures: Vec<ProcedureUsageDto>,
}

/// DTO for individual procedure usage information
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProcedureUsageDto {
    pub memory_id: String,
    pub body_preview: String,
    pub use_count: usize,
    pub last_used_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryOperationInput {
    pub operation_type: String,
    pub layer: Option<String>,
    pub body: Option<String>,
    pub source_refs: Vec<String>,
    pub target_memory_id: Option<String>,
    pub producer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct AgentMemoryDto {
    pub memory_id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub layer: String,
    pub lifecycle: String,
    pub body: String,
    pub source_refs: Vec<String>,
    pub supersedes: Option<String>,
    pub last_used_at: Option<i64>,
    pub use_count: i64,
    pub producer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryOperationDto {
    pub operation_id: String,
    pub created_at: i64,
    pub operation_type: String,
    pub target_memory_id: Option<String>,
    pub resulting_memory_id: Option<String>,
    pub body: Option<String>,
    pub source_refs: Vec<String>,
    pub status: String,
    pub error_text: Option<String>,
    pub producer: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ApplyMemoryOperationResult {
    pub operation: MemoryOperationDto,
    pub memory: Option<AgentMemoryDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationRunDto {
    pub run_id: String,
    pub trigger_kind: String,
    pub route: String,
    pub status: String,
    pub output_text: Option<String>,
    pub error_text: Option<String>,
    pub operations: Vec<ApplyMemoryOperationResult>,
    pub packet: ConsolidationPacket,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationPrompt {
    pub packet_id: String,
    pub prompt: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ConsolidationRunSummaryDto {
    pub run_id: String,
    pub trigger_kind: String,
    pub route: String,
    pub status: String,
    pub model_name: Option<String>,
    pub output_text: Option<String>,
    pub error_text: Option<String>,
    pub created_at: i64,
    pub completed_at: Option<i64>,
    pub packet_id: Option<String>,
    pub packet_source_count: usize,
    pub packet_related_memory_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MemoryInspectorSnapshot {
    pub memories: Vec<AgentMemoryDto>,
    pub hot_context_proposals: Vec<AgentMemoryDto>,
    pub recent_experience_sources: Vec<ExperienceSource>,
    pub recent_operations: Vec<MemoryOperationDto>,
    pub recent_consolidation_runs: Vec<ConsolidationRunSummaryDto>,
    pub latest_runtime_recall_admission: Option<RuntimeRecallAdmissionSnapshot>,
}

/// Privacy routing status for the inspector
/// Contains factual information only - no semantic inferences about content sensitivity
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PrivacyRoutingStatus {
    pub current_mode: String,                   // "local" | "cloud" | "executor"
    pub allowed_material_ids: Vec<String>,      // material ids approved for cloud/executor
    pub consolidation_routes: Vec<String>,      // distinct routes used in recent runs
    pub route_distribution: Vec<RouteCount>,    // count per route
    pub last_approval_source_refs: Vec<String>, // source refs from last approval
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RouteCount {
    pub route: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeRecallAdmissionBudget {
    pub max_memories: usize,
    pub max_recent_feedback_facts: usize,
    pub max_hot_context_chars: usize,
    pub max_memory_chars: usize,
    pub max_feedback_admission_chars: usize,
    pub max_memory_admission_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeHotContextAdmission {
    pub source_type: String,
    pub source_ref: String,
    pub chars: usize,
    pub admitted_chars: usize,
    pub mechanical_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeFeedbackFactAdmission {
    pub source_type: String,
    pub source_ref: String,
    pub event_kind: String,
    pub age_seconds: i64,
    pub factual_text: String,
    pub mechanical_score: usize,
    pub mechanical_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeMemoryAdmission {
    pub source_type: String,
    pub memory_id: String,
    pub layer: String,
    pub last_used_at: Option<String>,
    pub source_refs: Vec<String>,
    pub mechanical_score: usize,
    pub mechanical_reason: String,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeRecallAdmissionSnapshot {
    pub captured_at: i64,
    pub route: String,
    pub context_surface: String,
    pub window_title: String,
    pub process_name: String,
    pub budget: RuntimeRecallAdmissionBudget,
    pub hot_context: Option<RuntimeHotContextAdmission>,
    pub feedback_facts: Vec<RuntimeFeedbackFactAdmission>,
    pub memories: Vec<RuntimeMemoryAdmission>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayTracesResult {
    pub packet_id: String,
    pub sources_count: usize,
    pub prompt_preview: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReplayComparisonReport {
    pub with_memory_preview: String,
    pub without_memory_preview: String,
    pub source_count: usize,
    pub admitted_memory_count: usize,
    pub hot_context_chars: usize,
}

// Memory layer constants (formerly src/memory_layers.rs).
// Inlined here so the small set of layer constants travels with the
// memory_consolidation types they describe.
pub const EPISODE_LAYER: &str = "episode";
pub const REFLECTION_LAYER: &str = "reflection";
pub const PROCEDURE_LAYER: &str = "procedure";
pub const HOT_CONTEXT_PROPOSAL_LAYER: &str = "hot_context_proposal";

pub fn is_supported_memory_layer(layer: &str) -> bool {
    matches!(
        layer,
        EPISODE_LAYER | REFLECTION_LAYER | PROCEDURE_LAYER | HOT_CONTEXT_PROPOSAL_LAYER
    )
}

pub fn is_hot_context_proposal_layer(layer: &str) -> bool {
    layer == HOT_CONTEXT_PROPOSAL_LAYER
}

#[allow(dead_code)]
pub fn is_runtime_recall_admissible_layer(layer: &str) -> bool {
    !is_hot_context_proposal_layer(layer)
}

pub fn is_consolidation_related_memory_layer(layer: &str) -> bool {
    !is_hot_context_proposal_layer(layer)
}

pub fn is_compaction_source_memory_layer(layer: &str) -> bool {
    !is_hot_context_proposal_layer(layer)
}
