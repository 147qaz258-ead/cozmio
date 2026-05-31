//! Canonical paths for the Memory Curator subsystem.
//!
//! Layout under <data_local_dir>/cozmio/:
//!   memory/              <- 6 top-level dirs (Curator-managed)
//!   memory_curator/      <- consumption.jsonl + prompts cache
//!   memory_curator/consumption.jsonl
//!
//! Note: this follows the same `<data_local_dir>/cozmio/<subsystem>` regularity
//! as ScreenMemoryPaths and RecallAgentPaths — NOT spec literal `~/.cozmio/`.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct CuratorPaths {
    pub memory_root: PathBuf,
    pub memory_curator_root: PathBuf,
    pub ledger_file: PathBuf,
}

impl CuratorPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        let memory_root = data_dir.join("memory");
        let memory_curator_root = data_dir.join("memory_curator");
        let ledger_file = memory_curator_root.join("consumption.jsonl");
        Self {
            memory_root,
            memory_curator_root,
            ledger_file,
        }
    }

    /// `%LOCALAPPDATA%\cozmio\memory_curator\world_cursor.json`
    pub fn world_cursor_path(&self) -> PathBuf {
        self.memory_curator_root.join("world_cursor.json")
    }

    pub fn default_paths() -> Self {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio");
        Self::from_data_dir(&data_dir)
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.memory_root)?;
        std::fs::create_dir_all(&self.memory_curator_root)?;
        // Pre-create the 6 fixed top-level dirs so Curator can immediately write.
        for d in crate::memory_curator::schema::MEMORY_DIR_NAMES {
            std::fs::create_dir_all(self.memory_root.join(d))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_data_dir_produces_expected_layout() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = CuratorPaths::from_data_dir(&base);
        assert_eq!(p.memory_root, base.join("memory"));
        assert_eq!(p.memory_curator_root, base.join("memory_curator"));
        assert_eq!(
            p.ledger_file,
            base.join("memory_curator").join("consumption.jsonl")
        );
    }

    #[test]
    fn default_paths_have_expected_suffixes() {
        let p = CuratorPaths::default_paths();
        assert!(p.memory_root.ends_with("memory"));
        assert!(p.memory_curator_root.ends_with("memory_curator"));
        assert!(p.ledger_file.ends_with("consumption.jsonl"));
    }

    #[test]
    fn ensure_dirs_creates_six_top_level_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let p = CuratorPaths::from_data_dir(tmp.path());
        p.ensure_dirs().unwrap();
        assert!(p.memory_root.exists());
        assert!(p.memory_curator_root.exists());
        for d in crate::memory_curator::schema::MEMORY_DIR_NAMES {
            assert!(p.memory_root.join(d).is_dir(), "missing {}", d);
        }
    }

    #[test]
    fn curator_paths_is_clone() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = CuratorPaths::from_data_dir(&base);
        let q = p.clone();
        assert_eq!(p.memory_root, q.memory_root);
        assert_eq!(p.memory_curator_root, q.memory_curator_root);
        assert_eq!(p.ledger_file, q.ledger_file);
    }
}
