//! Canonical paths for the world projector.
//!
//! Layout under `<data_local_dir>/cozmio/`:
//!
//! ```text
//! world/
//!   current.md                 # sliding 30-min view, rewritten 1 Hz
//!   days/
//!     2026-05-27.md            # natural day bucket (from 0:00 local)
//!     2026-05-26.md
//! ```
//!
//! Tracks the same `<data_dir>/<subsystem>` regularity as
//! `ScreenMemoryPaths` and `CuratorPaths`.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct WorldProjectorPaths {
    pub world_root: PathBuf,
    pub current_md_path: PathBuf,
    pub days_dir: PathBuf,
}

impl WorldProjectorPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        let world_root = data_dir.join("world");
        let current_md_path = world_root.join("current.md");
        let days_dir = world_root.join("days");
        Self {
            world_root,
            current_md_path,
            days_dir,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.world_root)?;
        std::fs::create_dir_all(&self.days_dir)?;
        Ok(())
    }

    /// `<world_root>/days/<YYYY-MM-DD>.md`
    pub fn day_md_path(&self, date: chrono::NaiveDate) -> PathBuf {
        self.days_dir.join(format!("{}.md", date.format("%Y-%m-%d")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_data_dir_produces_expected_layout() {
        let base = PathBuf::from("/tmp/cozmio-test");
        let p = WorldProjectorPaths::from_data_dir(&base);
        assert_eq!(p.world_root, base.join("world"));
        assert_eq!(p.current_md_path, base.join("world").join("current.md"));
        assert_eq!(p.days_dir, base.join("world").join("days"));
    }

    #[test]
    fn ensure_dirs_creates_world_root_and_days_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let p = WorldProjectorPaths::from_data_dir(tmp.path());
        p.ensure_dirs().unwrap();
        assert!(p.world_root.is_dir());
        assert!(p.days_dir.is_dir());
    }

    #[test]
    fn day_md_path_uses_iso_date_format() {
        let tmp = tempfile::tempdir().unwrap();
        let p = WorldProjectorPaths::from_data_dir(tmp.path());
        let d = chrono::NaiveDate::from_ymd_opt(2026, 5, 27).unwrap();
        let got = p.day_md_path(d);
        assert!(got.ends_with("days/2026-05-27.md") || got.ends_with("days\\2026-05-27.md"));
    }
}
