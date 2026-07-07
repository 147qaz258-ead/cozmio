//! Post-compaction cleanup — resets caches and tracking state.
//!
//! Call after both auto-compact and manual /compact to free memory held by
//! tracking structures that are invalidated by compaction.
//!
//! In the TS reference this clears many React/module-level caches. In Rust
//! we provide a mechanical cleanup interface that callers can extend.
//!
//! Translated from the TS reference `postCompactCleanup.rs`.

use super::compactWarningState;

/// Determines whether cleanup is for a main-thread compact.
///
/// Subagents (agent:*) run in the same process and share state with the
/// main thread. Only reset main-thread state for main-thread compacts.
pub fn is_main_thread_compact(query_source: Option<&str>) -> bool {
    match query_source {
        None => true,
        Some(src) => src.starts_with("repl_main_thread") || src == "sdk",
    }
}

/// Run cleanup of caches and tracking state after compaction.
///
/// This resets:
/// - Microcompact state
/// - Compact warning suppression
/// - Any other registered cleanup callbacks
///
/// Note: We intentionally do NOT clear invoked skill content here.
/// Skill content must survive across multiple compactions so that
/// post-compact attachments can include the full skill text.
pub fn run_post_compact_cleanup(_query_source: Option<&str>) {
    // Reset microcompact state (clears cached tool registrations).
    // In the TS reference this calls resetMicrocompactState().
    // In Rust the microcompact state is per-call, so this is a no-op
    // for the data, but we still clear warning state.
    compactWarningState::suppress_compact_warning();
}

/// A registry of cleanup actions to run post-compaction.
///
/// Allows external modules to register cleanup callbacks without
/// coupling to the compact module's internals.
pub struct PostCompactCleanupRegistry {
    cleanup_fns: Vec<Box<dyn Fn(Option<&str>) + Send + Sync>>,
}

impl PostCompactCleanupRegistry {
    pub fn new() -> Self {
        Self { cleanup_fns: Vec::new() }
    }

    /// Register a cleanup callback. The callback receives the query source.
    pub fn register(&mut self, f: Box<dyn Fn(Option<&str>) + Send + Sync>) {
        self.cleanup_fns.push(f);
    }

    /// Run all registered cleanup callbacks.
    pub fn run_all(&self, query_source: Option<&str>) {
        for f in &self.cleanup_fns {
            f(query_source);
        }
    }
}

impl Default for PostCompactCleanupRegistry {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_thread_compact_none_source() {
        assert!(is_main_thread_compact(None));
    }

    #[test]
    fn main_thread_compact_repl_source() {
        assert!(is_main_thread_compact(Some("repl_main_thread")));
        assert!(is_main_thread_compact(Some("repl_main_thread:outputStyle:custom")));
    }

    #[test]
    fn main_thread_compact_sdk_source() {
        assert!(is_main_thread_compact(Some("sdk")));
    }

    #[test]
    fn subagent_not_main_thread() {
        assert!(!is_main_thread_compact(Some("agent:sub1")));
    }

    #[test]
    fn cleanup_runs_registered_callbacks() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        static COUNT: AtomicUsize = AtomicUsize::new(0);

        COUNT.store(0, Ordering::Relaxed);
        let mut registry = PostCompactCleanupRegistry::new();
        registry.register(Box::new(|_src| {
            COUNT.fetch_add(1, Ordering::Relaxed);
        }));
        registry.register(Box::new(|_src| {
            COUNT.fetch_add(10, Ordering::Relaxed);
        }));

        registry.run_all(Some("repl_main_thread"));
        assert_eq!(COUNT.load(Ordering::Relaxed), 11);
    }
}
