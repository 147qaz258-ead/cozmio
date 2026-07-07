//! Write-before-change snapshots for file editing tools.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::write::content_hash;
use super::ToolError;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileHistoryEntry {
    pub original_path: String,
    pub snapshot_path: String,
    pub hash: String,
    pub timestamp: String,
    pub size: usize,
}

pub fn create_snapshot(data_dir: &Path, path: &Path) -> Result<FileHistoryEntry, ToolError> {
    let content = std::fs::read(path).map_err(|e| {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => "file_not_found",
            std::io::ErrorKind::PermissionDenied => "permission_denied",
            _ => "read_failed",
        };
        ToolError::new(
            kind,
            format!("read snapshot source {}: {e}", path.display()),
        )
    })?;

    let hash = content_hash(&content);
    let now = chrono::Utc::now();
    let date_dir = now.format("%Y-%m-%d").to_string();
    let timestamp = now.format("%Y%m%d_%H%M%S%.3f").to_string();
    let filename = path
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_else(|| std::borrow::Cow::Borrowed("file"));
    let safe_name = safe_path_segment(&filename);
    let name_hash = short_hash(path.display().to_string().as_bytes());
    let snapshot_dir = data_dir.join("file_history").join(date_dir);
    std::fs::create_dir_all(&snapshot_dir).map_err(|e| {
        ToolError::new(
            "write_failed",
            format!("create file_history dir {}: {e}", snapshot_dir.display()),
        )
    })?;

    let snapshot_path = unique_snapshot_path(&snapshot_dir, &timestamp, &name_hash, &safe_name);
    std::fs::write(&snapshot_path, &content).map_err(|e| {
        ToolError::new(
            "write_failed",
            format!("write snapshot {}: {e}", snapshot_path.display()),
        )
    })?;

    Ok(FileHistoryEntry {
        original_path: path.display().to_string(),
        snapshot_path: snapshot_path.display().to_string(),
        hash,
        timestamp,
        size: content.len(),
    })
}

fn unique_snapshot_path(
    snapshot_dir: &Path,
    timestamp: &str,
    name_hash: &str,
    safe_name: &str,
) -> PathBuf {
    let base = snapshot_dir.join(format!("{timestamp}_{name_hash}_{safe_name}.bak"));
    if !base.exists() {
        return base;
    }

    for i in 1..1000 {
        let candidate = snapshot_dir.join(format!("{timestamp}_{name_hash}_{i}_{safe_name}.bak"));
        if !candidate.exists() {
            return candidate;
        }
    }

    snapshot_dir.join(format!("{timestamp}_{name_hash}_overflow_{safe_name}.bak"))
}

fn short_hash(bytes: &[u8]) -> String {
    content_hash(bytes).chars().take(12).collect()
}

fn safe_path_segment(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "file".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_snapshot_writes_original_content() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        let source_dir = tmp.path().join("workspace");
        std::fs::create_dir_all(&source_dir).unwrap();
        let source = source_dir.join("note.md");
        std::fs::write(&source, "before\n").unwrap();

        let entry = create_snapshot(&data_dir, &source).unwrap();

        assert_eq!(entry.original_path, source.display().to_string());
        assert_eq!(entry.size, "before\n".len());
        assert_eq!(entry.hash, content_hash(b"before\n"));
        assert!(entry.snapshot_path.contains("file_history"));
        assert!(entry.snapshot_path.ends_with(".bak"));
        assert_eq!(
            std::fs::read_to_string(&entry.snapshot_path).unwrap(),
            "before\n"
        );
    }

    #[test]
    fn create_snapshot_sanitizes_file_name() {
        let tmp = tempfile::tempdir().unwrap();
        let data_dir = tmp.path().join("data");
        let source = tmp.path().join("name with space.md");
        std::fs::write(&source, "x").unwrap();

        let entry = create_snapshot(&data_dir, &source).unwrap();

        let file_name = Path::new(&entry.snapshot_path)
            .file_name()
            .unwrap()
            .to_string_lossy();
        assert!(file_name.contains("name_with_space.md"));
    }

    #[test]
    fn create_snapshot_rejects_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let err = create_snapshot(tmp.path(), &tmp.path().join("missing.md")).unwrap_err();
        assert_eq!(err.error_kind, "file_not_found");
    }
}
