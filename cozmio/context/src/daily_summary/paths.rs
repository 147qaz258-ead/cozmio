use std::path::PathBuf;

use crate::paths::{AppPaths, DailySummarySubPaths};

/// Type alias for backward compatibility with code that uses `DailyContextSummaryPaths`.
pub type DailyContextSummaryPaths = DailySummarySubPaths;

impl DailySummarySubPaths {
    pub fn from_app_paths(paths: &AppPaths) -> Self {
        paths.daily_summary.clone()
    }

    pub fn ensure_dirs(&self) -> Result<(), String> {
        std::fs::create_dir_all(&self.daily_root).map_err(|e| format!("create daily_summary root: {}", e))?;
        Ok(())
    }

    pub fn summary_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{}.summary.md", date))
    }

    pub fn packet_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{}.packet.json", date))
    }

    pub fn prompt_path(&self, date: &str) -> PathBuf {
        self.daily_root.join(format!("{}.prompt.md", date))
    }

    pub fn latest_summary(&self) -> Option<PathBuf> {
        let entries = std::fs::read_dir(&self.daily_root).ok()?;
        let mut summaries: Vec<PathBuf> = entries
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().map(|ext| ext == "md").unwrap_or(false)
            })
            .collect();
        summaries.sort();
        summaries.pop()
    }
}
