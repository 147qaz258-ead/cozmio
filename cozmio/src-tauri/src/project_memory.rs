//! Project Memory Store — `memory/project.md` CRUD.
//!
//! Project memory is the Cozmio equivalent of Claude Code's "Project memory"
//! (`CLAUDE.md` / `.claude/CLAUDE.md`). It holds long-term project-level
//! instructions, development principles, and user-authorized preferences.
//!
//! Design:
//! - Plain Markdown. No JSON schema. No heading parser.
//! - Write requires user confirmation (code does not auto-write).
//! - Code only handles create / read / replace / delete / path.
//! - Content interpretation belongs to the model, not code.
//!
//! Anchors:
//! - `docs/superpowers/plans/2026-06-01-stage1-06-main-loop-anchor-and-project-memory-plan.md` RP-2

use std::path::{Path, PathBuf};

/// Maximum size (bytes) for direct injection into context bundle.
/// Files larger than this are summarized as path + mtime + char count.
pub const PROJECT_MEMORY_INJECT_MAX_BYTES: usize = 8 * 1024;

/// Canonical filename for project memory.
const PROJECT_MEMORY_FILENAME: &str = "project.md";

/// Get the canonical path for `memory/project.md`.
pub fn project_memory_path(data_dir: &Path) -> PathBuf {
    data_dir.join("memory").join(PROJECT_MEMORY_FILENAME)
}

/// Validate that a path is the canonical `memory/project.md` under data_dir.
///
/// Returns `Ok(())` if valid, `Err(message)` if not.
pub fn validate_project_memory_path(path: &Path, data_dir: &Path) -> Result<(), String> {
    let canonical = project_memory_path(data_dir);

    // Normalize both paths for comparison.
    let path_normalized = normalize_path(path);
    let canonical_normalized = normalize_path(&canonical);

    if path_normalized != canonical_normalized {
        return Err(format!(
            "path must be {}, got {}",
            canonical.display(),
            path.display()
        ));
    }

    // Extension check.
    match path.extension().and_then(|e| e.to_str()) {
        Some("md") => {}
        _ => return Err(format!("file extension must be .md, got {:?}", path.extension())),
    }

    Ok(())
}

/// Read project memory content. Returns `None` if file doesn't exist.
pub fn read_project_memory(data_dir: &Path) -> Result<Option<String>, String> {
    let path = project_memory_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    std::fs::read_to_string(&path)
        .map(Some)
        .map_err(|e| format!("read project memory: {e}"))
}

/// Write (create or replace) project memory content.
///
/// The caller is responsible for obtaining user confirmation before calling
/// this function. Code does not auto-write project memory.
pub fn write_project_memory(data_dir: &Path, content: &str) -> Result<PathBuf, String> {
    let path = project_memory_path(data_dir);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("create memory dir: {e}"))?;
    }

    // Atomic write: tmp + rename.
    let tmp_path = path.with_extension("md.tmp");
    std::fs::write(&tmp_path, content)
        .map_err(|e| format!("write tmp project memory: {e}"))?;
    std::fs::rename(&tmp_path, &path)
        .map_err(|e| format!("rename project memory: {e}"))?;

    log::info!("[project_memory] wrote {} bytes to {}", content.len(), path.display());
    Ok(path)
}

/// Delete project memory file. Returns `Ok(true)` if deleted, `Ok(false)` if
/// file didn't exist.
///
/// The caller is responsible for obtaining user confirmation before calling
/// this function.
pub fn delete_project_memory(data_dir: &Path) -> Result<bool, String> {
    let path = project_memory_path(data_dir);
    if !path.exists() {
        return Ok(false);
    }
    std::fs::remove_file(&path)
        .map_err(|e| format!("delete project memory: {e}"))?;
    log::info!("[project_memory] deleted {}", path.display());
    Ok(true)
}

/// Check if project memory exists.
pub fn project_memory_exists(data_dir: &Path) -> bool {
    project_memory_path(data_dir).exists()
}

