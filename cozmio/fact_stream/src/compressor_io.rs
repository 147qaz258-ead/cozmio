use std::fs;
use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;

use super::schema::WindowSnapshot;
use super::storage::FactStreamStorage;

pub(crate) const AUDIT_DIR_NAME: &str = "compression_audit";

pub(super) fn write_delete_failure_audit(
    storage: &FactStreamStorage,
    date: &str,
    snapshot: &WindowSnapshot,
    png_path: &Path,
    error: String,
) -> io::Result<()> {
    let line = serde_json::json!({
        "written_at": chrono::Utc::now().to_rfc3339(),
        "date": date,
        "status": "png_delete_failed",
        "snapshot_id": snapshot.id,
        "png_path": png_path.display().to_string(),
        "error": error,
    });
    append_audit_json(storage, date, &line)
}

pub(super) fn append_audit_json(
    storage: &FactStreamStorage,
    date: &str,
    line: &serde_json::Value,
) -> io::Result<()> {
    let audit_dir = storage.base_dir().join(AUDIT_DIR_NAME);
    fs::create_dir_all(&audit_dir)?;
    let path = audit_dir.join(format!("{date}.jsonl"));
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    writeln!(file, "{}", serde_json::to_string(line)?)?;
    file.flush()?;
    Ok(())
}

pub(super) fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_path = path.with_extension("json.tmp");
    let guard = TmpGuard::new(tmp_path.clone());
    {
        let mut file = fs::File::create(&tmp_path)?;
        file.write_all(serde_json::to_string_pretty(value)?.as_bytes())?;
        file.flush()?;
    }
    fs::rename(tmp_path, path)?;
    guard.persist();
    Ok(())
}

pub(crate) struct TmpGuard {
    path: std::path::PathBuf,
    persist: bool,
}

impl TmpGuard {
    pub fn new(path: std::path::PathBuf) -> Self {
        Self {
            path,
            persist: false,
        }
    }
    pub fn persist(mut self) {
        self.persist = true;
    }
}

impl Drop for TmpGuard {
    fn drop(&mut self) {
        if !self.persist {
            let _ = fs::remove_file(&self.path);
        }
    }
}
