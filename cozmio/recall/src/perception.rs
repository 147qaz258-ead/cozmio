//! RP-3-1: Perception interface — types and dispatch.
//!
//! The core perception consumption interface. Agent calls `perceive(scope, time_range,
//! detail_level, ...)` and receives structured Markdown. The agent does not need
//! to know data paths, table schemas, or file locations.
//!
//! Design: §6.1 (perceive interface) + §6.2 (3-tier perception) + §6.3 (injection protocol)
//!
//! Key constraints:
//! - `perceive()` is a pure mechanical function — NO model calls.
//! - `token_count` uses simple estimate (`content.len() / 4` with CJK weighting).
//! - NO forbidden fields (importance, urgency, focus, etc.).
//! - Output is structured Markdown, NOT natural language.

#[path = "perception_helpers.rs"]
mod helpers;
#[path = "perception_scope_handlers.rs"]
mod scope_handlers;

use std::path::Path;

use rusqlite::Connection;

pub(crate) use helpers::estimate_tokens;
pub(crate) use scope_handlers::{
    perceive_current_screen, perceive_error, perceive_historical, perceive_today,
};

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// Which data scope to perceive.
///
/// Maps directly to data sources — no semantic inference about what the agent
/// "needs", just which table/file to read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PerceptionScope {
    /// Last 5 minutes of window activities (screen_memory.db → window_activities).
    CurrentScreen,
    /// Today's daily summary + window activities (screen_memory.db → daily_summaries + window_activities).
    /// If no daily summary exists, generates a real-time aggregate from window_activities.
    Today,
    /// Historical entries supplied by an external read-only facade.
    Historical,
    /// Error summary from errors/summary.json.
    Error,
}

/// Time range for perception queries. Unix milliseconds.
///
/// `None` means unbounded on that side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeRange {
    /// Inclusive start, Unix milliseconds. None = from beginning.
    pub from: Option<i64>,
    /// Inclusive end, Unix milliseconds. None = to now.
    pub to: Option<i64>,
}

impl TimeRange {
    /// Last N milliseconds from now.
    pub fn last_ms(ms: i64) -> Self {
        let now_ms = chrono::Utc::now().timestamp_millis();
        Self {
            from: Some(now_ms - ms),
            to: None,
        }
    }

    /// Last 5 minutes (for CurrentScreen default).
    pub fn last_5min() -> Self {
        Self::last_ms(5 * 60 * 1000)
    }

    /// All time (no bounds).
    pub fn unbounded() -> Self {
        Self {
            from: None,
            to: None,
        }
    }

    /// Today's date as YYYY-MM-DD string.
    pub(crate) fn today_date() -> String {
        chrono::Utc::now().format("%Y-%m-%d").to_string()
    }
}

/// How much detail to include in perception output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DetailLevel {
    /// Title + duration only.
    Low,
    /// Title + duration + OCR summary.
    Medium,
    /// Title + duration + full OCR text.
    High,
}

/// Result of a perception query.
///
/// `content` is structured Markdown — the agent reads it directly.
/// No semantic labels, no forbidden fields.
#[derive(Debug, Clone)]
pub struct PerceptionResult {
    /// Structured Markdown content.
    pub content: String,
    /// Estimated token count (CJK-aware heuristic).
    pub token_count: usize,
    /// Data source identifier (e.g. "window_activities", "daily_summaries", "historical_entries_read_only", "errors/summary.json").
    pub source: String,
    /// The time range that was actually queried (may differ from input if defaults applied).
    pub time_range: TimeRange,
}

impl PerceptionResult {
    /// Create an empty result (no data found).
    pub(crate) fn empty(source: &str, time_range: TimeRange) -> Self {
        Self {
            content: String::new(),
            token_count: 0,
            source: source.to_string(),
            time_range,
        }
    }
}

/// Plain historical perception data supplied by an external read-only owner.
///
/// Recall formats and filters this data, but does not open memory storage,
/// construct memory paths, or write memory entries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalPerceptionEntry {
    /// Unix timestamp in seconds.
    pub timestamp: i64,
    /// Text content to render when the Historical scope is requested.
    pub content: String,
}

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// Errors from perception operations.
#[derive(Debug)]
pub enum PerceptionError {
    /// SQLite query error.
    Database(String),
    /// File I/O error.
    Io(String),
    /// JSON parse error.
    Json(String),
}

impl std::fmt::Display for PerceptionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PerceptionError::Database(msg) => write!(f, "perception db error: {msg}"),
            PerceptionError::Io(msg) => write!(f, "perception io error: {msg}"),
            PerceptionError::Json(msg) => write!(f, "perception json error: {msg}"),
        }
    }
}

impl std::error::Error for PerceptionError {}

pub type Result<T> = std::result::Result<T, PerceptionError>;

// ---------------------------------------------------------------------------
// Core perceive() function — dispatch only
// ---------------------------------------------------------------------------

/// The core perception interface.
///
/// Pure mechanical function — NO model calls. Queries the appropriate data
/// source based on `scope`, formats the result as structured Markdown, and
/// returns a `PerceptionResult` with estimated token count.
///
/// # Arguments
///
/// * `scope` — which data source to perceive
/// * `time_range` — time bounds for the query (None = unbounded)
/// * `detail_level` — how much detail to include in output
/// * `screen_db` — open connection to `screen_memory.db`
/// * `historical_entries` — plain historical entries from an external read-only owner
/// * `data_dir` — application data directory (for errors/summary.json)
///
/// # Forbidden fields
///
/// The output must NOT contain: importance, urgency, focus, is_focused,
/// user_intent, task_stage, is_oscillating, stuck, etc.
pub fn perceive(
    scope: PerceptionScope,
    time_range: TimeRange,
    detail_level: DetailLevel,
    screen_db: &Connection,
    historical_entries: &[HistoricalPerceptionEntry],
    data_dir: &Path,
) -> Result<PerceptionResult> {
    match scope {
        PerceptionScope::CurrentScreen => {
            perceive_current_screen(time_range, detail_level, screen_db)
        }
        PerceptionScope::Today => perceive_today(time_range, detail_level, screen_db),
        PerceptionScope::Historical => {
            perceive_historical(time_range, detail_level, historical_entries)
        }
        PerceptionScope::Error => perceive_error(data_dir),
    }
}

#[cfg(test)]
#[path = "perception_tests.rs"]
mod tests;
