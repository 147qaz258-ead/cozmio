//! Mechanical types for context compaction.
//!
//! These types describe the *shape* of compaction inputs and outputs.
//! They carry no semantic judgment — only facts about source origin,
//! size, and timing.

use serde::{Deserialize, Serialize};

/// Reference to a single source fact that enters a compaction packet.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionSourceRef {
    /// Unique identifier for this source (e.g. "chat_history", "tool_result:abc").
    pub ref_id: String,
    /// Mechanical kind of source.
    pub source_kind: CompactionSourceKind,
    /// Unix timestamp when this source was created.
    pub created_at: i64,
    /// Optional file path if the source is backed by a file.
    pub path: Option<String>,
    /// Optional session ID this source belongs to.
    pub session_id: Option<String>,
    /// Line count of the source body.
    pub line_count: usize,
    /// Character count of the source body.
    pub char_count: usize,
}

/// Mechanical classification of compaction source kinds.
///
/// These are NOT semantic labels — they describe the mechanical origin
/// of the data so the compactor can track provenance.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionSourceKind {
    /// Chat message history (user + assistant turns).
    ChatHistory,
    /// Tool call result (read/grep/glob output).
    ToolResult,
    /// World facts (current.md, days/*.md excerpts).
    WorldFacts,
    /// Previous compact summary being re-compacted.
    PreviousCompact,
    /// Session transcript.
    SessionTranscript,
    /// Manual trigger.
    ManualRequest,
}

/// Mechanical trigger for compaction.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CompactionTrigger {
    /// Whether compaction should proceed.
    pub should_compact: bool,
    /// Budget reasons that triggered compaction.
    pub reasons: Vec<CompactionTriggerReason>,
    /// Source ref IDs involved in the trigger.
    pub trigger_source_refs: Vec<String>,
}

/// Mechanical reason for triggering compaction.
///
/// All reasons are budget-based — no semantic judgment.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionTriggerReason {
    /// Chat history character count exceeds budget.
    ChatHistoryBudgetExceeded {
        char_count: usize,
        max_chars: usize,
    },
    /// Tool result character count exceeds budget.
    ToolResultBudgetExceeded {
        char_count: usize,
        max_chars: usize,
    },
    /// World excerpt character count exceeds budget.
    WorldExcerptBudgetExceeded {
        char_count: usize,
        max_chars: usize,
    },
    /// Total context character count exceeds budget.
    TotalContextBudgetExceeded {
        char_count: usize,
        max_chars: usize,
    },
    /// Manual compaction requested.
    ManualRequest,
}

/// A packet of source entries to be compacted.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextCompactionPacket {
    /// Unique ID for this packet.
    pub packet_id: String,
    /// Session ID this packet belongs to.
    pub session_id: String,
    /// Unix timestamp when this packet was created.
    pub created_at: i64,
    /// All source ref IDs included in this packet.
    pub source_refs: Vec<String>,
    /// The source entries.
    pub entries: Vec<ContextCompactionPacketEntry>,
    /// Total line count across all entries.
    pub total_line_count: usize,
    /// Total character count across all entries.
    pub total_char_count: usize,
    /// Estimated token count (chars / 4).
    pub token_estimate: usize,
}

/// A single entry in a compaction packet.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextCompactionPacketEntry {
    /// Reference metadata for this source.
    pub source_ref: CompactionSourceRef,
    /// The text body of this source.
    pub body: String,
}

/// Metadata about a compaction run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextCompactionRun {
    /// Unique ID for this run.
    pub run_id: String,
    /// Session ID this run belongs to.
    pub session_id: String,
    /// Trigger reasons.
    pub trigger_reasons: Vec<CompactionTriggerReason>,
    /// Source ref IDs that triggered the compaction.
    pub trigger_source_refs: Vec<String>,
    /// Unix timestamp when this run was created.
    pub created_at: i64,
    /// Current status.
    pub status: CompactionRunStatus,
}

/// Status of a compaction run.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionRunStatus {
    /// Packet has been built.
    PacketBuilt,
    /// Model has been called and summary produced.
    SummaryGenerated,
    /// Summary has been written to disk.
    Written,
    /// Run failed.
    Failed,
}

/// Result of a compaction operation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextCompactionResult {
    /// Status of the result.
    pub status: CompactionResultStatus,
    /// Path to the packet JSON file.
    pub packet_path: Option<String>,
    /// Path to the prompt markdown file.
    pub prompt_path: Option<String>,
    /// Path to the summary markdown file.
    pub summary_path: Option<String>,
    /// Source ref IDs included in the compaction.
    pub source_refs: Vec<String>,
    /// Session ID.
    pub session_id: String,
    /// Compact ID.
    pub compact_id: String,
    /// Unix timestamp when the compaction was executed.
    pub executed_at: i64,
    /// Failure reason if status is Failed.
    pub failure_reason: Option<String>,
}

/// Status of a compaction result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CompactionResultStatus {
    /// Compaction succeeded.
    Applied,
    /// Compaction was skipped (budget not exceeded).
    Skipped,
    /// Compaction failed.
    Failed,
}

/// Budget configuration for context compaction.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ContextBudgetConfig {
    /// Maximum characters for chat history in context.
    pub max_chat_history_chars: usize,
    /// Maximum characters for tool results in context.
    pub max_tool_result_chars: usize,
    /// Maximum characters for world excerpts in context.
    pub max_world_excerpt_chars: usize,
    /// Maximum total characters for the context bundle.
    pub max_total_context_chars: usize,
}

impl Default for ContextBudgetConfig {
    fn default() -> Self {
        Self {
            max_chat_history_chars: 32_000,
            max_tool_result_chars: 16_000,
            max_world_excerpt_chars: 8_000,
            max_total_context_chars: 64_000,
        }
    }
}
