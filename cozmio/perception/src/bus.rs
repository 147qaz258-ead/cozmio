//! Bus writer — append-only jsonl with daily rotation and 10MB file size limit.
//!
//! Writes `BusRecord` entries to per-day jsonl files under `base_dir/bus/`.
//! When a file reaches 10MB it rotates to a numbered suffix
//! (`bus_YYYY-MM-DD_001.jsonl`, `_002`, …).

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use chrono::Local;
use thiserror::Error;

use crate::bus_schema::BusRecord;

/// Maximum size of a single jsonl file before rotation (10 MB).
const MAX_FILE_SIZE_BYTES: u64 = 10 * 1024 * 1024;

/// Errors produced by `BusWriter`.
#[derive(Debug, Error)]
pub enum BusError {
    #[error("I/O error: {0}")]
    IoError(#[from] std::io::Error),
    #[error("serialization error: {0}")]
    SerializeError(#[from] serde_json::Error),
    #[error("disk full — write would exceed capacity")]
    DiskFull,
}

/// Append-only jsonl writer with daily rotation and 10MB file-size cap.
///
/// File layout:
/// ```text
/// base_dir/bus/bus_2026-07-02.jsonl          # first file of the day
/// base_dir/bus/bus_2026-07-02_001.jsonl      # after first rotation
/// base_dir/bus/bus_2026-07-02_002.jsonl      # after second rotation
/// ```
pub struct BusWriter {
    base_dir: PathBuf,
    current_date: chrono::NaiveDate,
    current_file_index: u32,
}

impl BusWriter {
    /// Create a new writer that stores files under `base_dir/bus/`.
    pub fn new(base_dir: &std::path::Path) -> Self {
        let today = Local::now().date_naive();
        Self {
            base_dir: base_dir.to_path_buf(),
            current_date: today,
            current_file_index: 0,
        }
    }

    /// Append a `BusRecord` to the current day's jsonl file.
    /// Returns the 1-based line number within the current file on success.
    pub fn append(&mut self, record: &BusRecord) -> Result<u64, BusError> {
        // Day change → reset.
        let today = Local::now().date_naive();
        if today != self.current_date {
            self.current_date = today;
            self.current_file_index = 0;
        }

        // Ensure bus directory exists.
        let bus_dir = self.base_dir.join("bus");
        if !bus_dir.exists() {
            fs::create_dir_all(&bus_dir)?;
        }

        // Rotate if current file already at size limit.
        self.rotate_if_needed()?;

        let line = serde_json::to_string(record)?;
        let bytes = line.as_bytes();

        // If appending this line would exceed the limit and the file already
        // has content, rotate first. (Empty file always accepts at least one
        // line — even a single oversized line must land somewhere.)
        let file_path = self.current_file_path();
        if file_path.exists() {
            let existing = fs::metadata(&file_path).map(|m| m.len()).unwrap_or(0);
            if existing > 0 && existing + bytes.len() as u64 > MAX_FILE_SIZE_BYTES {
                self.current_file_index += 1;
                self.rotate_if_needed()?;
            }
        }

        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.current_file_path())?;
        file.write_all(bytes)?;
        file.write_all(b"\n")?;
        file.flush()?;

        let line_count = count_lines(&self.current_file_path())?;
        Ok(line_count)
    }

    /// Compute the current file path based on date and index.
    pub fn current_file_path(&self) -> PathBuf {
        let date_str = self.current_date.format("%Y-%m-%d").to_string();
        let filename = if self.current_file_index == 0 {
            format!("bus_{date_str}.jsonl")
        } else {
            format!("bus_{date_str}_{:03}.jsonl", self.current_file_index)
        };
        self.base_dir.join("bus").join(filename)
    }

    /// Check current file size and rotate (increment index) if >= 10MB.
    pub fn rotate_if_needed(&mut self) -> Result<(), BusError> {
        let path = self.current_file_path();
        if !path.exists() {
            return Ok(());
        }
        let size = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if size >= MAX_FILE_SIZE_BYTES {
            log::warn!(
                "bus file {} reached {} bytes, rotating",
                path.display(),
                size
            );
            self.current_file_index += 1;
        }
        Ok(())
    }
}

/// Count the number of non-empty lines in a file.
fn count_lines(path: &std::path::Path) -> Result<u64, BusError> {
    let content = fs::read_to_string(path)?;
    Ok(content.lines().filter(|l| !l.trim().is_empty()).count() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus_schema::*;
    use chrono::Utc;
    use tempfile::TempDir;

    fn sample_record() -> BusRecord {
        BusRecord::V1(BusRecordV1 {
            ts: Utc::now(),
            session_id: "sess_test".into(),
            perception_snapshot: PerceptionSnapshotV1 {
                uia_summary: "Desktop > Test".into(),
                focused_window: "Test Window".into(),
                switch_count_60s: 0,
                text_delta_bytes: 0,
            },
            gate_features: None,
            judgment: JudgmentV1::Hold,
            intervention_kind: InterventionKind::None,
            user_action: UserAction::Null,
            exec_result: None,
            cold_start_flag: false,
            changelog_ref: None,
        })
    }

    #[test]
    fn bus_writer_append_1000_records() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());
        let mut last_line = 0u64;
        for _ in 0..1000 {
            last_line = writer.append(&sample_record()).expect("append");
        }
        assert_eq!(last_line, 1000, "expected 1000 lines in file");

        let file_path = writer.current_file_path();
        assert!(file_path.exists(), "jsonl file should exist");
        let content = fs::read_to_string(&file_path).expect("read");
        let line_count = content.lines().filter(|l| !l.trim().is_empty()).count();
        assert_eq!(line_count, 1000);

        let file_size = fs::metadata(&file_path).expect("metadata").len();
        assert!(
            file_size <= MAX_FILE_SIZE_BYTES,
            "file size {file_size} must be <= {MAX_FILE_SIZE_BYTES}"
        );
    }

