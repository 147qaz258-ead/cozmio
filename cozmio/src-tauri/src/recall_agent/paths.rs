use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RecallAgentPaths {
    pub traces_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl RecallAgentPaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        let root = data_dir.join("recall_agent");
        Self {
            traces_dir: root.join("traces"),
            cache_dir: root.join("cache"),
        }
    }

    pub fn default_paths() -> Self {
        let data_dir = dirs::data_local_dir()
            .unwrap_or_else(std::env::temp_dir)
            .join("cozmio");
        Self::from_data_dir(&data_dir)
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.traces_dir)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }

    pub fn session_trace_path(&self, date: &str, session_id: &str) -> PathBuf {
        self.traces_dir
            .join(date)
            .join(format!("{}.jsonl", session_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_paths_have_recall_agent_suffix() {
        let p = RecallAgentPaths::default_paths();
        assert!(p.traces_dir.ends_with("traces"));
        assert!(p.cache_dir.ends_with("cache"));
        assert!(p.traces_dir.parent().unwrap().ends_with("recall_agent"));
    }

    #[test]
    fn from_data_dir_produces_correct_paths() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = RecallAgentPaths::from_data_dir(&base);
        assert_eq!(p.traces_dir, base.join("recall_agent").join("traces"));
        assert_eq!(p.cache_dir, base.join("recall_agent").join("cache"));
    }

    #[test]
    fn ensure_dirs_creates_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let p = RecallAgentPaths::from_data_dir(tmp.path());
        p.ensure_dirs().unwrap();
        assert!(p.traces_dir.exists());
        assert!(p.cache_dir.exists());
    }

    #[test]
    fn session_trace_path_format() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = RecallAgentPaths::from_data_dir(&base);
        let path = p.session_trace_path("2026-05-21", "01HX123");
        assert!(
            path.to_string_lossy().ends_with("2026-05-21/01HX123.jsonl")
                || path
                    .to_string_lossy()
                    .ends_with("2026-05-21\\01HX123.jsonl")
        );
    }

    #[test]
    fn recall_agent_paths_is_clone() {
        let base = PathBuf::from("/tmp/test-cozmio");
        let p = RecallAgentPaths::from_data_dir(&base);
        let q = p.clone();
        assert_eq!(p.traces_dir, q.traces_dir);
        assert_eq!(p.cache_dir, q.cache_dir);
    }
}
