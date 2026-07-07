//! Path helpers for the perception crate.
//!
//! Provides the `ScreenMemoryPaths` type used across capture and storage
//! modules. Delegates to `cozmio_memory::paths` for the underlying
//! directory layout.

use std::path::PathBuf;

/// Sub-paths under the screen_memory data root.
///
/// Replaces the old `crate::utils::paths::ScreenPerceptionSubPaths` which
/// lived in src-tauri. We define the minimal shape here so the crate
/// compiles without depending on the Tauri runtime.
#[derive(Debug, Clone)]
pub struct ScreenMemoryPaths {
    pub db_dir: PathBuf,
    pub videos_dir: PathBuf,
    pub ocr_health_path: PathBuf,
}

impl ScreenMemoryPaths {
    /// Build paths relative to the given data root.
    pub fn from_root(root: &std::path::Path) -> Self {
        let db_dir = root.join("db");
        let videos_dir = root.join("videos");
        let ocr_health_path = db_dir.join("ocr_health.json");
        Self {
            db_dir,
            videos_dir,
            ocr_health_path,
        }
    }

    /// Convenience: build from the default local data dir.
    ///
    /// The actual layout on disk (per AppPaths) is:
    ///   `%LOCALAPPDATA%/cozmio/perception/screen/db/screen_memory.db`
    ///   `%LOCALAPPDATA%/cozmio/perception/screen/videos/`
    ///
    /// The `screen` subdirectory was introduced during the RP-1 crate
    /// reorganization.  Before that, `default_paths()` built
    /// `perception/db/` which no longer exists on disk.
    pub fn default_paths() -> Self {
        let root = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("cozmio")
            .join("perception")
            .join("screen");
        Self::from_root(&root)
    }
}
