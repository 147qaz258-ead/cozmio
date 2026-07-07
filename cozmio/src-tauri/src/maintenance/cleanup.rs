//! Cleanup module for removing empty deprecated directories and orphan files.
//!
//! RP-0-4: Clean empty directories (agents/, hardware/, evaluation/) and
//! orphan files (TEMPFILE.$$$.WIN-*) from the data directory.

use std::fs;
use std::path::Path;

/// Deprecated directory names that should be cleaned up if empty.
const DEPRECATED_DIR_NAMES: &[&str] = &["agents", "hardware", "evaluation"];

/// Pattern prefix for orphan temporary files.
const ORPHAN_FILE_PREFIX: &str = "TEMPFILE.$$$.WIN-";

/// Result of a cleanup run.
#[derive(Debug, Clone, serde::Serialize)]
pub struct CleanupResult {
    /// Directories that were removed (were empty).
    pub removed_dirs: Vec<String>,
    /// Directories that were kept (were non-empty).
    pub kept_dirs: Vec<String>,
    /// Orphan files that were removed.
    pub removed_orphans: Vec<String>,
}

/// Clean up empty deprecated directories and orphan files in the data directory.
///
/// - Scans `agents/`, `hardware/`, `evaluation/` under `data_dir`.
///   If empty, removes them and reports them in `removed_dirs`.
///   If non-empty, keeps them and reports them in `kept_dirs` with a log warning.
/// - Scans for files matching `TEMPFILE.$$$.WIN-*` pattern at the top level of `data_dir`.
///   Removes them and reports them in `removed_orphans`.
/// - Records cleanup events to `errors/system/orphan_cleanup.jsonl`.
pub fn cleanup_empty_dirs(data_dir: &Path) -> Result<CleanupResult, String> {
    let mut result = CleanupResult {
        removed_dirs: Vec::new(),
        kept_dirs: Vec::new(),
        removed_orphans: Vec::new(),
    };

    // Clean deprecated directories
    for dir_name in DEPRECATED_DIR_NAMES {
        let dir_path = data_dir.join(dir_name);
        if !dir_path.exists() {
            continue;
        }
        if !dir_path.is_dir() {
            continue;
        }
        if is_dir_empty(&dir_path)? {
            fs::remove_dir(&dir_path)
                .map_err(|e| format!("failed to remove {}: {e}", dir_path.display()))?;
            result.removed_dirs.push(dir_name.to_string());
            log::info!(
                "[Cleanup] removed empty deprecated directory: {}",
                dir_path.display()
            );
        } else {
            result.kept_dirs.push(dir_name.to_string());
            log::warn!(
                "[Cleanup] deprecated directory is non-empty, keeping: {}",
                dir_path.display()
            );
        }
    }

    // Clean orphan TEMPFILE.$$$.WIN-* files
    let entries = fs::read_dir(data_dir)
        .map_err(|e| format!("failed to read data dir {}: {e}", data_dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to read dir entry: {e}"))?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let file_name = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => name,
            None => continue,
        };
        if file_name.starts_with(ORPHAN_FILE_PREFIX) {
            fs::remove_file(&path)
                .map_err(|e| format!("failed to remove orphan file {}: {e}", path.display()))?;
            result.removed_orphans.push(file_name.to_string());
            log::info!("[Cleanup] removed orphan file: {}", path.display());
        }
    }

    // Record cleanup event to orphan_cleanup.jsonl
    if !result.removed_dirs.is_empty() || !result.removed_orphans.is_empty() {
        record_cleanup_event(data_dir, &result);
    }

    Ok(result)
}

/// Check if a directory is empty (contains no entries).
fn is_dir_empty(dir: &Path) -> Result<bool, String> {
    let mut entries =
        fs::read_dir(dir).map_err(|e| format!("failed to read dir {}: {e}", dir.display()))?;
    Ok(entries.next().is_none())
}

