//! AtomicBool-based warning suppression for compact warnings.
//!
//! Prevents duplicate warning notifications during a single compaction cycle.
//! Uses SeqCst ordering to ensure visibility across threads.

use std::sync::atomic::{AtomicBool, Ordering};

static COMPACT_WARNING_SUPPRESSED: AtomicBool = AtomicBool::new(false);

/// Returns `true` if compact warnings are currently suppressed.
pub fn is_compact_warning_suppressed() -> bool {
    COMPACT_WARNING_SUPPRESSED.load(Ordering::SeqCst)
}

/// Suppress compact warnings until explicitly cleared.
pub fn suppress_compact_warning() {
    COMPACT_WARNING_SUPPRESSED.store(true, Ordering::SeqCst);
}

/// Clear the compact warning suppression flag.
pub fn clear_compact_warning_suppression() {
    COMPACT_WARNING_SUPPRESSED.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initially_not_suppressed() {
        clear_compact_warning_suppression();
        assert!(!is_compact_warning_suppressed());
    }

    #[test]
    fn suppress_and_check() {
        clear_compact_warning_suppression();
        suppress_compact_warning();
        assert!(is_compact_warning_suppressed());
        clear_compact_warning_suppression();
    }

    #[test]
    fn clear_restores_unsuppressed() {
        suppress_compact_warning();
        assert!(is_compact_warning_suppressed());
        clear_compact_warning_suppression();
        assert!(!is_compact_warning_suppressed());
    }

    #[test]
    fn double_suppress_is_idempotent() {
        clear_compact_warning_suppression();
        suppress_compact_warning();
        suppress_compact_warning();
        assert!(is_compact_warning_suppressed());
        clear_compact_warning_suppression();
    }

    #[test]
    fn double_clear_is_idempotent() {
        clear_compact_warning_suppression();
        clear_compact_warning_suppression();
        assert!(!is_compact_warning_suppressed());
    }
}
