use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RecallAgentPaths {
    pub traces_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl RecallAgentPaths {
    pub fn from_data_dir(data_dir: impl AsRef<Path>) -> Self {
        let recall_root = data_dir.as_ref().join("memory").join("recall");
        Self {
            traces_dir: recall_root.join("traces"),
            cache_dir: recall_root.join("cache"),
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        // Preserve the historical side effect from the prior memory-owned path helper:
        // session startup creates the trace root, while cache remains lazy.
        std::fs::create_dir_all(&self.traces_dir)
    }

    pub fn session_trace_path(&self, date: &str, session_id: &str) -> PathBuf {
        self.traces_dir
            .join(date)
            .join(format!("{}.jsonl", session_id))
    }
}

/// Create default RecallAgentPaths from the system default data directory.
pub fn default_paths() -> RecallAgentPaths {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");
    RecallAgentPaths::from_data_dir(data_dir)
}

pub fn from_data_dir(data_dir: impl AsRef<Path>) -> RecallAgentPaths {
    RecallAgentPaths::from_data_dir(data_dir)
}

pub fn screen_memory_db_path(data_dir: impl AsRef<Path>) -> PathBuf {
    data_dir
        .as_ref()
        .join("perception")
        .join("screen")
        .join("db")
        .join("screen_memory.db")
}
