//! Old directory deletion with 7-day rollback window (RP-4-4).
//!
//! After `migrate_phase4` moves data to new paths, `delete_old_paths` renames
//! leftover old directories to `.migrating/<name>.<timestamp>` for a 7-day
//! rollback window. On each startup, `cleanup_expired_migrations` removes
//! entries older than 7 days.

use std::fs;
use std::path::Path;

use super::path_migrator::{copy_dir_recursive, copy_file_and_delete};

/// Old directories that should be removed after migration.
/// Each entry maps `(old_dir_name, new_target_rel)` — the new path that must
/// exist and have data before the old directory is safe to remove.
const OLD_DIRECTORIES: &[(&str, &str)] = &[
    ("screen_memory", "perception/screen"),
    ("world", "state/world"),
    ("fact_stream", "perception/events/fact_stream"),
    ("recall_agent", "state/self"),
    ("trace-ledger", "output/logs/trace"),
    ("gui_uia", "perception/interaction"),
    ("executors", "output/logs/executors"),
    ("claude-code-events", "perception/events/observer"),
    ("archive", "output/audit/archive"),
];

/// How long a `.migrating/` entry is kept before automatic cleanup.
const ROLLBACK_DAYS: i64 = 7;

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeletionStepStatus {
    /// Old dir did not exist — nothing to do.
    SkippedMissing,
    /// New target does not exist or is empty — keeping old dir for safety.
    SkippedNewPathEmpty,
    /// Old dir renamed to `.migrating/<name>.<timestamp>`.
    Renamed,
    /// Rename failed.
    Failed(String),
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeletionStepRecord {
    pub old_dir: String,
    pub new_target_rel: String,
    pub status: DeletionStepStatus,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DeletionReport {
    pub timestamp: String,
    pub renamed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub steps: Vec<DeletionStepRecord>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CleanupRecord {
    pub name: String,
    pub age_days: f64,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct CleanupReport {
    pub timestamp: String,
    pub removed: Vec<CleanupRecord>,
}

/// Rename leftover old directories to `.migrating/<name>.<timestamp>` for a
/// 7-day rollback window. Only renames if the corresponding new path exists
/// and contains data. Writes audit to `output/audit/path_deletion_report.json`.
pub fn delete_old_paths(data_dir: &Path) -> Result<DeletionReport, String> {
    let mut steps: Vec<DeletionStepRecord> = Vec::with_capacity(OLD_DIRECTORIES.len());
    let (mut renamed, mut skipped, mut failed) = (0usize, 0usize, 0usize);

    let migrating_dir = data_dir.join(".migrating");
    if !migrating_dir.exists() {
        fs::create_dir_all(&migrating_dir)
            .map_err(|e| format!("create {}: {e}", migrating_dir.display()))?;
    }

    for &(old_name, new_target_rel) in OLD_DIRECTORIES {
        let old_path = data_dir.join(old_name);

        if !old_path.exists() {
            steps.push(DeletionStepRecord {
                old_dir: old_name.into(),
                new_target_rel: new_target_rel.into(),
                status: DeletionStepStatus::SkippedMissing,
            });
            skipped += 1;
            continue;
        }

        let new_path = data_dir.join(new_target_rel);
        if !new_path.exists() || !dir_has_data(&new_path) {
            steps.push(DeletionStepRecord {
                old_dir: old_name.into(),
                new_target_rel: new_target_rel.into(),
                status: DeletionStepStatus::SkippedNewPathEmpty,
            });
            skipped += 1;
            continue;
        }

        let ts = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
        let dest = migrating_dir.join(format!("{}.{}", old_name, ts));

        // If a previous .migrating entry with the same prefix exists, append
        // a numeric suffix to avoid collision.
        let dest = if dest.exists() {
            let mut i = 1u32;
            loop {
                let candidate = migrating_dir.join(format!("{}.{}.{}", old_name, ts, i));
                if !candidate.exists() {
                    break candidate;
                }
                i += 1;
            }
        } else {
            dest
        };

        match rename_with_fallback(&old_path, &dest) {
            Ok(()) => {
                log::info!(
                    "[PathMigrator] renamed old dir {} -> {}",
                    old_name,
                    dest.file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default()
                );
                steps.push(DeletionStepRecord {
                    old_dir: old_name.into(),
                    new_target_rel: new_target_rel.into(),
                    status: DeletionStepStatus::Renamed,
                });
                renamed += 1;
            }
            Err(e) => {
                log::warn!("[PathMigrator] failed to rename old dir {}: {e}", old_name);
                steps.push(DeletionStepRecord {
                    old_dir: old_name.into(),
                    new_target_rel: new_target_rel.into(),
                    status: DeletionStepStatus::Failed(e.clone()),
                });
                failed += 1;
            }
        }
    }

    let report = DeletionReport {
        timestamp: chrono::Utc::now().to_rfc3339(),
        renamed,
        skipped,
        failed,
        steps,
    };
    write_deletion_audit(data_dir, &report)?;
    Ok(report)
}

/// Remove `.migrating/` entries older than `ROLLBACK_DAYS`. Returns a report
/// of what was cleaned up.
pub fn cleanup_expired_migrations(data_dir: &Path) -> Result<CleanupReport, String> {
    let migrating_dir = data_dir.join(".migrating");
    if !migrating_dir.exists() {
        return Ok(CleanupReport {
            timestamp: chrono::Utc::now().to_rfc3339(),
            removed: Vec::new(),
        });
    }

    let now = chrono::Utc::now();
    let mut removed: Vec<CleanupRecord> = Vec::new();

    let entries = fs::read_dir(&migrating_dir)
        .map_err(|e| format!("read {}: {e}", migrating_dir.display()))?;

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                log::warn!("[PathMigrator] skipping unreadable .migrating entry: {e}");
                continue;
            }
        };
        let path = entry.path();

        let metadata = match fs::metadata(&path) {
            Ok(m) => m,
            Err(e) => {
                log::warn!("[PathMigrator] cannot stat {}: {e}", path.display());
                continue;
            }
        };

        let modified = match metadata.modified() {
            Ok(t) => t,
            Err(e) => {
                log::warn!("[PathMigrator] cannot read mtime {}: {e}", path.display());
                continue;
            }
        };

        let modified_dt: chrono::DateTime<chrono::Utc> = modified.into();
        let age = now.signed_duration_since(modified_dt);
        let age_days = age.num_seconds() as f64 / 86400.0;

        if age.num_days() >= ROLLBACK_DAYS {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();

            if path.is_dir() {
                if let Err(e) = fs::remove_dir_all(&path) {
                    log::warn!("[PathMigrator] failed to remove {}: {e}", path.display());
                    continue;
                }
            } else {
                if let Err(e) = fs::remove_file(&path) {
                    log::warn!("[PathMigrator] failed to remove {}: {e}", path.display());
                    continue;
                }
            }

            log::info!(
                "[PathMigrator] expired .migrating entry removed: {} (age={:.1}d)",
                name,
                age_days
            );
            removed.push(CleanupRecord { name, age_days });
        }
    }

    // Remove .migrating/ itself if empty.
    if migrating_dir
        .read_dir()
        .map_or(true, |mut d| d.next().is_none())
    {
        let _ = fs::remove_dir(&migrating_dir);
    }

    Ok(CleanupReport {
        timestamp: chrono::Utc::now().to_rfc3339(),
        removed,
    })
}

/// Returns true if `dir` is a directory that contains at least one entry.
fn dir_has_data(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    fs::read_dir(dir).map_or(false, |mut d| d.next().is_some())
}

/// Rename with copy+delete fallback for cross-drive moves.
fn rename_with_fallback(source: &Path, target: &Path) -> Result<(), String> {
    if fs::rename(source, target).is_ok() {
        return Ok(());
    }
    log::info!(
        "[PathMigrator] rename failed, fallback copy+delete: {} -> {}",
        source.display(),
        target.display()
    );
    if source.is_dir() {
        copy_dir_recursive(source, target)?;
        fs::remove_dir_all(source).map_err(|e| format!("delete {}: {e}", source.display()))
    } else {
        copy_file_and_delete(source, target)
    }
}

fn write_deletion_audit(data_dir: &Path, report: &DeletionReport) -> Result<(), String> {
    let d = data_dir.join("output").join("audit");
    fs::create_dir_all(&d).map_err(|e| format!("create {}: {e}", d.display()))?;
    let p = d.join("path_deletion_report.json");
    let j = serde_json::to_string_pretty(report).map_err(|e| format!("serialize: {e}"))?;
    fs::write(&p, j).map_err(|e| format!("write {}: {e}", p.display()))
}

#[cfg(test)]
mod tests;
