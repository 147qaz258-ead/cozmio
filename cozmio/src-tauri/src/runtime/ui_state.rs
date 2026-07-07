use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateUpdate {
    pub running_state: String,
    pub tray_state: String,
    pub current_window: Option<WindowInfo>,
    pub last_judgment: Option<JudgmentInfo>,
    pub runtime_signal: Option<RuntimeSignalInfo>,
    pub prompt_debug: Option<PromptDebugInfo>,
    pub memory_retrieval_health: Option<MemoryRetrievalHealthInfo>,
    pub memory_debug: Option<MemoryDebugInfo>,
    pub pending_confirmation: Option<PendingConfirmationInfo>,
    pub current_task: Option<CurrentTaskInfo>,
    pub relay_execution: Option<RelayExecutionInfo>,
    pub poll_interval_secs: u64,
    pub ollama_url: String,
    pub model_name: String,
    /// Source of the last inference result: "Local Agent Box" or "Local Mock" or null
    pub inference_source: Option<String>,
    pub task_proposals: Vec<TaskProposalSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WindowInfo {
    pub title: String,
    pub process_name: String,
    pub process_id: u32,
    pub monitor_index: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JudgmentInfo {
    pub judgment: String,
    #[serde(alias = "next_step")]
    pub model_text: String,
    #[serde(alias = "level")]
    pub status_label: String,
    #[serde(alias = "confidence")]
    pub confidence_score: f32,
    pub grounds: String,
    pub system_action: String,
    pub recent_window_activity: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptDebugChannel {
    pub channel: String,
    pub content: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptDebugInfo {
    pub request_source: String,
    pub model_name: String,
    pub prompt_text: String,
    pub popup_context: String,
    pub channels: Vec<PromptDebugChannel>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuntimeSignalInfo {
    pub signal_id: String,
    pub source: String,
    pub observed_at: i64,
    pub window_title: Option<String>,
    pub process_name: Option<String>,
    pub facts: Vec<String>,
    pub source_refs: Vec<String>,
    pub raw_excerpt: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryRetrievalHealthInfo {
    pub provider_requested: String,
    pub provider_compiled: bool,
    pub provider_available: bool,
    pub provider_model: Option<String>,
    pub provider_dimension: Option<usize>,
    pub provider_error: Option<String>,
    pub checked_at: i64,
    pub agent_memory_total: i64,
    pub agent_memory_embedded: i64,
    pub memory_event_total: i64,
    pub memory_event_embedded: i64,
    pub last_recall_mode: Option<String>,
    pub last_recall_fallback_reason: Option<String>,
    pub last_recall_result_count: Option<usize>,
    pub last_recall_trace_ref: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryContentItem {
    pub id: String,
    pub layer: String,
    pub updated_at: i64,
    pub body: String,
    pub source_refs: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallMemoryItem {
    pub memory_id: String,
    pub layer: String,
    pub body: String,
    pub source_refs: Vec<String>,
    pub mechanical_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallEventItem {
    pub event_id: String,
    pub source: String,
    pub content: String,
    pub window_title: Option<String>,
    pub evidence_source: String,
    pub mechanical_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecallFeedbackItem {
    pub source_ref: String,
    pub event_kind: String,
    pub factual_text: String,
    pub mechanical_reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MemoryDebugInfo {
    pub hot_context: String,
    pub recent_memories: Vec<MemoryContentItem>,
    pub hot_context_proposals: Vec<MemoryContentItem>,
    pub recall_route: Option<String>,
    pub recall_surface: Option<String>,
    pub recall_window_title: Option<String>,
    pub recall_process_name: Option<String>,
    pub recall_hot_context_text: Option<String>,
    pub recall_feedback_facts: Vec<RecallFeedbackItem>,
    pub recall_memories: Vec<RecallMemoryItem>,
    pub recall_events: Vec<RecallEventItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingConfirmationInfo {
    pub trace_id: String,
    pub task_text: String,
    pub user_how: Option<String>,
    pub source_window: String,
    pub source_process: String,
    pub created_at: i64,
    pub recent_window_activity: Option<String>,
    pub runtime_context: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CurrentTaskInfo {
    pub trace_id: String,
    pub task_text: String,
    pub source_window: String,
    pub source_process: String,
    pub created_at: i64,
    pub task_state: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayExecutionInfo {
    pub trace_id: Option<String>,
    pub transport: String,
    pub relay_status: String,
    pub session_id: Option<String>,
    pub progress: Vec<RelayProgressInfo>,
    pub result_summary: Option<String>,
    pub result_output: Option<String>,
    pub error_message: Option<String>,
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RelayProgressInfo {
    pub timestamp: i64,
    #[serde(alias = "level")]
    pub status_label: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskProposalSummary {
    pub proposal_id: String,
    pub task_id: String,
    pub proposed_title: String,
    pub proposed_next_step: String,
    pub missing_questions: Vec<String>,
    pub source_refs: Vec<String>,
    pub created_at: i64,
    pub status: String,
}
