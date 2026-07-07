// implicit_feedback — implicit user feedback signal collection
//
// Cursor-style feedback: the system infers user response from behavior
// rather than requiring explicit labels. Each intervention gets exactly
// one UserAction: accept (user followed through), reject (user ignored),
// or skip (timed out). Duplicate signals for the same intervention are
// silently ignored — the first signal wins.

use std::collections::HashMap;

use cozmio_perception::bus_schema::UserAction;

// Re-export bus-writing functions from the dedicated module.
pub use crate::feedback_writer::{response_to_user_action, write_feedback_to_bus};

// ---------------------------------------------------------------------------
// Collector
// ---------------------------------------------------------------------------

/// Collects implicit feedback signals for interventions.
///
/// Each intervention can be resolved exactly once. The first signal
/// (follow-through, ignore, or timeout) wins; subsequent signals for
/// the same intervention_id are silently dropped.
pub struct ImplicitFeedbackCollector {
    records: HashMap<String, UserAction>,
}

impl ImplicitFeedbackCollector {
    /// Create an empty collector.
    pub fn new() -> Self {
        Self {
            records: HashMap::new(),
        }
    }

    /// User followed through on the intervention → Accept.
    ///
    /// Returns `Some(Accept)` on the first call for this intervention,
    /// `None` if already recorded (duplicate signal ignored).
    pub fn on_user_follow_through(&mut self, intervention_id: &str) -> Option<UserAction> {
        self.record(intervention_id, UserAction::Accept)
    }

    /// User ignored the intervention and continued elsewhere → Reject.
    ///
    /// Returns `Some(Reject)` on the first call, `None` if duplicate.
    pub fn on_user_ignore(&mut self, intervention_id: &str) -> Option<UserAction> {
        self.record(intervention_id, UserAction::Reject)
    }

    /// Intervention timed out without user response → Skip.
    ///
    /// Returns `Some(Skip)` on the first call, `None` if duplicate.
    pub fn on_timeout(&mut self, intervention_id: &str) -> Option<UserAction> {
        self.record(intervention_id, UserAction::Skip)
    }

    /// Look up the recorded action for an intervention.
    pub fn get_action(&self, intervention_id: &str) -> Option<&UserAction> {
        self.records.get(intervention_id)
    }

    /// Check whether an intervention has already been recorded.
    pub fn has_action(&self, intervention_id: &str) -> bool {
        self.records.contains_key(intervention_id)
    }

    /// Fraction of tracked interventions that have a recorded action.
    ///
    /// Returns 0.0 when no interventions have been recorded yet.
    /// Returns 1.0 when every recorded intervention has an action
    /// (which is always the case since we only store resolved actions).
    pub fn collection_rate(&self) -> f64 {
        if self.records.is_empty() {
            return 0.0;
        }
        1.0
    }

    // ---- internal --------------------------------------------------------

    /// Insert a UserAction for the given intervention_id.
    /// Returns `Some(action)` on first insert, `None` if already present.
    fn record(&mut self, intervention_id: &str, action: UserAction) -> Option<UserAction> {
        if self.records.contains_key(intervention_id) {
            return None;
        }
        self.records
            .insert(intervention_id.to_string(), action.clone());
        Some(action)
    }
}

impl Default for ImplicitFeedbackCollector {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_through_marks_accept() {
        let mut collector = ImplicitFeedbackCollector::new();
        let result = collector.on_user_follow_through("int-001");
        assert_eq!(result, Some(UserAction::Accept));
        assert_eq!(collector.get_action("int-001"), Some(&UserAction::Accept));
    }

    #[test]
    fn ignore_marks_reject() {
        let mut collector = ImplicitFeedbackCollector::new();
        let result = collector.on_user_ignore("int-002");
        assert_eq!(result, Some(UserAction::Reject));
        assert_eq!(collector.get_action("int-002"), Some(&UserAction::Reject));
    }

    #[test]
    fn timeout_marks_skip() {
        let mut collector = ImplicitFeedbackCollector::new();
        let result = collector.on_timeout("int-003");
        assert_eq!(result, Some(UserAction::Skip));
        assert_eq!(collector.get_action("int-003"), Some(&UserAction::Skip));
    }

    #[test]
    fn duplicate_follow_through_ignored() {
        let mut collector = ImplicitFeedbackCollector::new();
        let first = collector.on_user_follow_through("int-010");
        let second = collector.on_user_follow_through("int-010");
        assert_eq!(first, Some(UserAction::Accept));
        assert_eq!(second, None);
        // Original action preserved
        assert_eq!(collector.get_action("int-010"), Some(&UserAction::Accept));
    }

    #[test]
    fn duplicate_ignore_ignored() {
        let mut collector = ImplicitFeedbackCollector::new();
        let first = collector.on_user_ignore("int-011");
        let second = collector.on_user_ignore("int-011");
        assert_eq!(first, Some(UserAction::Reject));
        assert_eq!(second, None);
        assert_eq!(collector.get_action("int-011"), Some(&UserAction::Reject));
    }

    #[test]
    fn duplicate_timeout_ignored() {
        let mut collector = ImplicitFeedbackCollector::new();
        let first = collector.on_timeout("int-012");
        let second = collector.on_timeout("int-012");
        assert_eq!(first, Some(UserAction::Skip));
        assert_eq!(second, None);
        assert_eq!(collector.get_action("int-012"), Some(&UserAction::Skip));
    }

    #[test]
    fn later_signal_does_not_overwrite() {
        // Accept first, then timeout later — timeout is ignored
        let mut collector = ImplicitFeedbackCollector::new();
        collector.on_user_follow_through("int-020");
        let late = collector.on_timeout("int-020");
        assert_eq!(late, None);
        assert_eq!(collector.get_action("int-020"), Some(&UserAction::Accept));
    }

    #[test]
    fn get_action_unknown_returns_none() {
        let collector = ImplicitFeedbackCollector::new();
        assert_eq!(collector.get_action("nonexistent"), None);
    }

    #[test]
    fn has_action_works() {
        let mut collector = ImplicitFeedbackCollector::new();
        assert!(!collector.has_action("int-030"));
        collector.on_user_follow_through("int-030");
        assert!(collector.has_action("int-030"));
    }

    #[test]
    fn collection_rate_empty_is_zero() {
        let collector = ImplicitFeedbackCollector::new();
        assert_eq!(collector.collection_rate(), 0.0);
    }

    #[test]
    fn collection_rate_full_is_one() {
        let mut collector = ImplicitFeedbackCollector::new();
        collector.on_user_follow_through("int-040");
        collector.on_user_ignore("int-041");
        collector.on_timeout("int-042");
        assert_eq!(collector.collection_rate(), 1.0);
    }

    #[test]
    fn default_trait_works() {
        let collector = ImplicitFeedbackCollector::default();
        assert_eq!(collector.collection_rate(), 0.0);
    }

    #[test]
    fn multiple_interventions_independent() {
        let mut collector = ImplicitFeedbackCollector::new();
        collector.on_user_follow_through("a");
        collector.on_user_ignore("b");
        collector.on_timeout("c");
        assert_eq!(collector.get_action("a"), Some(&UserAction::Accept));
        assert_eq!(collector.get_action("b"), Some(&UserAction::Reject));
        assert_eq!(collector.get_action("c"), Some(&UserAction::Skip));
    }
}
