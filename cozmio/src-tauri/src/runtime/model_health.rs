//! Model health tracker — logs consecutive errors and manages cooldown.
//!
//! Extracted from the legacy `main_loop.rs`. This module is a pure
//! mechanical state machine: it records successes and errors, enters
//! cooldown after a threshold, and reports remaining cooldown time.
//! It does NOT switch models, make semantic judgments, or trigger
//! any proactive behavior.

use std::time::{Duration, Instant};

/// Tracks model call health via consecutive error counting and cooldown.
///
/// When `COOLDOWN_AFTER_ERRORS` consecutive cooldown-eligible errors
/// occur, the tracker enters a timed cooldown period. During cooldown,
/// callers should avoid issuing new model requests.
pub struct ModelHealth {
    consecutive_errors: u32,
    model_name: String,
    cooldown_until: Option<Instant>,
    last_error_text: Option<String>,
    cooldown_signal_recorded: bool,
}

impl ModelHealth {
    /// Number of consecutive cooldown-eligible errors before entering cooldown.
    pub const COOLDOWN_AFTER_ERRORS: u32 = 3;
    /// Duration of the cooldown period in seconds.
    pub const COOLDOWN_SECS: u64 = 60;

    pub fn new(model_name: String) -> Self {
        ModelHealth {
            consecutive_errors: 0,
            model_name,
            cooldown_until: None,
            last_error_text: None,
            cooldown_signal_recorded: false,
        }
    }

    /// Record a successful model call — resets error state and cooldown.
    pub fn record_success(&mut self) {
        self.consecutive_errors = 0;
        self.cooldown_until = None;
        self.last_error_text = None;
        self.cooldown_signal_recorded = false;
    }

    /// Record a model call error at the current instant.
    pub fn record_error(&mut self, error_text: &str) {
        self.record_error_at(error_text, Instant::now());
    }

    /// Record a model call error at a specific instant (testable).
    pub fn record_error_at(&mut self, error_text: &str, now: Instant) {
        if is_cooldown_eligible_error(error_text) {
            self.consecutive_errors += 1;
        } else {
            self.consecutive_errors = 0;
        }
        self.last_error_text = Some(error_text.to_string());

        if self.consecutive_errors >= Self::COOLDOWN_AFTER_ERRORS {
            self.cooldown_until = Some(now + Duration::from_secs(Self::COOLDOWN_SECS));
            self.cooldown_signal_recorded = false;
        }
    }

    /// Returns `true` if the tracker is currently in a cooldown period.
    pub fn is_cooling_down(&self) -> bool {
        self.is_cooling_down_at(Instant::now())
    }

    /// Testable variant — checks cooldown at a specific instant.
    pub fn is_cooling_down_at(&self, now: Instant) -> bool {
        self.cooldown_until
            .map(|until| until > now)
            .unwrap_or(false)
    }

    /// Remaining cooldown seconds (ceiling), or 0 if not cooling down.
    pub fn cooldown_remaining_secs(&self) -> u64 {
        self.cooldown_remaining_secs_at(Instant::now())
    }

    /// Testable variant — remaining cooldown at a specific instant.
    pub fn cooldown_remaining_secs_at(&self, now: Instant) -> u64 {
        self.cooldown_until
            .map(|until| {
                let remaining_ms = until.saturating_duration_since(now).as_millis();
                ((remaining_ms + 999) / 1000).max(1) as u64
            })
            .unwrap_or(0)
    }

    /// Mark that a cooldown signal has been recorded (prevents duplicate logging).
    pub fn mark_cooldown_signal_recorded(&mut self) {
        self.cooldown_signal_recorded = true;
    }

    /// Whether a cooldown signal has been recorded for the current cooldown.
    pub fn is_cooldown_signal_recorded(&self) -> bool {
        self.cooldown_signal_recorded
    }

    /// The model name being tracked.
    pub fn current_model(&self) -> &str {
        &self.model_name
    }

    /// The last error text, if any.
    pub fn last_error_text(&self) -> Option<&str> {
        self.last_error_text.as_deref()
    }

    /// Current consecutive error count.
    pub fn consecutive_errors(&self) -> u32 {
        self.consecutive_errors
    }
}

/// Determines whether an error string should increment the consecutive
/// cooldown-eligible error counter. Only transient infrastructure
/// failures (HTTP, timeout, busy) qualify — not content or auth errors.
fn is_cooldown_eligible_error(error_text: &str) -> bool {
    error_text.contains("模型调用繁忙")
        || error_text.contains("HTTP request failed")
        || error_text.contains("timed out")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_health_is_not_cooling_down() {
        let h = ModelHealth::new("test-model".to_string());
        assert!(!h.is_cooling_down());
        assert_eq!(h.consecutive_errors(), 0);
        assert_eq!(h.current_model(), "test-model");
    }

    #[test]
    fn record_success_resets_errors() {
        let mut h = ModelHealth::new("m".to_string());
        h.record_error("HTTP request failed");
        h.record_error("HTTP request failed");
        assert_eq!(h.consecutive_errors(), 2);
        h.record_success();
        assert_eq!(h.consecutive_errors(), 0);
        assert!(h.last_error_text().is_none());
    }

    #[test]
    fn enters_cooldown_after_threshold() {
        let now = Instant::now();
        let mut h = ModelHealth::new("m".to_string());
        for _ in 0..ModelHealth::COOLDOWN_AFTER_ERRORS {
            h.record_error_at("timed out", now);
        }
        assert!(h.is_cooling_down_at(now));
        assert!(h.cooldown_remaining_secs_at(now) > 0);
    }

    #[test]
    fn cooldown_expires() {
        let now = Instant::now();
        let mut h = ModelHealth::new("m".to_string());
        for _ in 0..ModelHealth::COOLDOWN_AFTER_ERRORS {
            h.record_error_at("timed out", now);
        }
        let after = now + Duration::from_secs(ModelHealth::COOLDOWN_SECS + 1);
        assert!(!h.is_cooling_down_at(after));
        assert_eq!(h.cooldown_remaining_secs_at(after), 0);
    }

    #[test]
    fn non_cooldown_error_resets_streak() {
        let mut h = ModelHealth::new("m".to_string());
        h.record_error("HTTP request failed");
        h.record_error("HTTP request failed");
        assert_eq!(h.consecutive_errors(), 2);
        h.record_error("invalid API key"); // not a cooldown-eligible error
        assert_eq!(h.consecutive_errors(), 0);
    }

    #[test]
    fn cooldown_signal_tracking() {
        let now = Instant::now();
        let mut h = ModelHealth::new("m".to_string());
        for _ in 0..ModelHealth::COOLDOWN_AFTER_ERRORS {
            h.record_error_at("timed out", now);
        }
        assert!(!h.is_cooldown_signal_recorded());
        h.mark_cooldown_signal_recorded();
        assert!(h.is_cooldown_signal_recorded());
        // Success resets the signal flag
        h.record_success();
        assert!(!h.is_cooldown_signal_recorded());
    }
}
