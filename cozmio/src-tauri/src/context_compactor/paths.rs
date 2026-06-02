//! Canonical paths for the context compactor.
//!
//! Layout under `<data_local_dir>/cozmio/memory/compact/<session-id>/`:
//!
//! ```text
//! <compact-id>.packet.json   # input sources snapshot
//! <compact-id>.prompt.md     # model prompt
//! <compact-id>.summary.md    # model output (plain text summary)
//! ```

use std::path::{Path, PathBuf};

/// Paths for the context compactor subsystem.
#[derive(Debug, Clone)]
pub struct ContextCompactorPaths {
    /// Root of the compaction output: `<data_dir>/memory/compact/`.
    pub compact_root: PathBuf,
}

impl ContextCompactorPaths {
    /// Create paths from the application data directory.
    pub fn from_data_dir(data_dir: &Path) -> Self {
        Self {
            compact_root: data_dir.join("memory").join("compact"),
        }
    }

    /// Ensure the compact root directory exists.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.compact_root)?;
        Ok(())
    }

    /// Directory for a specific session's compactions:
    /// `<compact_root>/<session_id>/`.
    pub fn session_dir(&self, session_id: &str) -> PathBuf {
        self.compact_root.join(session_id)
    }

    /// Packet JSON path: `<session_dir>/<compact_id>.packet.json`.
    pub fn packet_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{compact_id}.packet.json"))
    }

    /// Prompt markdown path: `<session_dir>/<compact_id>.prompt.md`.
    pub fn prompt_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{compact_id}.prompt.md"))
    }

    /// Summary markdown path: `<session_dir>/<compact_id>.summary.md`.
    pub fn summary_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id)
            .join(format!("{compact_id}.summary.md"))
    }

    /// Find the most recent summary file for a session.
    pub fn latest_summary(&self, session_id: &str) -> Option<PathBuf> {
        let dir = self.session_dir(session_id);
        let entries = std::fs::read_dir(&dir).ok()?;
        let mut summaries: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .map(|ext| ext == "md")
                    .unwrap_or(false)
                    && p.file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| s.ends_with(".summary"))
                        .unwrap_or(false)
            })
            .collect();
        summaries.sort();
        summaries.pop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_data_dir_produces_expected_layout() {
        let base = PathBuf::from("/tmp/cozmio-test");
        let p = ContextCompactorPaths::from_data_dir(&base);
        assert_eq!(p.compact_root, base.join("memory").join("compact"));
    }

    #[test]
    fn session_dir_nests_under_compact_root() {
        let base = PathBuf::from("/tmp/cozmio-test");
        let p = ContextCompactorPaths::from_data_dir(&base);
        assert_eq!(
            p.session_dir("sess-123"),
            base.join("memory").join("compact").join("sess-123")
        );
    }

    #[test]
    fn file_paths_use_compact_id() {
        let base = PathBuf::from("/tmp/cozmio-test");
        let p = ContextCompactorPaths::from_data_dir(&base);
        let session = "sess-1";
        let compact = "c-001";
        assert!(p.packet_path(session, compact).ends_with("c-001.packet.json"));
        assert!(p.prompt_path(session, compact).ends_with("c-001.prompt.md"));
        assert!(p.summary_path(session, compact).ends_with("c-001.summary.md"));
    }

    #[test]
    fn ensure_dirs_creates_compact_root() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ContextCompactorPaths::from_data_dir(tmp.path());
        p.ensure_dirs().unwrap();
        assert!(p.compact_root.is_dir());
    }

    #[test]
    fn latest_summary_returns_none_on_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let p = ContextCompactorPaths::from_data_dir(tmp.path());
        assert!(p.latest_summary("nonexistent").is_none());
    }
}
