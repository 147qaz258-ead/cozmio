//! Perception storage reader stubs.
//!
//! The real ScreenMemoryReader lives in cozmio_perception. This module provides
//! a minimal stub so that cozmio_memory can compile without the cyclic dependency.

use std::path::Path;

/// Stub for ScreenMemoryReader.
/// TODO: use trait-based reader from cozmio_core to break cyclic dep.
pub struct ScreenMemoryReader {
    _db_path: std::path::PathBuf,
}

impl ScreenMemoryReader {
    pub fn new(db_path: &Path) -> Self {
        Self {
            _db_path: db_path.to_path_buf(),
        }
    }

    pub fn frames_in_range(&self, _from_ms: i64, _to_ms: i64) -> Result<Vec<FrameFact>, String> {
        // Stub: return empty — real implementation in cozmio_perception
        Ok(vec![])
    }

    pub fn hourly_frame_summary(
        &self,
        _from_ms: i64,
        _to_ms: i64,
    ) -> Result<Vec<HourlyBucket>, String> {
        // Stub: return empty — real implementation in cozmio_perception
        Ok(vec![])
    }
}

/// Minimal FrameFact for packet scanning.
#[derive(Debug, Clone)]
pub struct FrameFact {
    pub segment_id: String,
    pub time_start_ms: i64,
    pub time_end_ms: i64,
    pub ocr_text: String,
}

/// Hourly bucket summary.
#[derive(Debug, Clone)]
pub struct HourlyBucket {
    pub start_ms: i64,
    pub end_ms: i64,
    pub frame_count: usize,
    pub ocr_char_count: usize,
}