/// Record a cleanup event to errors/system/orphan_cleanup.jsonl.
fn record_cleanup_event(data_dir: &Path, result: &CleanupResult) {
    let log_dir = data_dir.join("errors").join("system");
    if let Err(e) = fs::create_dir_all(&log_dir) {
        log::warn!(
            "[Cleanup] failed to create log dir {}: {e}",
            log_dir.display()
        );
        return;
    }

    let log_path = log_dir.join("orphan_cleanup.jsonl");
    let entry = serde_json::json!({
        "timestamp": chrono::Utc::now().to_rfc3339(),
        "removed_dirs": result.removed_dirs,
        "kept_dirs": result.kept_dirs,
        "removed_orphans": result.removed_orphans,
    });

    let line = match serde_json::to_string(&entry) {
        Ok(json) => json,
        Err(e) => {
            log::warn!("[Cleanup] failed to serialize cleanup event: {e}");
            return;
        }
    };

    if let Err(e) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
        .and_then(|mut f| {
            use std::io::Write;
            writeln!(f, "{line}")
        })
    {
        log::warn!("[Cleanup] failed to write cleanup log: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleanup_empty_dirs_only_removes_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // Create empty deprecated dirs
        fs::create_dir_all(data_dir.join("agents")).unwrap();
        fs::create_dir_all(data_dir.join("hardware")).unwrap();
        fs::create_dir_all(data_dir.join("evaluation")).unwrap();

        // Create a non-empty dir (agents with a file inside)
        let agents_dir = data_dir.join("agents");
        fs::create_dir_all(agents_dir.join("tasks")).unwrap();
        fs::write(agents_dir.join("tasks").join("test.txt"), "data").unwrap();

        let result = cleanup_empty_dirs(data_dir).unwrap();

        // hardware and evaluation were empty, should be removed
        assert!(result.removed_dirs.contains(&"hardware".to_string()));
        assert!(result.removed_dirs.contains(&"evaluation".to_string()));
        // agents was non-empty, should be kept
        assert!(result.kept_dirs.contains(&"agents".to_string()));
        assert!(!data_dir.join("hardware").exists());
        assert!(!data_dir.join("evaluation").exists());
        assert!(data_dir.join("agents").exists());
    }

    #[test]
    fn cleanup_removes_orphan_tempfiles() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // Create orphan files
        let orphan1 = data_dir.join("TEMPFILE.$$$.WIN-12345");
        let orphan2 = data_dir.join("TEMPFILE.$$$.WIN-67890");
        let normal = data_dir.join("normal_file.txt");
        fs::write(&orphan1, "temp").unwrap();
        fs::write(&orphan2, "temp").unwrap();
        fs::write(&normal, "keep").unwrap();

        let result = cleanup_empty_dirs(data_dir).unwrap();

        assert_eq!(result.removed_orphans.len(), 2);
        assert!(result
            .removed_orphans
            .contains(&"TEMPFILE.$$$.WIN-12345".to_string()));
        assert!(result
            .removed_orphans
            .contains(&"TEMPFILE.$$$.WIN-67890".to_string()));
        assert!(!orphan1.exists());
        assert!(!orphan2.exists());
        assert!(normal.exists());
    }

    #[test]
    fn cleanup_skips_nonexistent_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path();

        // Don't create any deprecated dirs
        let result = cleanup_empty_dirs(data_dir).unwrap();

        assert!(result.removed_dirs.is_empty());
        assert!(result.kept_dirs.is_empty());
        assert!(result.removed_orphans.is_empty());
    }

    #[test]
    fn is_dir_empty_correct() {
        let tmp = tempfile::tempdir().unwrap();

        let empty = tmp.path().join("empty");
        fs::create_dir_all(&empty).unwrap();
        assert!(is_dir_empty(&empty).unwrap());

        let nonempty = tmp.path().join("nonempty");
        fs::create_dir_all(&nonempty).unwrap();
        fs::write(nonempty.join("file.txt"), "data").unwrap();
        assert!(!is_dir_empty(&nonempty).unwrap());
    }
}
