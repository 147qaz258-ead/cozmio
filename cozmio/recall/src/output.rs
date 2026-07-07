//! Task output file 鈥?writes long subagent output to a file.
//!
//! Layout (deprecated, kept for backward compatibility):
//! ```text
//! agents/tasks/<task-id>.output.md
//! ```
//!
//! The output file is a plain Markdown file containing the subagent's
//! final result. The parent agent receives the file path and a short
//! excerpt. The UI can tail the file or open it in full.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-05-31-stage1-03-subagent-task-runtime-plan.md` RP-3
//! - `docs/superpowers/specs/2026-05-31-stage1-context-compression-and-world-agent-design.md` 搂4.3

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

/// Paths for subagent task output and transcripts.
/// Deprecated: agents/tasks and agents/subagents are no longer actively created.
#[derive(Debug, Clone)]
pub struct TaskOutputPaths {
    pub tasks_root: PathBuf,
    pub subagents_root: PathBuf,
}

impl TaskOutputPaths {
    pub fn from_data_dir(data_dir: impl AsRef<Path>) -> Self {
        let base = data_dir.as_ref();
        Self {
            tasks_root: base.join("agents").join("tasks"),
            subagents_root: base.join("agents").join("subagents"),
        }
    }

    pub fn ensure_dir(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.tasks_root)
    }

    pub fn output_path(&self, task_id: &str) -> PathBuf {
        self.tasks_root.join(format!("{task_id}.output.md"))
    }

    pub fn parent_dir(&self, parent_session_id: &str) -> PathBuf {
        self.subagents_root.join(parent_session_id)
    }

    pub fn ensure_parent_dir(&self, parent_session_id: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(self.parent_dir(parent_session_id))
    }

    pub fn transcript_path(&self, parent_session_id: &str, agent_id: &str) -> PathBuf {
        self.parent_dir(parent_session_id)
            .join(format!("agent-{agent_id}.jsonl"))
    }
}

/// Write a task output file. Creates the directory if needed.
///
/// The output is a plain Markdown file with frontmatter containing
/// mechanical metadata (task id, agent id, timestamp, steps used).
pub fn write_output(
    paths: &TaskOutputPaths,
    task_id: &str,
    agent_id: &str,
    steps_used: u32,
    final_text: &str,
) -> std::io::Result<PathBuf> {
    paths.ensure_dir()?;

    let path = paths.output_path(task_id);
    let ts = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);

    let mut content = String::new();
    content.push_str("---\n");
    content.push_str(&format!("task_id: {}\n", task_id));
    content.push_str(&format!("agent_id: {}\n", agent_id));
    content.push_str(&format!("created_at: {}\n", ts));
    content.push_str(&format!("steps_used: {}\n", steps_used));
    content.push_str("---\n\n");
    content.push_str(final_text);

    // Atomic write: .tmp + rename
    let tmp = path.with_extension("output.md.tmp");
    {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.flush()?;
    }
    fs::rename(&tmp, &path)?;

    Ok(path)
}

/// Read back a task output file.
pub fn read_output(paths: &TaskOutputPaths, task_id: &str) -> std::io::Result<String> {
    let path = paths.output_path(task_id);
    fs::read_to_string(&path)
}

/// Check if a task output file exists.
pub fn output_exists(paths: &TaskOutputPaths, task_id: &str) -> bool {
    paths.output_path(task_id).exists()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_paths() -> (tempfile::TempDir, TaskOutputPaths) {
        let tmp = tempfile::tempdir().unwrap();
        let paths = TaskOutputPaths::from_data_dir(tmp.path());
        (tmp, paths)
    }

    #[test]
    fn write_creates_output_file() {
        let (_tmp, paths) = make_paths();
        let path = write_output(&paths, "task-001", "agent-001", 3, "final result text").unwrap();
        assert!(path.exists());
        let content = std::fs::read_to_string(&path).unwrap();
        assert!(content.contains("task_id: task-001"));
        assert!(content.contains("agent_id: agent-001"));
        assert!(content.contains("steps_used: 3"));
        assert!(content.contains("final result text"));
    }

    #[test]
    fn write_has_frontmatter() {
        let (_tmp, paths) = make_paths();
        write_output(&paths, "t1", "a1", 1, "text").unwrap();
        let content = read_output(&paths, "t1").unwrap();
        assert!(content.starts_with("---\n"));
        assert!(content.contains("---\n\n"));
    }

    #[test]
    fn read_output_roundtrip() {
        let (_tmp, paths) = make_paths();
        let original = "杩欐槸涓€娈典腑鏂囩粨鏋淺n鍖呭惈澶氳\n鍜岀壒娈婂瓧绗︼細鉁撯湕";
        write_output(&paths, "t2", "a2", 5, original).unwrap();
        let read_back = read_output(&paths, "t2").unwrap();
        assert!(read_back.contains(original));
    }

    #[test]
    fn output_exists_false_for_missing() {
        let (_tmp, paths) = make_paths();
        assert!(!output_exists(&paths, "missing"));
    }

    #[test]
    fn output_exists_true_after_write() {
        let (_tmp, paths) = make_paths();
        write_output(&paths, "t3", "a3", 1, "x").unwrap();
        assert!(output_exists(&paths, "t3"));
    }

    #[test]
    fn tasks_dir_created_automatically() {
        let tmp = tempfile::tempdir().unwrap();
        let paths = TaskOutputPaths::from_data_dir(tmp.path());
        assert!(!paths.tasks_root.exists());
        write_output(&paths, "t4", "a4", 1, "y").unwrap();
        assert!(paths.tasks_root.exists());
    }

    #[test]
    fn overwrite_on_second_write() {
        let (_tmp, paths) = make_paths();
        write_output(&paths, "t5", "a5", 1, "first").unwrap();
        write_output(&paths, "t5", "a5", 2, "second").unwrap();
        let content = read_output(&paths, "t5").unwrap();
        assert!(content.contains("second"));
        assert!(!content.contains("first"));
    }
}
