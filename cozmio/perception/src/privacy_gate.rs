//! Privacy gate — 90-day auto-cleanup, user export/clear.

use std::fs;
use std::path::Path;

use chrono::{NaiveDate, Utc};
use thiserror::Error;
use walkdir::WalkDir;

/// Errors produced by privacy gate operations.
#[derive(Debug, Error)]
pub enum PrivacyError {
    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),
}

/// Privacy gate for bus directory data lifecycle.
pub struct PrivacyGate;

impl PrivacyGate {
    /// Delete jsonl files older than 90 days from `bus_dir`.
    ///
    /// Returns the count of deleted files. Returns `Ok(0)` if the directory
    /// does not exist.
    pub fn cleanup_older_than_90d(bus_dir: &Path) -> Result<u64, PrivacyError> {
        if !bus_dir.exists() {
            return Ok(0);
        }
        let cutoff = Utc::now().date_naive() - chrono::Duration::days(90);
        let mut deleted: u64 = 0;
        for entry in WalkDir::new(bus_dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.extension().map_or(false, |ext| ext == "jsonl") {
                continue;
            }
            if let Some(date) = parse_date_from_filename(path) {
                if date < cutoff {
                    match fs::remove_file(path) {
                        Ok(()) => deleted += 1,
                        Err(e) => {
                            log::warn!("privacy_gate: failed to delete {}: {}", path.display(), e);
                            return Err(PrivacyError::IoError(e));
                        }
                    }
                }
            }
        }
        log::info!(
            "privacy_gate: cleanup deleted {} files older than {}",
            deleted,
            cutoff
        );
        Ok(deleted)
    }

    /// Copy all jsonl files from `bus_dir` to `dest`.
    ///
    /// Creates `dest` if it does not exist. Returns the count of copied files.
    /// Returns `Ok(0)` if `bus_dir` does not exist.
    pub fn export_all(bus_dir: &Path, dest: &Path) -> Result<u64, PrivacyError> {
        if !bus_dir.exists() {
            return Ok(0);
        }
        fs::create_dir_all(dest)?;
        let mut copied: u64 = 0;
        for entry in WalkDir::new(bus_dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.extension().map_or(false, |ext| ext == "jsonl") {
                continue;
            }
            let file_name = path.file_name().unwrap_or_default();
            let target = dest.join(file_name);
            fs::copy(path, &target)?;
            copied += 1;
        }
        log::info!(
            "privacy_gate: exported {} files to {}",
            copied,
            dest.display()
        );
        Ok(copied)
    }

    /// Delete all jsonl files from `bus_dir`.
    ///
    /// Returns the count of deleted files.
    /// Returns `Ok(0)` if the directory does not exist.
    pub fn clear_all(bus_dir: &Path) -> Result<u64, PrivacyError> {
        if !bus_dir.exists() {
            return Ok(0);
        }
        let mut deleted: u64 = 0;
        for entry in WalkDir::new(bus_dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if !path.extension().map_or(false, |ext| ext == "jsonl") {
                continue;
            }
            match fs::remove_file(path) {
                Ok(()) => deleted += 1,
                Err(e) => {
                    log::warn!("privacy_gate: failed to delete {}: {}", path.display(), e);
                    return Err(PrivacyError::IoError(e));
                }
            }
        }
        log::info!(
            "privacy_gate: cleared {} files from {}",
            deleted,
            bus_dir.display()
        );
        Ok(deleted)
    }
}

