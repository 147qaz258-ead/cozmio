//! CompactWarningSubscriber trait + CompactWarningHook.
//!
//! Allows external systems to subscribe to compact-warning events.
//! Notifies subscribers with token percentage and error threshold state.

/// Trait for receiving compact-warning notifications.
pub trait CompactWarningSubscriber: Send + Sync {
    /// Called when a compact warning is triggered.
    fn on_compact_warning(&self, token_percent_left: u32, is_above_error: bool);
}

/// Hook that notifies all registered subscribers when a compact warning fires.
pub struct CompactWarningHook {
    subscribers: Vec<Box<dyn CompactWarningSubscriber>>,
}

impl CompactWarningHook {
    /// Create an empty hook with no subscribers.
    pub fn new() -> Self {
        Self {
            subscribers: Vec::new(),
        }
    }

    /// Register a subscriber.
    pub fn subscribe(&mut self, sub: Box<dyn CompactWarningSubscriber>) {
        self.subscribers.push(sub);
    }

    /// Notify all subscribers of a compact warning event.
    pub fn notify(&self, token_percent_left: u32, is_above_error: bool) {
        for sub in &self.subscribers {
            sub.on_compact_warning(token_percent_left, is_above_error);
        }
    }

    /// Returns the number of registered subscribers.
    pub fn subscriber_count(&self) -> usize {
        self.subscribers.len()
    }
}

impl Default for CompactWarningHook {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;

    struct TestSubscriber {
        call_count: Arc<AtomicU32>,
        last_percent: Arc<AtomicU32>,
    }

    impl TestSubscriber {
        fn new() -> (Self, Arc<AtomicU32>, Arc<AtomicU32>) {
            let call_count = Arc::new(AtomicU32::new(0));
            let last_percent = Arc::new(AtomicU32::new(0));
            let s = Self {
                call_count: Arc::clone(&call_count),
                last_percent: Arc::clone(&last_percent),
            };
            (s, call_count, last_percent)
        }
    }

    impl CompactWarningSubscriber for TestSubscriber {
        fn on_compact_warning(&self, token_percent_left: u32, _is_above_error: bool) {
            self.call_count.fetch_add(1, Ordering::SeqCst);
            self.last_percent.store(token_percent_left, Ordering::SeqCst);
        }
    }

    #[test]
    fn new_hook_has_no_subscribers() {
        let hook = CompactWarningHook::new();
        assert_eq!(hook.subscriber_count(), 0);
    }

    #[test]
    fn subscribe_adds_subscriber() {
        let mut hook = CompactWarningHook::new();
        let (sub, call_count, _) = TestSubscriber::new();
        hook.subscribe(Box::new(sub));
        assert_eq!(hook.subscriber_count(), 1);
        assert_eq!(call_count.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn notify_calls_subscriber() {
        let mut hook = CompactWarningHook::new();
        let (sub, call_count, last_percent) = TestSubscriber::new();
        hook.subscribe(Box::new(sub));
        hook.notify(25, true);
        assert_eq!(call_count.load(Ordering::SeqCst), 1);
        assert_eq!(last_percent.load(Ordering::SeqCst), 25);
    }

    #[test]
    fn notify_multiple_subscribers() {
        let mut hook = CompactWarningHook::new();
        let (sub1, count1, _) = TestSubscriber::new();
        let (sub2, count2, _) = TestSubscriber::new();
        hook.subscribe(Box::new(sub1));
        hook.subscribe(Box::new(sub2));
        hook.notify(50, false);
        assert_eq!(count1.load(Ordering::SeqCst), 1);
        assert_eq!(count2.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn notify_with_no_subscribers_is_noop() {
        let hook = CompactWarningHook::new();
        hook.notify(10, false);
    }
}
