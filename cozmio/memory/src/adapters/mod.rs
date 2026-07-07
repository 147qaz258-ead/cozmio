//! Memory source adapters and adapter registry.
//! RP-8: Pluggable data source adapters for memory_entries.
pub mod screen_capture_adapter;
pub use screen_capture_adapter::ScreenCaptureAdapter;

use std::collections::HashMap;

use crate::memory_entry::MemoryEntry;

// ---------------------------------------------------------------------------
// RawData types (PRD §3.4 + Appendix F.1)
// ---------------------------------------------------------------------------

/// Raw data types from various memory sources.
///
/// Each variant carries the raw, unprocessed data from a specific source.
/// Adapters receive RawData in `format_entry` and produce answer-grade
/// MemoryEntry content from it. This is a mechanical pipeline: raw → formatted.
/// No semantic judgment is applied — the model decides meaning.
#[derive(Debug, Clone)]
pub enum RawData {
    /// Window activity data from screen capture.
    ScreenCapture {
        process_name: String,
        window_titles: Vec<String>,
        duration_secs: i64,
        start_timestamp: i64,
    },
    /// Text content from a file source (migration, write tool, etc.).
    FileContent { path: String, content: String },
    /// Placeholder for future data sources (email, calendar, etc.).
    /// Not yet implemented — added for type completeness.
    Other {
        source_kind: String,
        raw_text: String,
    },
}

// ---------------------------------------------------------------------------
// Adapter trait (PRD §3.4 + Appendix F.1)
// ---------------------------------------------------------------------------

/// A memory data source adapter (PRD 3.4 + Appendix F).
///
/// Each adapter pulls data from a specific source (screen capture,
/// email, calendar, etc.) and converts it to MemoryEntry instances.
///
/// Adapters do NOT make semantic judgments about importance, urgency,
/// or user intent. They only perform mechanical aggregation (dedup,
/// time grouping, formatting).
pub trait MemorySourceAdapter: Send + Sync {
    /// Data source name identifier.
    fn source_name(&self) -> &str;

    /// Pull new entries since the given timestamp (incremental).
    /// `None` means "pull all available data" (first poll).
    /// Returns entries ordered by timestamp ASC.
    fn poll_new_entries(&self, since: Option<i64>) -> Result<Vec<MemoryEntry>, String>;

    /// Format a RawData item into a MemoryEntry.
    /// This is the mechanical formatting step: raw data → structured entry.
    /// No semantic judgment — only mechanical aggregation and dedup.
    fn format_entry(&self, raw: &RawData) -> Result<MemoryEntry, String>;

    /// Whether this data source is currently available.
    fn is_available(&self) -> bool;
}

/// Adapter registry (PRD Appendix F.2).
///
/// Manages registered adapters and tracks the last poll timestamp
/// for each, enabling incremental polling.
pub struct AdapterRegistry {
    adapters: HashMap<String, Box<dyn MemorySourceAdapter>>,
    last_poll_timestamp: HashMap<String, i64>,
}

impl AdapterRegistry {
    pub fn new() -> Self {
        Self {
            adapters: HashMap::new(),
            last_poll_timestamp: HashMap::new(),
        }
    }

    /// Register an adapter.
    pub fn register(&mut self, adapter: Box<dyn MemorySourceAdapter>) {
        let name = adapter.source_name().to_string();
        self.adapters.insert(name, adapter);
    }

    /// Poll all registered adapters, collecting new entries.
    /// Each adapter is polled incrementally from its last poll timestamp.
    /// First poll uses None (meaning "all available data").
    pub fn poll_all(&mut self) -> Vec<MemoryEntry> {
        let mut entries = Vec::new();
        for (name, adapter) in &self.adapters {
            if !adapter.is_available() {
                log::debug!("[adapter_registry] skipping unavailable adapter: {name}");
                continue;
            }
            let since = self.last_poll_timestamp.get(name).copied();
            match adapter.poll_new_entries(since) {
                Ok(new_entries) => {
                    if let Some(last) = new_entries.last() {
                        self.last_poll_timestamp
                            .insert(name.clone(), last.timestamp);
                    }
                    log::debug!(
                        "[adapter_registry] adapter {} returned {} new entries",
                        name,
                        new_entries.len()
                    );
                    entries.extend(new_entries);
                }
                Err(e) => {
                    log::warn!("[adapter_registry] poll failed for {}: {e}", name);
                }
            }
        }
        entries
    }

