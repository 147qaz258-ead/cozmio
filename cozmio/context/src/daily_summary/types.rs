//! Mechanical types for daily context summary.

use serde::{Deserialize, Serialize};

/// A single source entry for a daily summary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailySourceEntry {
    /// Unique identifier for this source.
    pub source_ref: String,
    /// Mechanical kind of source.
    pub source_kind: DailySourceKind,
    /// Unix timestamp when this source was created.
    pub created_at: i64,
    /// Optional title/label for this source.
    pub title: String,
    /// The text body of this source.
    pub body: String,
    /// Source refs this entry references.
    pub source_refs: Vec<String>,
    /// Line count of the body.
    pub line_count: usize,
    /// Character count of the body.
    pub char_count: usize,
}

/// Mechanical classification of daily source kinds.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DailySourceKind {
    /// Session transcript or activity.
    SessionActivity,
    /// Compact summary from context compactor.
    CompactSummary,
    /// World facts (current.md, days/*.md).
    WorldFacts,
    /// User feedback or interaction.
    UserFeedback,
}

/// A packet of daily source entries.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailySummaryPacket {
    /// Unique ID for this packet.
    pub packet_id: String,
    /// Date string (YYYY-MM-DD).
    pub date: String,
    /// Unix timestamp when this packet was created.
    pub created_at: i64,
    /// All source ref IDs included in this packet.
    pub source_refs: Vec<String>,
    /// The source entries.
    pub entries: Vec<DailySourceEntry>,
    /// Total line count across all entries.
    pub total_line_count: usize,
    /// Total character count across all entries.
    pub total_char_count: usize,
}

/// Result of a daily summary generation.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DailySummaryResult {
    /// Status of the result.
    pub status: DailyResultStatus,
    /// Path to the packet JSON file.
    pub packet_path: Option<String>,
    /// Path to the prompt markdown file.
    pub prompt_path: Option<String>,
    /// Path to the summary markdown file.
    pub summary_path: Option<String>,
    /// Date string.
    pub date: String,
    /// Unix timestamp when the summary was generated.
    pub generated_at: i64,
    /// Failure reason if status is Failed.
    pub failure_reason: Option<String>,
}

/// Status of a daily summary result.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DailyResultStatus {
    /// Summary was generated successfully.
    Generated,
    /// No sources found for this day.
    NoSources,
    /// Generation failed.
    Failed,
}
