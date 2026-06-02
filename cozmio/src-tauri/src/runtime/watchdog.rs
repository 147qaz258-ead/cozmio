//! Iteration watchdog — detects long-running iterations by elapsed time.
//!
//! In the legacy `main_loop.rs`, watchdog logic was inlined as a simple
//! elapsed-time check at the top of each loop iteration. This module
//! formalizes the pattern into a reusable struct that any loop can use
//! to detect hangs or unusually slow iterations.

use std::time::{Duration, Instant};

/// Tracks the elapsed time of the current iteration and reports
/// when a configurable timeout threshold has been exceeded.
pub struct Watchdog {
    name: String,
    timeout: Duration,
    last_heartbeat: Instant,
}

impl Watchdog {
    /// Create a new watchdog with a given name and timeout threshold.
    pub fn new(name: &str, timeout: Duration) -> Self {
        Watchdog {
            name: name.to_string(),
            timeout,
            last_heartbeat: Instant::now(),
        }
    }

    /// Record a heartbeat — resets the elapsed timer.
    /// Call this at the start of each iteration.
    pub fn heartbeat(&mut self) {
        self.last_heartbeat = Instant::now();
    }

    /// Returns `true` if the timeout has been exceeded since the
    /// last heartbeat.
    pub fn is_expired(&self) -> bool {
        self.last_heartbeat.elapsed() > self.timeout
    }

    /// Returns the elapsed duration since the last heartbeat.
    pub fn elapsed(&self) -> Duration {
        self.last_heartbeat.elapsed()
    }

    /// The watchdog's name (for logging).
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The configured timeout threshold.
    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Check the watchdog and return a warning message if expired,
    /// or `None` if within the timeout.
    pub fn check(&self) -> Option<String> {
        if self.is_expired() {
            Some(format!(
                "[WATCHDOG] {} iteration took {:.1}s (>{:.0}s threshold). Possible hang detected.",
                self.name,
                self.elapsed().as_secs_f64(),
                self.timeout.as_secs_f64(),
            ))
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_watchdog_is_not_expired() {
        let w = Watchdog::new("test", Duration::from_secs(60));
        assert!(!w.is_expired());
        assert_eq!(w.name(), "test");
        assert_eq!(w.timeout(), Duration::from_secs(60));
    }

    #[test]
    fn heartbeat_resets_elapsed() {
        let mut w = Watchdog::new("test", Duration::from_secs(60));
        // Immediately after creation, elapsed should be very small
        assert!(w.elapsed() < Duration::from_secs(1));
        w.heartbeat();
        assert!(w.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn check_returns_none_when_not_expired() {
        let w = Watchdog::new("test", Duration::from_secs(60));
        assert!(w.check().is_none());
    }

    #[test]
    fn check_returns_warning_when_expired() {
        // Use a very short timeout to test expiry
        let w = Watchdog::new("test_loop", Duration::from_millis(1));
        std::thread::sleep(Duration::from_millis(5));
        let msg = w.check();
        assert!(msg.is_some());
        let msg = msg.unwrap();
        assert!(msg.contains("WATCHDOG"));
        assert!(msg.contains("test_loop"));
    }
}
