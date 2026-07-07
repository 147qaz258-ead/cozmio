use std::path::PathBuf;

use crate::paths::{AppPaths, ContextCompactorSubPaths};

/// Paths for context compactor output.
pub type ContextCompactorPaths = ContextCompactorSubPaths;

impl ContextCompactorSubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.context_compactor.clone()
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.compact_root).map_err(|e| format!("create compact_root: {}", e))?;
        std::fs::create_dir_all(&self.handoff_root).map_err(|e| format!("create handoff_root: {}", e))?;
        Ok(())
    }

    pub fn session_dir(&self, session_id: &str) -> PathBuf {
        self.compact_root.join(session_id)
    }

    pub fn packet_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id).join(format!("{}.packet.json", compact_id))
    }

    pub fn prompt_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id).join(format!("{}.prompt.md", compact_id))
    }

    pub fn summary_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.session_dir(session_id).join(format!("{}.summary.md", compact_id))
    }

    pub fn latest_summary(&self, session_id: &str) -> Option<PathBuf> {
        let dir = self.session_dir(session_id);
        let entries = std::fs::read_dir(&dir).ok()?;
        let mut summaries: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|ext| ext == "md").unwrap_or(false)
                    && p.file_stem()
                        .and_then(|s| s.to_str())
                        .map(|s| s.ends_with(".summary"))
                        .unwrap_or(false)
            })
            .collect();
        summaries.sort();
        summaries.pop()
    }

    // Handoff-specific paths
    pub fn handoff_session_dir(&self, session_id: &str) -> PathBuf {
        self.handoff_root.join(session_id)
    }

    pub fn handoff_md_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.handoff_session_dir(session_id).join(format!("{}.md", compact_id))
    }

    pub fn handoff_packet_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.handoff_session_dir(session_id).join(format!("{}.packet.json", compact_id))
    }

    pub fn handoff_prompt_path(&self, session_id: &str, compact_id: &str) -> PathBuf {
        self.handoff_session_dir(session_id).join(format!("{}.prompt.md", compact_id))
    }

    pub fn latest_handoff(&self, session_id: &str) -> Option<PathBuf> {
        let dir = self.handoff_session_dir(session_id);
        if !dir.exists() {
            return None;
        }
        let entries = std::fs::read_dir(&dir).ok()?;
        let mut handoffs: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|ext| ext == "md").unwrap_or(false)
            })
            .collect();
        handoffs.sort();
        handoffs.pop()
    }
}