    /// Number of registered adapters.
    pub fn adapter_count(&self) -> usize {
        self.adapters.len()
    }

    /// Whether a specific adapter is registered.
    pub fn has_adapter(&self, name: &str) -> bool {
        self.adapters.contains_key(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StubAdapter {
        name: &'static str,
        available: bool,
        entries: Vec<MemoryEntry>,
    }

    impl MemorySourceAdapter for StubAdapter {
        fn source_name(&self) -> &str {
            self.name
        }
        fn poll_new_entries(&self, _since: Option<i64>) -> Result<Vec<MemoryEntry>, String> {
            Ok(self.entries.clone())
        }
        fn format_entry(&self, raw: &RawData) -> Result<MemoryEntry, String> {
            match raw {
                RawData::FileContent { path, content } => {
                    Ok(MemoryEntry::new(self.name, 0, content, vec![path.clone()]))
                }
                RawData::Other { raw_text, .. } => {
                    Ok(MemoryEntry::new(self.name, 0, raw_text, vec![]))
                }
                _ => Ok(MemoryEntry::new(self.name, 0, "stub", vec![])),
            }
        }
        fn is_available(&self) -> bool {
            self.available
        }
    }

    #[test]
    fn register_and_count() {
        let mut reg = AdapterRegistry::new();
        assert_eq!(reg.adapter_count(), 0);
        reg.register(Box::new(StubAdapter {
            name: "test",
            available: true,
            entries: vec![],
        }));
        assert_eq!(reg.adapter_count(), 1);
    }

    #[test]
    fn poll_all_skips_unavailable() {
        let mut reg = AdapterRegistry::new();
        reg.register(Box::new(StubAdapter {
            name: "offline",
            available: false,
            entries: vec![MemoryEntry::new("offline", 1, "x", vec![])],
        }));
        let entries = reg.poll_all();
        assert!(entries.is_empty());
    }

    #[test]
    fn poll_all_collects_entries() {
        let mut reg = AdapterRegistry::new();
        reg.register(Box::new(StubAdapter {
            name: "src",
            available: true,
            entries: vec![
                MemoryEntry::new("src", 100, "a", vec![]),
                MemoryEntry::new("src", 200, "b", vec![]),
            ],
        }));
        let entries = reg.poll_all();
        assert_eq!(entries.len(), 2);
    }

    #[test]
    fn poll_all_updates_last_timestamp() {
        let mut reg = AdapterRegistry::new();
        reg.register(Box::new(StubAdapter {
            name: "src",
            available: true,
            entries: vec![MemoryEntry::new("src", 500, "c", vec![])],
        }));
        reg.poll_all();
        assert_eq!(reg.last_poll_timestamp.get("src"), Some(&500));
    }

    #[test]
    fn has_adapter_checks_registration() {
        let mut reg = AdapterRegistry::new();
        assert!(!reg.has_adapter("test"));
        reg.register(Box::new(StubAdapter {
            name: "test",
            available: true,
            entries: vec![],
        }));
        assert!(reg.has_adapter("test"));
        assert!(!reg.has_adapter("other"));
    }

    #[test]
    fn format_entry_produces_memory_entry() {
        let adapter = StubAdapter {
            name: "test",
            available: true,
            entries: vec![],
        };
        let raw = RawData::FileContent {
            path: "memory/test.md".to_string(),
            content: "test content".to_string(),
        };
        let entry = adapter.format_entry(&raw).unwrap();
        assert_eq!(entry.source, "test");
        assert_eq!(entry.content, "test content");
    }

    #[test]
    fn poll_all_first_poll_uses_none_since() {
        // First poll should pass None (meaning "all data") to the adapter.
        // The StubAdapter ignores since, but the registry correctly passes None
        // on the first poll (no last_poll_timestamp entry exists).
        let mut reg = AdapterRegistry::new();
        reg.register(Box::new(StubAdapter {
            name: "src",
            available: true,
            entries: vec![MemoryEntry::new("src", 100, "first", vec![])],
        }));
        // Before first poll, there is no last_poll_timestamp for "src"
        assert!(reg.last_poll_timestamp.get("src").is_none());
        let entries = reg.poll_all();
        assert_eq!(entries.len(), 1);
        // After poll, timestamp is set
        assert_eq!(reg.last_poll_timestamp.get("src"), Some(&100));
    }
}
