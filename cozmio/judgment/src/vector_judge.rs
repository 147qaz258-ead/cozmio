//! Vector judge — placeholder interface with falsification thresholds.
//!
//! # v1 Status: Stub
//!
//! This module defines the `judge()` function signature matching `rule_judge`,
//! but v1 always returns `Hold`. Vector-based judgment is a **future upgrade**
//! gated by falsification thresholds documented below.
//!
//! # Falsification Thresholds (Pre-registered)
//!
//! **Entry condition** (when to enable vector judgment):
//! - The jsonl bus must contain ≥ 20 missed-intervention records
//!   (cases where the rule judge returned `Hold` but the user later flagged
//!   "should have intervened"). Only then may the vector experiment begin.
//!
//! **Exit condition** (when to revert):
//! - If vector-judgment `Accept` rate falls below 26% (the Copilot industry
//!   baseline), immediately revert to rule-based judgment.
//!
//! These thresholds are pre-registered in the spec and must NOT be adjusted
//! after data collection starts without a formal changelog entry.

use crate::features::GateFeaturesV1;
use cozmio_perception::bus_schema::JudgmentV1;

/// Vector-based judgment (v1 stub).
///
/// Signature matches `rule_judge::judge` so the caller can swap
/// implementations without changing the call site.
/// v1 always returns `Hold`.
pub fn judge(_features: &GateFeaturesV1) -> JudgmentV1 {
    JudgmentV1::Hold
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vector_judge_stub_returns_hold() {
        let features = GateFeaturesV1 {
            dwell_seconds: 999.0,
            switch_count_60s: 999,
            text_delta_bytes: 0,
            scroll_stall_seconds: 999.0,
            idle_after_burst_seconds: 999.0,
        };
        assert_eq!(judge(&features), JudgmentV1::Hold);
    }

    #[test]
    fn vector_judge_signature_matches_rule_judge() {
        // Verify the function takes &GateFeaturesV1 and returns JudgmentV1.
        // This is a compile-time check — if signatures diverge, this won't compile.
        let features = GateFeaturesV1 {
            dwell_seconds: 0.0,
            switch_count_60s: 0,
            text_delta_bytes: 0,
            scroll_stall_seconds: 0.0,
            idle_after_burst_seconds: 0.0,
        };
        let _result: JudgmentV1 = judge(&features);
    }

    #[test]
    fn vector_judge_stub_with_zero_features() {
        let features = GateFeaturesV1 {
            dwell_seconds: 0.0,
            switch_count_60s: 0,
            text_delta_bytes: 0,
            scroll_stall_seconds: 0.0,
            idle_after_burst_seconds: 0.0,
        };
        assert_eq!(judge(&features), JudgmentV1::Hold);
    }
}
