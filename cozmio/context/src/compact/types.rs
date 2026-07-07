//! Shared types for the compact module.
//!
//! Expands on `compactor::types` with types for auto-compaction,
//! micro-compaction, session memory compaction, and warning states.
//! Mechanical facts only — no semantic judgment.

use serde::{Deserialize, Serialize};

pub use crate::compactor::types::*;

// --- Constants ---

pub const AUTOCOMPACT_BUFFER_TOKENS: usize = 13_000;
pub const WARNING_THRESHOLD_BUFFER_TOKENS: usize = 20_000;
pub const ERROR_THRESHOLD_BUFFER_TOKENS: usize = 20_000;
pub const MANUAL_COMPACT_BUFFER_TOKENS: usize = 3_000;
pub const MAX_CONSECUTIVE_AUTOCOMPACT_FAILURES: u32 = 3;
pub const MAX_OUTPUT_TOKENS_FOR_SUMMARY: usize = 20_000;
pub const POST_COMPACT_TOKEN_BUDGET: usize = 50_000;
pub const POST_COMPACT_MAX_TOKENS_PER_FILE: usize = 5_000;
pub const POST_COMPACT_MAX_TOKENS_PER_SKILL: usize = 5_000;
pub const POST_COMPACT_SKILLS_TOKEN_BUDGET: usize = 25_000;
pub const POST_COMPACT_MAX_FILES_TO_RESTORE: usize = 5;
pub const MAX_PTL_RETRIES: u32 = 3;
pub const TIME_BASED_MC_CLEARED_MESSAGE: &str = "[Old tool result content cleared]";
pub const IMAGE_MAX_TOKEN_SIZE: usize = 2000;

// --- Enums ---

/// Whether compaction was triggered automatically or manually.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactTrigger { Auto, Manual }

/// Direction for partial compaction around a pivot message.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PartialCompactDirection {
    From,
    UpTo,
}

// --- Auto-compact tracking ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AutoCompactTrackingState {
    pub compacted: bool,
    pub turn_counter: u32,
    pub turn_id: String,
    pub consecutive_failures: u32,
}

impl Default for AutoCompactTrackingState {
    fn default() -> Self {
        Self { compacted: false, turn_counter: 0, turn_id: String::new(), consecutive_failures: 0 }
    }
}

// --- Token warning ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TokenWarningState {
    pub percent_left: u32,
    pub is_above_warning_threshold: bool,
    pub is_above_error_threshold: bool,
    pub is_above_auto_compact_threshold: bool,
    pub is_at_blocking_limit: bool,
}

// --- Compaction result ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CompactionResult {
    pub boundary_marker: BoundaryMarker,
    pub summary_messages: Vec<SummaryMessage>,
    pub attachments: Vec<AttachmentRef>,
    pub hook_results: Vec<HookResultRef>,
    pub messages_to_keep: Vec<PreservedMessageRef>,
    pub user_display_message: Option<String>,
    pub pre_compact_token_count: Option<usize>,
    pub post_compact_token_count: Option<usize>,
    pub true_post_compact_token_count: Option<usize>,
    pub compaction_usage: Option<CompactionUsage>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BoundaryMarker {
    pub uuid: String,
    pub trigger: CompactTrigger,
    pub pre_compact_tokens: usize,
    pub last_pre_compact_uuid: Option<String>,
    pub preserved_segment: Option<PreservedSegment>,
    pub pre_compact_discovered_tools: Option<Vec<String>>,
    pub user_feedback: Option<String>,
    pub messages_summarized: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PreservedSegment {
    pub head_uuid: String,
    pub anchor_uuid: String,
    pub tail_uuid: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SummaryMessage {
    pub uuid: String,
    pub is_transcript_only: bool,
    pub is_compact_summary: bool,
    pub summarize_metadata: Option<SummarizeMetadata>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SummarizeMetadata {
    pub messages_summarized: usize,
    pub user_context: Option<String>,
    pub direction: PartialCompactDirection,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AttachmentRef { pub kind: String, pub token_estimate: usize }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct HookResultRef { pub uuid: String }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PreservedMessageRef { pub uuid: String, pub original_index: usize }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionUsage {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_input_tokens: u64,
    pub cache_creation_input_tokens: u64,
}

// --- Recompaction diagnosis ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RecompactionInfo {
    pub is_recompaction_in_chain: bool,
    pub turns_since_previous_compact: i32,
    pub previous_compact_turn_id: Option<String>,
    pub auto_compact_threshold: usize,
    pub query_source: Option<String>,
}

// --- Micro-compact ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MicrocompactResult {
    pub messages: Vec<MicrocompactMessageRef>,
    pub compaction_info: Option<MicrocompactInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MicrocompactInfo { pub pending_cache_edits: Option<PendingCacheEdits> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingCacheEdits {
    pub trigger: String,
    pub deleted_tool_ids: Vec<String>,
    pub baseline_cache_deleted_tokens: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MicrocompactMessageRef {
    pub uuid: String, pub message_type: String, pub token_estimate: usize,
}

// --- Session-memory compaction config ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SessionMemoryCompactConfig {
    pub min_tokens: usize,
    pub min_text_block_messages: usize,
    pub max_tokens: usize,
}

impl Default for SessionMemoryCompactConfig {
    fn default() -> Self {
        Self { min_tokens: 10_000, min_text_block_messages: 5, max_tokens: 40_000 }
    }
}

// --- Time-based microcompact config ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimeBasedMCConfig {
    pub enabled: bool,
    pub gap_threshold_minutes: u32,
    pub keep_recent: u32,
}

impl Default for TimeBasedMCConfig {
    fn default() -> Self {
        Self { enabled: false, gap_threshold_minutes: 60, keep_recent: 5 }
    }
}

// --- Context-edit strategy ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type")]
pub enum ContextEditStrategy {
    #[serde(rename = "clear_tool_uses_20250919")]
    ClearToolUses {
        trigger: Option<InputTokenTrigger>,
        keep: Option<ToolUsesKeep>,
        clear_tool_inputs: Option<ClearToolInputs>,
        exclude_tools: Option<Vec<String>>,
        clear_at_least: Option<InputTokenTrigger>,
    },
    #[serde(rename = "clear_thinking_20251015")]
    ClearThinking { keep: ThinkingKeep },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InputTokenTrigger {
    #[serde(rename = "type")]
    pub trigger_type: String,
    pub value: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ToolUsesKeep {
    #[serde(rename = "type")]
    pub keep_type: String,
    pub value: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum ClearToolInputs { Bool(bool), List(Vec<String>) }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum ThinkingKeep { Turns { value: u32 }, All(String) }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextManagementConfig { pub edits: Vec<ContextEditStrategy> }

// --- Auto-compact result ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AutoCompactResult {
    pub was_compacted: bool,
    pub compaction_result: Option<CompactionResult>,
    pub consecutive_failures: u32,
}

impl Default for AutoCompactResult {
    fn default() -> Self {
        Self { was_compacted: false, compaction_result: None, consecutive_failures: 0 }
    }
}

// --- Time-based trigger evaluation ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeBasedTriggerResult {
    pub gap_minutes: f64,
    pub config: TimeBasedMCConfig,
}
