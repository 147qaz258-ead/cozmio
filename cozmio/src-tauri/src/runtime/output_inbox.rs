//! Thread-safe FIFO output inbox for queuing messages.
//!
//! Extracted from the legacy `main_loop.rs`. This is a generic
//! message queue that prevents output loss when the consumer is
//! busy. No semantic logic — just enqueue / dequeue / length.

use std::collections::VecDeque;
use std::sync::Mutex;

/// A queued output entry with trace metadata.
#[derive(Debug, Clone)]
pub struct QueuedOutput {
    pub message: String,
    pub trace_id: String,
    pub source: String,
    pub created_at: i64,
}

/// Thread-safe FIFO queue for model outputs or other messages.
///
/// Uses interior mutability via `Mutex` so the inbox can be shared
/// across threads without external synchronization.
pub struct OutputInbox {
    pending: Mutex<VecDeque<QueuedOutput>>,
    max_size: usize,
}

impl OutputInbox {
    /// Create a new inbox with the given maximum capacity.
    /// When the queue exceeds `max_size`, the oldest entries are dropped.
    pub fn new(max_size: usize) -> Self {
        OutputInbox {
            pending: Mutex::new(VecDeque::new()),
            max_size,
        }
    }

    /// Enqueue an output. If the queue exceeds `max_size`, the oldest
    /// entry is silently dropped.
    pub fn enqueue(&self, output: QueuedOutput) {
        if let Ok(mut queue) = self.pending.lock() {
            queue.push_back(output);
            while queue.len() > self.max_size {
                queue.pop_front();
            }
        }
    }

    /// Dequeue the oldest entry, if any.
    pub fn dequeue(&self) -> Option<QueuedOutput> {
        self.pending.lock().ok()?.pop_front()
    }

    /// Number of entries currently in the queue.
    pub fn len(&self) -> usize {
        self.pending.lock().map(|q| q.len()).unwrap_or(0)
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_output(id: &str) -> QueuedOutput {
        QueuedOutput {
            message: format!("msg_{}", id),
            trace_id: id.to_string(),
            source: "test".to_string(),
            created_at: 0,
        }
    }

    #[test]
    fn enqueue_dequeue_fifo_order() {
        let inbox = OutputInbox::new(10);
        inbox.enqueue(make_output("a"));
        inbox.enqueue(make_output("b"));
        inbox.enqueue(make_output("c"));
        assert_eq!(inbox.len(), 3);

        let first = inbox.dequeue().expect("should have entry");
        assert_eq!(first.trace_id, "a");
        let second = inbox.dequeue().expect("should have entry");
        assert_eq!(second.trace_id, "b");
    }

    #[test]
    fn dequeue_empty_returns_none() {
        let inbox = OutputInbox::new(10);
        assert!(inbox.dequeue().is_none());
        assert!(inbox.is_empty());
    }

    #[test]
    fn max_size_drops_oldest() {
        let inbox = OutputInbox::new(2);
        inbox.enqueue(make_output("1"));
        inbox.enqueue(make_output("2"));
        inbox.enqueue(make_output("3")); // should drop "1"
        assert_eq!(inbox.len(), 2);

        let first = inbox.dequeue().expect("should have entry");
        assert_eq!(first.trace_id, "2"); // "1" was dropped
    }

    #[test]
    fn len_and_is_empty() {
        let inbox = OutputInbox::new(5);
        assert!(inbox.is_empty());
        assert_eq!(inbox.len(), 0);
        inbox.enqueue(make_output("x"));
        assert!(!inbox.is_empty());
        assert_eq!(inbox.len(), 1);
        inbox.dequeue();
        assert!(inbox.is_empty());
    }
}