/// Get metadata about project memory: (mtime_string, char_count).
/// Returns `None` if file doesn't exist.
pub fn project_memory_meta(data_dir: &Path) -> Option<(String, usize)> {
    let path = project_memory_path(data_dir);
    if !path.exists() {
        return None;
    }
    let meta = std::fs::metadata(&path).ok()?;
    let mtime = meta.modified().ok()?;
    let dt: chrono::DateTime<chrono::Local> = mtime.into();
    let mtime_str = dt.format("%Y-%m-%d %H:%M:%S").to_string();

    let content = std::fs::read_to_string(&path).ok()?;
    let char_count = content.chars().count();

    Some((mtime_str, char_count))
}

/// Normalize a path for comparison (lowercase on Windows, strip trailing separators).
fn normalize_path(path: &Path) -> PathBuf {
    let s = path.display().to_string();
    // On Windows, normalize case and separators.
    #[cfg(windows)]
    let s = s.to_lowercase().replace('/', "\\");
    #[cfg(not(windows))]
    let s = s;
    PathBuf::from(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_memory_path_is_under_memory_dir() {
        let data_dir = Path::new("C:\\Users\\test\\AppData\\Local\\cozmio");
        let path = project_memory_path(data_dir);
        assert!(path.ends_with("memory\\project.md") || path.ends_with("memory/project.md"));
    }

    #[test]
    fn validate_accepts_canonical_path() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let path = data_dir.join("memory").join("project.md");
        assert!(validate_project_memory_path(&path, data_dir).is_ok());
    }

    #[test]
    fn validate_rejects_wrong_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let path = data_dir.join("other").join("project.md");
        assert!(validate_project_memory_path(&path, data_dir).is_err());
    }

    #[test]
    fn validate_rejects_wrong_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let path = data_dir.join("memory").join("project.txt");
        assert!(validate_project_memory_path(&path, data_dir).is_err());
    }

    #[test]
    fn validate_rejects_wrong_filename() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();
        let path = data_dir.join("memory").join("other.md");
        assert!(validate_project_memory_path(&path, data_dir).is_err());
    }

    #[test]
    fn read_returns_none_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let result = read_project_memory(tmp.path()).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn write_and_read_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let content = "# Project Principles\n\nCode only passes facts.\n";
        let path = write_project_memory(tmp.path(), content).unwrap();
        assert!(path.exists());

        let read_back = read_project_memory(tmp.path()).unwrap().unwrap();
        assert_eq!(read_back, content);
    }

    #[test]
    fn delete_removes_file() {
        let tmp = tempfile::tempdir().unwrap();
        write_project_memory(tmp.path(), "test").unwrap();
        assert!(project_memory_exists(tmp.path()));

        let deleted = delete_project_memory(tmp.path()).unwrap();
        assert!(deleted);
        assert!(!project_memory_exists(tmp.path()));
    }

    #[test]
    fn delete_returns_false_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let deleted = delete_project_memory(tmp.path()).unwrap();
        assert!(!deleted);
    }

    #[test]
    fn write_creates_parent_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        // memory/ dir doesn't exist yet
        let path = write_project_memory(tmp.path(), "content").unwrap();
        assert!(path.exists());
    }

    #[test]
    fn meta_returns_mtime_and_char_count() {
        let tmp = tempfile::tempdir().unwrap();
        write_project_memory(tmp.path(), "你好世界").unwrap();
        let (mtime, char_count) = project_memory_meta(tmp.path()).unwrap();
        assert!(!mtime.is_empty());
        assert_eq!(char_count, 4);
    }

    #[test]
    fn meta_returns_none_when_missing() {
        let tmp = tempfile::tempdir().unwrap();
        assert!(project_memory_meta(tmp.path()).is_none());
    }

    #[test]
    fn inject_max_is_eight_kb() {
        assert_eq!(PROJECT_MEMORY_INJECT_MAX_BYTES, 8 * 1024);
    }
}
