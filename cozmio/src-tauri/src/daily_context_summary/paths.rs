//! Canonical paths for daily context summary.
//!
//! Layout under `<data_local_dir>/cozmio/memory/daily/`:
//!
//! ```text
//! YYYY-MM-DD.packet.json   # input sources snapshot
//! YYYY-MM-DD.prompt.md     # model prompt
//! YYYY-MM-DD.summary.md    # model output (plain text summary)
//! ```

use std::path::{Path, PathBuf};

/// Paths for the daily context summary subsystem.
#[derive(Debug, Clone)]
pub struct DailyContextSummaryPaths {
    /// Root of the daily summary output: `<data_dir>/memory/daily/`.
    pub daily_root: PathBuf,
}

impl DailyContextSummaryPaths {
    /// Create paths from the application data directory.
    pub fn from_data_dir(data_dir: &Path) -> Self {
        Self {
            daily_root: data_dir.join("memory").join("daily"),
        }
    }

    /// Ensure the daily root directory exists.
    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.daily_root)?;
        Ok(())
    }

    /// Packet JSON path: `<daily_root>/<date>.packet.json`.
    pub fn packet_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{date}.packet.json"))
    }

    /// Prompt markdown path: `<daily_root>/<date>.prompt.md`.
    pub fn prompt_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{date}.prompt.md"))
    }

    /// Summary markdown path: `<daily_root>/<date>.summary.md`.
    pub fn summary_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{date}.summary.md"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_data_dir_produces_expected_layout() {
        let base = PathBuf::from("/tmp/cozmio-test");
        let p = DailyContextSummaryPaths::from_data_dir(&base);
        assert_eq!(p.daily_root, base.join("memory").join("daily"));
    }

    #[test]
    fn file_paths_use_date() {
        let base = PathBuf::from("/tmp/cozmio-test");
        let p = DailyContextSummaryPaths::from_data_dir(&base);
        let date = "2026-05-31";
        assert!(p.packet_path(date).ends_with("2026-05-31.packet.json"));
        assert!(p.prompt_path(date).ends_with("2026-05-31.prompt.md"));
        assert!(p.summary_path(date).ends_with("2026-05-31.summary.md"));
    }

    #[test]
    fn ensure_dirs_creates_daily_root() {
        let tmp = tempfile::tempdir().unwrap();
        let p = DailyContextSummaryPaths::from_data_dir(tmp.path());
        p.ensure_dirs().unwrap();
        assert!(p.daily_root.is_dir());
    }
}
