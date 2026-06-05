use std::path::{Path, PathBuf};

/// Canonical paths for the memory runtime system.
///
/// Layout under `<data_dir>/memory/`:
///   MEMORY.md             — auto-loaded memory index
///   USER.md               — user profile and preferences
///   spine.md              — legacy branch-compression summary, not default context
///   branches/             — on-demand branch memory
///   chunks/               — small chunks with source refs
///   tree_index.json       — mechanical branch/chunk index
///   skill_candidates/     — candidate skills from dream loop
///   dreams/               — daily dream narratives
///   runtime_audit.json    — topology and freshness checks
///   sleep_cursor.json     — sleep loop cursor
///   sleep_runs/           — per-run sleep records
///   packets/              — canonical packet buffers and archives
///   vector/               — vector index SQLite and model status
///   runs/                 — digestion and compaction run records
#[derive(Debug, Clone)]
pub struct MemoryRuntimePaths {
    pub memory_root: PathBuf,
    pub spine_path: PathBuf,
    pub branches_dir: PathBuf,
    pub source_branches_dir: PathBuf,
    pub topic_branches_dir: PathBuf,
    pub daily_branches_dir: PathBuf,
    pub chunks_dir: PathBuf,
    pub tree_index_path: PathBuf,
    pub skill_candidates_dir: PathBuf,
    pub dreams_dir: PathBuf,
    pub runtime_audit_path: PathBuf,
    pub sleep_cursor_path: PathBuf,
    pub sleep_runs_dir: PathBuf,
    pub packets_dir: PathBuf,
    pub packet_buffers_dir: PathBuf,
    pub packet_cursors_dir: PathBuf,
    pub packet_backlog_dir: PathBuf,
    pub packet_backlog_consumed_dir: PathBuf,
    pub packet_backlog_failed_dir: PathBuf,
    pub legacy_buffers_dir: PathBuf,
    pub digestion_jobs_dir: PathBuf,
    pub model_warmup_runs_dir: PathBuf,
    pub vector_dir: PathBuf,
    pub vector_index_path: PathBuf,
    pub vector_model_status_path: PathBuf,
    pub runs_dir: PathBuf,
    pub digestion_runs_dir: PathBuf,
    pub compaction_runs_dir: PathBuf,

    // ---- World Workspace (Plan 15) ----
    pub workspace_root: PathBuf,
    pub write_audit_dir: PathBuf,
    pub time_index_dir: PathBuf,
    pub capabilities_dir: PathBuf,
    pub roots_json_path: PathBuf,
}

impl MemoryRuntimePaths {
    pub fn from_data_dir(data_dir: &Path) -> Self {
        let memory_root = data_dir.join("memory");
        let packets_dir = memory_root.join("packets");
        let vector_dir = memory_root.join("vector");
        let runs_dir = memory_root.join("runs");
        Self {
            spine_path: memory_root.join("spine.md"),
            branches_dir: memory_root.join("branches"),
            source_branches_dir: memory_root.join("branches").join("source"),
            topic_branches_dir: memory_root.join("branches").join("topic"),
            daily_branches_dir: memory_root.join("branches").join("daily"),
            chunks_dir: memory_root.join("chunks"),
            tree_index_path: memory_root.join("tree_index.json"),
            skill_candidates_dir: memory_root.join("skill_candidates"),
            dreams_dir: memory_root.join("dreams"),
            runtime_audit_path: memory_root.join("runtime_audit.json"),
            sleep_cursor_path: memory_root.join("sleep_cursor.json"),
            sleep_runs_dir: memory_root.join("sleep_runs"),
            packet_buffers_dir: packets_dir.join("buffers"),
            packet_cursors_dir: packets_dir.join("cursors"),
            packet_backlog_dir: packets_dir.join("backlog"),
            packet_backlog_consumed_dir: packets_dir.join("backlog_consumed"),
            packet_backlog_failed_dir: packets_dir.join("backlog_failed"),
            legacy_buffers_dir: packets_dir.join("legacy_buffers"),
            digestion_jobs_dir: runs_dir.join("digestion").join("jobs"),
            model_warmup_runs_dir: runs_dir.join("model_warmup"),
            vector_index_path: vector_dir.join("index.sqlite"),
            vector_model_status_path: vector_dir.join("model_status.json"),
            digestion_runs_dir: runs_dir.join("digestion"),
            compaction_runs_dir: runs_dir.join("compaction"),
            // World Workspace (Plan 15) — compute before memory_root is moved
            workspace_root: data_dir.join("workspace"),
            write_audit_dir: memory_root.join("write_audit"),
            time_index_dir: data_dir.join("world").join("time_index"),
            capabilities_dir: data_dir.join("capabilities"),
            roots_json_path: data_dir.join("capabilities").join("roots.json"),

            packets_dir,
            vector_dir,
            runs_dir,
            memory_root,
        }
    }