    #[test]
    fn bus_writer_jsonl_each_line_parses() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());
        for i in 0..10 {
            let mut record = sample_record();
            let BusRecord::V1(ref mut v1) = record;
            v1.session_id = format!("sess_{i}");
            writer.append(&record).expect("append");
        }
        let content = fs::read_to_string(writer.current_file_path()).expect("read");
        for (i, line) in content.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let parsed: BusRecord =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("line {i}: {e}"));
            let BusRecord::V1(v1) = parsed;
            assert_eq!(v1.session_id, format!("sess_{i}"), "mismatch on line {i}");
        }
    }

    #[test]
    fn bus_writer_rotation_on_size() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());
        for _ in 0..5 {
            writer.append(&sample_record()).expect("append");
        }
        let first_path = writer.current_file_path();
        assert!(first_path.exists());

        // Force rotation by setting index.
        writer.current_file_index = 1;
        writer
            .append(&sample_record())
            .expect("append after rotation");
        let second_path = writer.current_file_path();
        assert!(second_path.exists());
        assert_ne!(first_path, second_path);

        let content = fs::read_to_string(&second_path).expect("read second");
        let lines: Vec<&str> = content.lines().filter(|l| !l.trim().is_empty()).collect();
        assert_eq!(lines.len(), 1, "rotated file should have 1 line");
    }

    #[test]
    fn bus_writer_file_naming_convention() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());

        writer.current_file_index = 0;
        let p0 = writer.current_file_path();
        let name0 = p0.file_name().unwrap().to_str().unwrap();
        let expected0 = format!("bus_{}.jsonl", writer.current_date.format("%Y-%m-%d"));
        assert_eq!(name0, expected0, "index-0 filename mismatch");

        writer.current_file_index = 1;
        let p1 = writer.current_file_path();
        let name1 = p1.file_name().unwrap().to_str().unwrap();
        assert!(
            name1.contains("_001.jsonl"),
            "index-1 should have _001 suffix, got: {name1}"
        );

        writer.current_file_index = 9;
        let p9 = writer.current_file_path();
        let name9 = p9.file_name().unwrap().to_str().unwrap();
        assert!(
            name9.contains("_009.jsonl"),
            "index-9 should have _009 suffix, got: {name9}"
        );
    }

    #[test]
    fn bus_writer_creates_bus_subdirectory() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path().join("bus");
        assert!(!bus_dir.exists());
        let mut writer = BusWriter::new(dir.path());
        writer.append(&sample_record()).expect("append");
        assert!(
            bus_dir.exists(),
            "bus dir should be created on first append"
        );
    }

    #[test]
    fn bus_writer_append_returns_line_number() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());
        for i in 1..=5 {
            let line_no = writer.append(&sample_record()).expect("append");
            assert_eq!(line_no, i as u64, "line number should be {i}");
        }
    }

    #[test]
    fn bus_writer_rotation_preserves_old_file() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());
        for _ in 0..3 {
            writer.append(&sample_record()).expect("append");
        }
        let first_path = writer.current_file_path();
        writer.current_file_index = 1;
        for _ in 0..2 {
            writer.append(&sample_record()).expect("append");
        }
        let first_content = fs::read_to_string(&first_path).expect("read first");
        let first_lines = first_content
            .lines()
            .filter(|l| !l.trim().is_empty())
            .count();
        assert_eq!(first_lines, 3, "first file should still have 3 lines");
    }

    #[test]
    fn bus_writer_day_change_resets_index() {
        let dir = TempDir::new().expect("tempdir");
        let mut writer = BusWriter::new(dir.path());
        writer.append(&sample_record()).expect("append");
        writer.current_date = chrono::NaiveDate::from_ymd_opt(2000, 1, 1).unwrap();
        writer.current_file_index = 5;
        writer.append(&sample_record()).expect("append");
        assert_eq!(
            writer.current_file_index, 0,
            "day change should reset file index"
        );
    }

    #[test]
    fn bus_error_display_messages() {
        let io_err = BusError::IoError(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "not found",
        ));
        assert!(format!("{io_err}").contains("I/O error"));
        let ser_err =
            BusError::SerializeError(serde_json::from_str::<BusRecord>("bad").unwrap_err());
        assert!(format!("{ser_err}").contains("serialization error"));
        assert!(format!("{}", BusError::DiskFull).contains("disk full"));
    }
}
