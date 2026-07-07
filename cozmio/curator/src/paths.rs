//! Canonical paths for the Memory Curator subsystem.
//!
//! Layout under <data_local_dir>/cozmio/:
//!   memory/              <- formal model-owned memory files
//!   memory/inbox/        <- mechanical candidate source artifacts
//!   memory_curator/      <- consumption.jsonl + prompts cache
//!   memory_curator/consumption.jsonl
//!
//! Note: this follows the same `<data_local_dir>/cozmio/<subsystem>` regularity
//! as ScreenMemoryPaths and RecallAgentPaths — NOT spec literal `~/.cozmio/`.

use cozmio_memory::utils::paths::AppPaths;

pub type CuratorPaths = cozmio_memory::utils::paths::CuratorSubPaths;

/// Derive CuratorPaths from an existing AppPaths reference.
pub fn from_app_paths(paths: &AppPaths) -> CuratorPaths {
    paths.curator.clone()
}

/// Create default CuratorPaths from the system default AppPaths.
pub fn default_paths() -> CuratorPaths {
    from_app_paths(&AppPaths::default_paths())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn from_data_dir_produces_expected_layout() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = from_app_paths(&AppPaths::new(&base));
        assert_eq!(p.memory_root, base.join("memory"));
        assert_eq!(p.memory_curator_root, base.join("memory_curator"));
        assert_eq!(
            p.ledger_file,
            base.join("memory_curator").join("consumption.jsonl")
        );
    }

    #[test]
    fn default_paths_have_expected_suffixes() {
        let p = default_paths();
        assert!(p.memory_root.ends_with("memory"));
        assert!(p.memory_curator_root.ends_with("memory_curator"));
        assert!(p.ledger_file.ends_with("consumption.jsonl"));
    }

    #[test]
    fn ensure_dirs_does_not_create_category_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let p = from_app_paths(&AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        assert!(p.memory_root.exists());
        assert!(p.memory_curator_root.exists());
        // The 6 category directories should NOT be eagerly created at startup.
        // They are created on-demand by Curator when it first writes into them.
        for d in crate::schema::MEMORY_DIR_NAMES {
            assert!(
                !p.memory_root.join(d).exists(),
                "category dir {} should NOT be created by ensure_dirs",
                d
            );
        }
    }

    #[test]
    fn ensure_dirs_creates_formal_memory_files() {
        let tmp = tempfile::tempdir().unwrap();
        let p = from_app_paths(&AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        for name in &[
            "MEMORY.md",
            "USER.md",
            "workflow.md",
            "project.md",
            "world.md",
        ] {
            assert!(
                p.memory_root.join(name).exists(),
                "formal memory file {} should exist after ensure_dirs",
                name
            );
        }
    }

    #[test]
    fn ensure_dirs_bootstraps_memory_index_content() {
        let tmp = tempfile::tempdir().unwrap();
        let p = from_app_paths(&AppPaths::new(tmp.path()));
        p.ensure_dirs().unwrap();
        let index = std::fs::read_to_string(p.memory_root.join("MEMORY.md")).unwrap();
        assert!(index.contains("[USER.md](USER.md)"));
        assert!(index.contains("[workflow.md](workflow.md)"));
        assert!(index.contains("[project.md](project.md)"));
        assert!(index.contains("[world.md](world.md)"));
    }

    #[test]
    fn curator_paths_is_clone() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = from_app_paths(&AppPaths::new(&base));
        let q = p.clone();
        assert_eq!(p.memory_root, q.memory_root);
        assert_eq!(p.memory_curator_root, q.memory_curator_root);
        assert_eq!(p.ledger_file, q.ledger_file);
    }
}