    /// Create all canonical directories. Does not create files.
    pub fn ensure_dirs(&self) -> Result<(), String> {
        let dirs = [
            &self.memory_root,
            &self.branches_dir,
            &self.source_branches_dir,
            &self.topic_branches_dir,
            &self.daily_branches_dir,
            &self.chunks_dir,
            &self.skill_candidates_dir,
            &self.dreams_dir,
            &self.sleep_runs_dir,
            &self.packets_dir,
            &self.packet_buffers_dir,
            &self.packet_cursors_dir,
            &self.packet_backlog_dir,
            &self.packet_backlog_consumed_dir,
            &self.packet_backlog_failed_dir,
            &self.legacy_buffers_dir,
            &self.digestion_jobs_dir,
            &self.model_warmup_runs_dir,
            &self.vector_dir,
            &self.runs_dir,
            &self.digestion_runs_dir,
            &self.compaction_runs_dir,
            // World Workspace (Plan 15)
            &self.workspace_root,
            &self.write_audit_dir,
            &self.time_index_dir,
            &self.capabilities_dir,
        ];
        for dir in &dirs {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("create dir {} failed: {e}", dir.display()))?;
        }
        Ok(())
    }

    /// Return a branch file path for the given relative branch path.
    pub fn branch_path(&self, relative: &str) -> PathBuf {
        self.branches_dir.join(relative)
    }

    /// Return a chunk file path for the given chunk id.
    pub fn chunk_path(&self, chunk_id: &str) -> PathBuf {
        self.chunks_dir.join(format!("{chunk_id}.md"))
    }

    /// Return a dream file path for the given date string.
    pub fn dream_path(&self, date_str: &str) -> PathBuf {
        self.dreams_dir.join(format!("{date_str}.md"))
    }

    /// Return a sleep run record path.
    pub fn sleep_run_path(&self, date_str: &str, run_id: &str) -> PathBuf {
        self.sleep_runs_dir
            .join(date_str)
            .join(format!("{run_id}.json"))
    }

    /// Return a skill candidate path.
    pub fn skill_candidate_path(&self, date_slug: &str) -> PathBuf {
        self.skill_candidates_dir.join(format!("{date_slug}.md"))
    }

    /// List all branch md files under branches_dir.
    pub fn list_branch_files(&self) -> Result<Vec<PathBuf>, String> {
        let mut result = Vec::new();
        if !self.branches_dir.exists() {
            return Ok(result);
        }
        collect_md_recursive(&self.branches_dir, &mut result)?;
        result.sort();
        Ok(result)
    }

    /// List all chunk md files under chunks_dir.
    pub fn list_chunk_files(&self) -> Result<Vec<PathBuf>, String> {
        let mut result = Vec::new();
        if !self.chunks_dir.exists() {
            return Ok(result);
        }
        for entry in std::fs::read_dir(&self.chunks_dir)
            .map_err(|e| format!("read chunks dir failed: {e}"))?
        {
            let entry = entry.map_err(|e| format!("read chunk entry failed: {e}"))?;
            let path = entry.path();
            if path.extension().map(|e| e == "md").unwrap_or(false) {
                result.push(path);
            }
        }
        result.sort();
        Ok(result)
    }
}

