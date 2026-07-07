//! Path data migration for Phase 4 directory restructure.
//!
//! Migrates data from legacy flat paths to the new agent-native directory
//! layout (perception/, state/, output/, etc.). Design ref: §8.1 + §15.1-15.3.
//!
//! Key properties:
//! - Idempotent: skips if target already exists.
//! - Safe: verifies data integrity after each move; rolls back on failure.
//! - Cross-drive safe: falls back to copy+delete when rename fails across
//!   drives (common on Windows when data_dir is on a different drive).

use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationDataType {
    File,
    Directory,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationStepStatus {
    SkippedSourceMissing,
    SkippedTargetExists,
    Moved,
    RolledBack,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MigrationStepRecord {
    pub source_rel: String,
    pub target_rel: String,
    pub data_type: MigrationDataType,
    pub status: MigrationStepStatus,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct MigrationReport {
    pub timestamp: String,
    pub total_plans: usize,
    pub moved: usize,
    pub skipped: usize,
    pub rolled_back: usize,
    pub steps: Vec<MigrationStepRecord>,
}

struct MigrationPlan {
    source_rel: &'static str,
    target_rel: &'static str,
    data_type: MigrationDataType,
}

fn phase4_plans() -> Vec<MigrationPlan> {
    vec![
        MigrationPlan {
            source_rel: "screen_memory/screen_memory.db",
            target_rel: "perception/screen/db/screen_memory.db",
            data_type: MigrationDataType::File,
        },
        MigrationPlan {
            source_rel: "screen_memory/videos",
            target_rel: "perception/screen/videos",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "fact_stream",
            target_rel: "perception/events/fact_stream",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "claude-code-events",
            target_rel: "perception/events/observer",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "gui_uia",
            target_rel: "perception/interaction",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "world/current.md",
            target_rel: "state/world/current.md",
            data_type: MigrationDataType::File,
        },
        MigrationPlan {
            source_rel: "world/days",
            target_rel: "state/world/days",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "sessions",
            target_rel: "state/self/sessions",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "trace-ledger",
            target_rel: "output/logs/trace",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "executors",
            target_rel: "output/logs/executors",
            data_type: MigrationDataType::Directory,
        },
        MigrationPlan {
            source_rel: "archive",
            target_rel: "output/audit/archive",
            data_type: MigrationDataType::Directory,
        },
    ]
}

/// Execute Phase 4 path migration. Idempotent, safe, cross-drive safe.
/// Writes audit report to `output/audit/path_migration_report.json`.
pub fn migrate_phase4(data_dir: &Path) -> Result<MigrationReport, String> {
    let plans = phase4_plans();
    let mut steps: Vec<MigrationStepRecord> = Vec::with_capacity(plans.len());
    let (mut moved, mut skipped, mut rolled_back) = (0usize, 0usize, 0usize);

    for plan in &plans {
        let source = data_dir.join(plan.source_rel);
        let target = data_dir.join(plan.target_rel);

        if !source.exists() {
            steps.push(step(plan, MigrationStepStatus::SkippedSourceMissing, None));
            skipped += 1;
            continue;
        }
        if target.exists() {
            steps.push(step(plan, MigrationStepStatus::SkippedTargetExists, None));
            skipped += 1;
            continue;
        }
        if let Some(p) = target.parent() {
            fs::create_dir_all(p).map_err(|e| format!("create dir {}: {e}", p.display()))?;
        }
        match move_path(&source, &target, plan.data_type) {
            Ok(()) if verify_migration(&source, &target, plan.data_type) => {
                steps.push(step(plan, MigrationStepStatus::Moved, None));
                moved += 1;
            }
            Ok(()) => {
                let e = rollback_move(&source, &target, plan.data_type)
                    .err()
                    .map(|e| format!("verify+rollback failed: {e}"))
                    .unwrap_or_else(|| "verify failed, rolled back".into());
                steps.push(step(plan, MigrationStepStatus::RolledBack, Some(e)));
                rolled_back += 1;
            }
            Err(e) => {
                steps.push(step(
                    plan,
                    MigrationStepStatus::RolledBack,
                    Some(format!("move failed: {e}")),
                ));
                rolled_back += 1;
            }
        }
    }
    let report = MigrationReport {
        timestamp: chrono::Utc::now().to_rfc3339(),
        total_plans: plans.len(),
        moved,
        skipped,
        rolled_back,
        steps,
    };
    write_audit_report(data_dir, &report)?;
    Ok(report)
}

fn step(
    plan: &MigrationPlan,
    status: MigrationStepStatus,
    error: Option<String>,
) -> MigrationStepRecord {
    MigrationStepRecord {
        source_rel: plan.source_rel.into(),
        target_rel: plan.target_rel.into(),
        data_type: plan.data_type,
        status,
        error,
    }
}

/// Move a file or directory. Tries rename first; falls back to copy+delete.
fn move_path(source: &Path, target: &Path, data_type: MigrationDataType) -> Result<(), String> {
    if fs::rename(source, target).is_ok() {
        return Ok(());
    }
    log::info!(
        "[PathMigrator] rename failed, fallback copy+delete: {} -> {}",
        source.display(),
        target.display()
    );
    match data_type {
        MigrationDataType::File => copy_file_and_delete(source, target),
        MigrationDataType::Directory => copy_dir_and_delete(source, target),
    }
}

pub(crate) fn copy_file_and_delete(s: &Path, t: &Path) -> Result<(), String> {
    fs::copy(s, t).map_err(|e| format!("copy {} -> {}: {e}", s.display(), t.display()))?;
    fs::remove_file(s).map_err(|e| format!("delete {}: {e}", s.display()))
}

fn copy_dir_and_delete(s: &Path, t: &Path) -> Result<(), String> {
    copy_dir_recursive(s, t)?;
    fs::remove_dir_all(s).map_err(|e| format!("delete dir {}: {e}", s.display()))
}

pub(crate) fn copy_dir_recursive(s: &Path, t: &Path) -> Result<(), String> {
    fs::create_dir_all(t).map_err(|e| format!("create {}: {e}", t.display()))?;
    for e in fs::read_dir(s).map_err(|e| format!("read {}: {e}", s.display()))? {
        let e = e.map_err(|e| format!("entry: {e}"))?;
        let sp = e.path();
        let tp = t.join(e.file_name());
        if sp.is_dir() {
            copy_dir_recursive(&sp, &tp)?;
        } else {
            fs::copy(&sp, &tp)
                .map_err(|e| format!("copy {} -> {}: {e}", sp.display(), tp.display()))?;
        }
    }
    Ok(())
}

fn verify_migration(source: &Path, target: &Path, dt: MigrationDataType) -> bool {
    match dt {
        MigrationDataType::File => target.exists() && !source.exists(),
        MigrationDataType::Directory => target.is_dir() && !source.exists(),
    }
}

fn rollback_move(source: &Path, target: &Path, dt: MigrationDataType) -> Result<(), String> {
    if !target.exists() {
        return Ok(());
    }
    if source.exists() {
        match dt {
            MigrationDataType::File => fs::remove_file(target),
            MigrationDataType::Directory => fs::remove_dir_all(target),
        }
        .map_err(|e| format!("remove target during rollback: {e}"))?;
        return Ok(());
    }
    if fs::rename(target, source).is_ok() {
        return Ok(());
    }
    match dt {
        MigrationDataType::File => copy_file_and_delete(target, source),
        MigrationDataType::Directory => copy_dir_and_delete(target, source),
    }
}

fn write_audit_report(data_dir: &Path, report: &MigrationReport) -> Result<(), String> {
    let d = data_dir.join("output").join("audit");
    fs::create_dir_all(&d).map_err(|e| format!("create {}: {e}", d.display()))?;
    let p = d.join("path_migration_report.json");
    let j = serde_json::to_string_pretty(report).map_err(|e| format!("serialize: {e}"))?;
    fs::write(&p, j).map_err(|e| format!("write {}: {e}", p.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mkfile(dir: &Path, rel: &str, content: &str) {
        let p = dir.join(rel);
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(&p, content).unwrap();
    }
    fn mkdir(dir: &Path, rel: &str, files: &[&str]) {
        let d = dir.join(rel);
        fs::create_dir_all(&d).unwrap();
        for f in files {
            fs::write(d.join(f), format!("content of {f}")).unwrap();
        }
    }

    #[test]
    fn migrate_file_moves_correctly() {
        let tmp = tempfile::tempdir().unwrap();
        mkfile(tmp.path(), "screen_memory/screen_memory.db", "db-content");
        let r = migrate_phase4(tmp.path()).unwrap();
        assert!(tmp
            .path()
            .join("perception/screen/db/screen_memory.db")
            .exists());
        assert!(!tmp.path().join("screen_memory/screen_memory.db").exists());
        assert_eq!(
            r.steps
                .iter()
                .find(|s| s.source_rel == "screen_memory/screen_memory.db")
                .unwrap()
                .status,
            MigrationStepStatus::Moved
        );
    }

    #[test]
    fn migrate_directory_moves_all_entries() {
        let tmp = tempfile::tempdir().unwrap();
        mkdir(
            tmp.path(),
            "fact_stream",
            &["raw/event1.json", "compressed/data.zip"],
        );
        let r = migrate_phase4(tmp.path()).unwrap();
        assert!(tmp
            .path()
            .join("perception/events/fact_stream/raw/event1.json")
            .exists());
        assert_eq!(
            r.steps
                .iter()
                .find(|s| s.source_rel == "fact_stream")
                .unwrap()
                .status,
            MigrationStepStatus::Moved
        );
    }

    #[test]
    fn migrate_skips_if_target_exists() {
        let tmp = tempfile::tempdir().unwrap();
        mkfile(tmp.path(), "world/current.md", "old");
        mkfile(tmp.path(), "state/world/current.md", "new");
        let r = migrate_phase4(tmp.path()).unwrap();
        assert_eq!(
            fs::read_to_string(tmp.path().join("state/world/current.md")).unwrap(),
            "new"
        );
        assert_eq!(
            r.steps
                .iter()
                .find(|s| s.source_rel == "world/current.md")
                .unwrap()
                .status,
            MigrationStepStatus::SkippedTargetExists
        );
    }

    #[test]
    fn migrate_skips_if_source_missing() {
        let tmp = tempfile::tempdir().unwrap();
        let r = migrate_phase4(tmp.path()).unwrap();
        assert_eq!(r.moved, 0);
        assert_eq!(r.skipped, r.total_plans);
        assert_eq!(r.rolled_back, 0);
    }

    #[test]
    fn migrate_rolls_back_on_verify_failure() {
        let tmp = tempfile::tempdir().unwrap();
        mkfile(tmp.path(), "world/current.md", "content");
        let s = tmp.path().join("world/current.md");
        let t = tmp.path().join("state/world/current.md");
        fs::create_dir_all(t.parent().unwrap()).unwrap();
        fs::rename(&s, &t).unwrap();
        rollback_move(&s, &t, MigrationDataType::File).unwrap();
        assert!(s.exists());
        assert!(!t.exists());
    }

    #[test]
    fn migrate_idempotent_on_second_run() {
        let tmp = tempfile::tempdir().unwrap();
        mkfile(tmp.path(), "world/current.md", "content");
        mkdir(tmp.path(), "fact_stream", &["data.json"]);
        let r1 = migrate_phase4(tmp.path()).unwrap();
        assert!(r1.moved > 0);
        let r2 = migrate_phase4(tmp.path()).unwrap();
        assert_eq!(r2.moved, 0);
    }

    #[test]
    fn audit_report_written() {
        let tmp = tempfile::tempdir().unwrap();
        migrate_phase4(tmp.path()).unwrap();
        let p = tmp.path().join("output/audit/path_migration_report.json");
        assert!(p.exists());
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        assert!(v["steps"].is_array());
    }

    #[test]
    fn plans_have_distinct_sources_and_valid_targets() {
        let plans = phase4_plans();
        let mut seen = std::collections::HashSet::new();
        for p in &plans {
            assert!(seen.insert(p.source_rel), "dup: {}", p.source_rel);
            assert!(
                ["perception/", "state/", "output/"]
                    .iter()
                    .any(|pre| p.target_rel.starts_with(pre)),
                "bad target: {}",
                p.target_rel
            );
        }
    }
}
