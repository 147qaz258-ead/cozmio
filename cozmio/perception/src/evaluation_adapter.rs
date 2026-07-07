//! Adapter that converts existing perception output into PerceptionSnapshotV1.
//!
//! This adapter is a pure transformation layer. It does NOT start new capture,
//! UIA listeners, focus watchers, or screen capture. It merely re-shapes data
//! that the existing perception pipeline has already produced into the
//! evaluation-ready `PerceptionSnapshotV1` format.
//!
//! Integration path:
//! ```text
//! Existing perception output
//!   -> EvaluationPerceptionAdapter::from_existing_snapshot(...)
//!   -> PerceptionSnapshotV1
//! ```

use crate::bus_schema::PerceptionSnapshotV1;

/// Mechanical-only input from the existing perception pipeline.
///
/// Every field corresponds to something the perception system already
/// captures. No semantic labels (importance, urgency, stuckness, intent)
/// are present or generated.
#[derive(Debug, Clone)]
pub struct ExistingPerceptionInput {
    /// UIA tree summary string (already produced by the capture pipeline).
    pub uia_summary: String,
    /// Currently focused window title (from WindowEventFact / WindowSnapshot).
    pub focused_window: String,
    /// Number of window switches in the last 60 seconds (mechanical count).
    pub switch_count_60s: u32,
    /// Net text change in bytes over the observation window (negative = deletions).
    pub text_delta_bytes: i64,
}

/// Stateless adapter: converts existing perception data into `PerceptionSnapshotV1`.
///
/// Design constraints:
/// - No new UIA capture
/// - No new window focus listener
/// - No new screen capture
/// - No semantic label generation
pub struct EvaluationPerceptionAdapter;

impl EvaluationPerceptionAdapter {
    /// Convert an `ExistingPerceptionInput` into a `PerceptionSnapshotV1`.
    ///
    /// This is a 1:1 field mapping with no inference, no semantic enrichment,
    /// and no side effects.
    pub fn from_existing_snapshot(input: ExistingPerceptionInput) -> PerceptionSnapshotV1 {
        PerceptionSnapshotV1 {
            uia_summary: input.uia_summary,
            focused_window: input.focused_window,
            switch_count_60s: input.switch_count_60s,
            text_delta_bytes: input.text_delta_bytes,
        }
    }
}

#[cfg(test)]
mod tests;