/// Extract the date from a bus filename like `bus_2026-07-02.jsonl` or `bus_2026-07-02_001.jsonl`.
fn parse_date_from_filename(path: &Path) -> Option<NaiveDate> {
    let name = path.file_name()?.to_str()?;
    let stem = name.strip_suffix(".jsonl")?;
    let after_bus = stem.strip_prefix("bus_")?;
    // after_bus is "2026-07-02" or "2026-07-02_001"
    let date_str = after_bus.split('_').next()?;
    NaiveDate::parse_from_str(date_str, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, Local};
    use std::fs;

    fn create_test_file(dir: &Path, date: NaiveDate, suffix: Option<&str>) {
        let name = match suffix {
            Some(s) => format!("bus_{}_{}.jsonl", date, s),
            None => format!("bus_{}.jsonl", date),
        };
        fs::write(dir.join(name), b"test").unwrap();
    }

    #[test]
    fn cleanup_deletes_files_older_than_90_days() {
        let tmp = tempfile::tempdir().unwrap();
        let bus_dir = tmp.path().join("bus");
        fs::create_dir_all(&bus_dir).unwrap();

        let old_date = (Local::now().date_naive() - Duration::days(100))
            .to_string()
            .parse::<NaiveDate>()
            .unwrap();
        let recent_date = (Local::now().date_naive() - Duration::days(10))
            .to_string()
            .parse::<NaiveDate>()
            .unwrap();

        create_test_file(&bus_dir, old_date, None);
        create_test_file(&bus_dir, old_date, Some("001"));
        create_test_file(&bus_dir, recent_date, None);

        let deleted = PrivacyGate::cleanup_older_than_90d(&bus_dir).unwrap();
        assert_eq!(deleted, 2);

        let remaining: Vec<_> = fs::read_dir(&bus_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        assert_eq!(remaining.len(), 1);
    }

    #[test]
    fn cleanup_older_than_90d_no_old_files_remain() {
        let tmp = tempfile::tempdir().unwrap();
        let bus_dir = tmp.path().join("bus");
        fs::create_dir_all(&bus_dir).unwrap();

        let old_date = (Local::now().date_naive() - Duration::days(100))
            .to_string()
            .parse::<NaiveDate>()
            .unwrap();
        create_test_file(&bus_dir, old_date, None);

        PrivacyGate::cleanup_older_than_90d(&bus_dir).unwrap();

        // Directory may be empty after cleanup — that's success.
        let entries: Vec<_> = fs::read_dir(&bus_dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .collect();
        for entry in entries {
            let date = parse_date_from_filename(&entry.path())
                .expect("all remaining files should have parseable dates");
            let cutoff = Utc::now().date_naive() - Duration::days(90);
            assert!(
                date >= cutoff,
                "old file survived cleanup: {:?}",
                entry.path()
            );
        }
    }

    #[test]
    fn export_copies_all_files() {
        let tmp = tempfile::tempdir().unwrap();
        let bus_dir = tmp.path().join("bus");
        fs::create_dir_all(&bus_dir).unwrap();

        let date = (Local::now().date_naive() - Duration::days(5))
            .to_string()
            .parse::<NaiveDate>()
            .unwrap();
        create_test_file(&bus_dir, date, None);
        create_test_file(&bus_dir, date, Some("001"));
        create_test_file(&bus_dir, date, Some("002"));

        let dest = tmp.path().join("export");
        let copied = PrivacyGate::export_all(&bus_dir, &dest).unwrap();
        assert_eq!(copied, 3);

        let dest_count = fs::read_dir(&dest).unwrap().count();
        assert_eq!(dest_count, 3);
    }

    #[test]
    fn clear_removes_all_files() {
        let tmp = tempfile::tempdir().unwrap();
        let bus_dir = tmp.path().join("bus");
        fs::create_dir_all(&bus_dir).unwrap();

        let date = (Local::now().date_naive() - Duration::days(5))
            .to_string()
            .parse::<NaiveDate>()
            .unwrap();
        create_test_file(&bus_dir, date, None);
        create_test_file(&bus_dir, date, Some("001"));

        let deleted = PrivacyGate::clear_all(&bus_dir).unwrap();
        assert_eq!(deleted, 2);

        let remaining = fs::read_dir(&bus_dir).unwrap().count();
        assert_eq!(remaining, 0);
    }

    #[test]
    fn nonexistent_directory_returns_zero() {
        let tmp = tempfile::tempdir().unwrap();
        let missing = tmp.path().join("does_not_exist");

        assert_eq!(PrivacyGate::cleanup_older_than_90d(&missing).unwrap(), 0);
        assert_eq!(
            PrivacyGate::export_all(&missing, &tmp.path().join("out")).unwrap(),
            0
        );
        assert_eq!(PrivacyGate::clear_all(&missing).unwrap(), 0);
    }

    #[test]
    fn parse_date_from_filename_variants() {
        let d = NaiveDate::from_ymd_opt(2026, 7, 2).unwrap();
        assert_eq!(
            parse_date_from_filename(Path::new("bus_2026-07-02.jsonl")),
            Some(d)
        );
        assert_eq!(
            parse_date_from_filename(Path::new("bus_2026-07-02_001.jsonl")),
            Some(d)
        );
        assert_eq!(parse_date_from_filename(Path::new("other.jsonl")), None);
        assert_eq!(
            parse_date_from_filename(Path::new("bus_invalid.jsonl")),
            None
        );
    }
}