fn collect_md_recursive(dir: &Path, result: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in
        std::fs::read_dir(dir).map_err(|e| format!("read dir {} failed: {e}", dir.display()))?
    {
        let entry = entry.map_err(|e| format!("read entry failed: {e}"))?;
        let path = entry.path();
        if path.is_dir() {
            collect_md_recursive(&path, result)?;
        } else if path.extension().map(|e| e == "md").unwrap_or(false) {
            result.push(path);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_paths_are_under_memory_root() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path();
        let paths = MemoryRuntimePaths::from_data_dir(data_dir);

        assert!(paths.spine_path.ends_with("memory/spine.md"));
        assert!(paths.branches_dir.ends_with("memory/branches"));
        assert!(paths.source_branches_dir.ends_with("memory/branches/source"));
        assert!(paths.topic_branches_dir.ends_with("memory/branches/topic"));
        assert!(paths.daily_branches_dir.ends_with("memory/branches/daily"));
        assert!(paths.chunks_dir.ends_with("memory/chunks"));
        assert!(paths.tree_index_path.ends_with("memory/tree_index.json"));
        assert!(paths
            .skill_candidates_dir
            .ends_with("memory/skill_candidates"));
        assert!(paths.dreams_dir.ends_with("memory/dreams"));
        assert!(paths
            .runtime_audit_path
            .ends_with("memory/runtime_audit.json"));
        assert!(paths
            .sleep_cursor_path
            .ends_with("memory/sleep_cursor.json"));
        assert!(paths.sleep_runs_dir.ends_with("memory/sleep_runs"));
        assert!(paths.packets_dir.ends_with("memory/packets"));
        assert!(paths.packet_buffers_dir.ends_with("memory/packets/buffers"));
        assert!(paths.packet_backlog_dir.ends_with("memory/packets/backlog"));
        assert!(paths.packet_backlog_consumed_dir.ends_with("memory/packets/backlog_consumed"));
        assert!(paths.packet_backlog_failed_dir.ends_with("memory/packets/backlog_failed"));
        assert!(paths.legacy_buffers_dir.ends_with("memory/packets/legacy_buffers"));
        assert!(paths.digestion_jobs_dir.ends_with("memory/runs/digestion/jobs"));
        assert!(paths.model_warmup_runs_dir.ends_with("memory/runs/model_warmup"));
        assert!(paths.vector_dir.ends_with("memory/vector"));
        assert!(paths.vector_index_path.ends_with("memory/vector/index.sqlite"));
        assert!(paths.vector_model_status_path.ends_with("memory/vector/model_status.json"));
        assert!(paths.runs_dir.ends_with("memory/runs"));
        assert!(paths.digestion_runs_dir.ends_with("memory/runs/digestion"));
        assert!(paths.compaction_runs_dir.ends_with("memory/runs/compaction"));
        // World Workspace (Plan 15)
        assert!(paths.workspace_root.ends_with("workspace"));
        assert!(paths.write_audit_dir.ends_with("memory/write_audit"));
        assert!(paths.time_index_dir.ends_with("world/time_index"));
        assert!(paths.capabilities_dir.ends_with("capabilities"));
        assert!(paths.roots_json_path.ends_with("capabilities/roots.json"));
    }

    #[test]
    fn ensure_dirs_creates_all() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();

        assert!(paths.memory_root.exists());
        assert!(paths.branches_dir.exists());
        assert!(paths.source_branches_dir.exists());
        assert!(paths.topic_branches_dir.exists());
        assert!(paths.daily_branches_dir.exists());
        assert!(paths.chunks_dir.exists());
        assert!(paths.skill_candidates_dir.exists());
        assert!(paths.dreams_dir.exists());
        assert!(paths.sleep_runs_dir.exists());
        assert!(paths.packets_dir.exists());
        assert!(paths.packet_buffers_dir.exists());
        assert!(paths.packet_backlog_dir.exists());
        assert!(paths.packet_backlog_consumed_dir.exists());
        assert!(paths.packet_backlog_failed_dir.exists());
        assert!(paths.legacy_buffers_dir.exists());
        assert!(paths.digestion_jobs_dir.exists());
        assert!(paths.model_warmup_runs_dir.exists());
        assert!(paths.vector_dir.exists());
        assert!(paths.runs_dir.exists());
        assert!(paths.digestion_runs_dir.exists());
        assert!(paths.compaction_runs_dir.exists());
        // World Workspace (Plan 15)
        assert!(paths.workspace_root.exists());
        assert!(paths.write_audit_dir.exists());
        assert!(paths.time_index_dir.exists());
        assert!(paths.capabilities_dir.exists());
    }

    #[test]
    fn branch_path_joins_correctly() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        let bp = paths.branch_path("projects/cozmio.md");
        assert!(bp.ends_with("memory/branches/projects/cozmio.md"));
    }

    #[test]
    fn chunk_path_uses_id() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        let cp = paths.chunk_path("abc123");
        assert!(cp.ends_with("memory/chunks/abc123.md"));
    }

    #[test]
    fn list_branch_files_returns_md_recursive() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();

        std::fs::create_dir_all(paths.branches_dir.join("projects")).unwrap();
        std::fs::write(
            paths.branches_dir.join("projects/cozmio.md"),
            "# Cozmio",
        )
        .unwrap();
        std::fs::write(paths.branches_dir.join("user.md"), "# User").unwrap();

        let files = paths.list_branch_files().unwrap();
        assert_eq!(files.len(), 2);
    }

    #[test]
    fn list_chunk_files_returns_only_md() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        paths.ensure_dirs().unwrap();

        std::fs::write(paths.chunks_dir.join("c1.md"), "chunk").unwrap();
        std::fs::write(paths.chunks_dir.join("c2.txt"), "not a chunk").unwrap();

        let files = paths.list_chunk_files().unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].ends_with("c1.md"));
    }

    #[test]
    fn list_empty_dirs_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        let paths = MemoryRuntimePaths::from_data_dir(dir.path());
        assert_eq!(paths.list_branch_files().unwrap().len(), 0);
        assert_eq!(paths.list_chunk_files().unwrap().len(), 0);
    }
}
