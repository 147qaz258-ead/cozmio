//! Denial tracking infrastructure for permission classifiers.
//!
//! Tracks consecutive denials and total denials to determine
//! when to fall back to prompting.

use serde::{Deserialize, Serialize};

/// State tracking consecutive and total denials.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DenialTrackingState {
    pub consecutive_denials: u32,
    pub total_denials: u32,
}

/// Limits after which the system falls back to prompting.
pub const DENIAL_LIMITS: DenialLimits = DenialLimits {
    max_consecutive: 3,
    max_total: 20,
};

/// Limits for denial tracking.
pub struct DenialLimits {
    pub max_consecutive: u32,
    pub max_total: u32,
}

impl DenialTrackingState {
    /// Create a fresh state with zero denials.
    pub fn new() -> Self {
        Self {
            consecutive_denials: 0,
            total_denials: 0,
        }
    }

    /// Record a denial, incrementing both counters.
    pub fn record_denial(&self) -> Self {
        Self {
            consecutive_denials: self.consecutive_denials + 1,
            total_denials: self.total_denials + 1,
        }
    }

    /// Record a success, resetting the consecutive counter.
    pub fn record_success(&self) -> Self {
        Self {
            consecutive_denials: 0,
            total_denials: self.total_denials,
        }
    }

    /// Returns true if consecutive or total denials exceed the limits.
    pub fn should_fallback_to_prompting(&self) -> bool {
        self.consecutive_denials >= DENIAL_LIMITS.max_consecutive
            || self.total_denials >= DENIAL_LIMITS.max_total
    }
}

impl Default for DenialTrackingState {
    fn default() -> Self {
        Self::new()
    }
}
