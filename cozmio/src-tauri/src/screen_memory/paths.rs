use std::path::PathBuf;

/// Canonical paths for the screen memory subsystem.
#[derive(Debug, Clone)]
pub struct ScreenMemoryPaths {
    pub root_dir: PathBuf,
    pub db_path: PathBuf,
    pub videos_dir: PathBuf,
}

impl ScreenMemoryPaths {
    /// Build paths from the application's data-local directory.
    /// Root: `<data_local_dir>/cozmio/screen_memory`
    pub fn from_data_dir(data_dir: &std::path::Path) -> Self {
        let root_dir = data_dir.join("screen_memory");
        let db_path = root_dir.join("screen_memory.db");
        let videos_dir = root_dir.join("videos");
        Self {
            root_dir,
            db_path,
            videos_dir,
        }
    }

    /// Convenience: derive from `dirs::data_local_dir()`.
    pub fn default_root() -> Self {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio");
        Self::from_data_dir(&data_dir)
    }

    /// Ensure all directories exist on disk.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root_dir)?;
        std::fs::create_dir_all(&self.videos_dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_root_has_expected_suffix() {
        let paths = ScreenMemoryPaths::default_root();
        assert!(paths.root_dir.ends_with("screen_memory"));
        assert!(paths.db_path.ends_with("screen_memory.db"));
        assert!(paths.videos_dir.ends_with("videos"));
    }

    #[test]
    fn from_data_dir_produces_correct_paths() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let paths = ScreenMemoryPaths::from_data_dir(&base);
        assert_eq!(paths.root_dir, base.join("screen_memory"));
        assert_eq!(
            paths.db_path,
            base.join("screen_memory").join("screen_memory.db")
        );
        assert_eq!(paths.videos_dir, base.join("screen_memory").join("videos"));
    }

    #[test]
    fn ensure_dirs_creates_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = ScreenMemoryPaths::from_data_dir(tmp.path());
        paths.ensure_dirs().unwrap();
        assert!(paths.root_dir.exists());
        assert!(paths.videos_dir.exists());
    }
}
