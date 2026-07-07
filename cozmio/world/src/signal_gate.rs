use std::time::{Duration, Instant};

#[derive(Debug)]
pub struct SignalWriteGate {
    last_fingerprint: Option<String>,
    last_write_at: Option<Instant>,
    heartbeat_interval: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalWriteKind {
    Changed,
    Heartbeat,
    Skip,
}

impl SignalWriteGate {
    pub fn new(heartbeat_interval: Duration) -> Self {
        Self {
            last_fingerprint: None,
            last_write_at: None,
            heartbeat_interval,
        }
    }

    pub fn decide(&mut self, text: &str, app_name: &str, window_title: &str) -> SignalWriteKind {
        let fingerprint = format!("{}\u{1f}{}\u{1f}{}", text, app_name, window_title);
        let now = Instant::now();

        if self.last_fingerprint.as_ref() != Some(&fingerprint) {
            self.last_fingerprint = Some(fingerprint);
            self.last_write_at = Some(now);
            return SignalWriteKind::Changed;
        }

        let heartbeat_due = self
            .last_write_at
            .map(|last| last.elapsed() >= self.heartbeat_interval)
            .unwrap_or(true);
        if heartbeat_due {
            self.last_write_at = Some(now);
            return SignalWriteKind::Heartbeat;
        }

        SignalWriteKind::Skip
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_duplicate_until_heartbeat_interval() {
        let mut gate = SignalWriteGate::new(Duration::from_secs(60));

        assert_eq!(
            gate.decide("same", "code.exe", "main.rs"),
            SignalWriteKind::Changed
        );
        assert_eq!(
            gate.decide("same", "code.exe", "main.rs"),
            SignalWriteKind::Skip
        );
    }

    #[test]
    fn writes_when_content_changes() {
        let mut gate = SignalWriteGate::new(Duration::from_secs(60));

        assert_eq!(
            gate.decide("a", "code.exe", "main.rs"),
            SignalWriteKind::Changed
        );
        assert_eq!(
            gate.decide("b", "code.exe", "main.rs"),
            SignalWriteKind::Changed
        );
    }
}
