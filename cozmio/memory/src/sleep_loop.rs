use std::path::Path;

use serde::{Deserialize, Serialize};

/// Maximum raw delta text chars per sleep run.
pub const MAX_DELTA_CHARS: usize = 4_096;

/// Maximum source refs per sleep run.
pub const MAX_SOURCE_REFS: usize = 25;

/// Sleep cursor tracking position in world/session/trace streams.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepCursor {
    pub last_session_line: usize,
    pub last_trace_line: usize,
    pub last_run_at: Option<String>,
}

impl Default for SleepCursor {
    fn default() -> Self {
        Self {
            last_session_line: 0,
            last_trace_line: 0,
            last_run_at: None,
        }
    }
}

/// Record of a single sleep loop run.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepRunRecord {
    pub run_id: String,
    pub run_at: String,
    pub consumed_session_lines: usize,
    pub consumed_trace_lines: usize,
    pub consumed_source_refs: Vec<String>,
    pub input_chars: usize,
    pub wrote_chunk: bool,
    pub wrote_branch: bool,
    pub wrote_spine: bool,
    pub no_write_reason: Option<String>,
}

/// Load the sleep cursor from disk.
pub fn load_cursor(data_dir: &Path) -> SleepCursor {
    let cursor_path = data_dir.join("memory").join("sleep_cursor.json");
    match std::fs::read_to_string(&cursor_path) {
        Ok(data) => serde_json::from_str(&data).unwrap_or_default(),
        Err(_) => SleepCursor::default(),
    }
}

/// Save the sleep cursor to disk atomically.
pub fn save_cursor(data_dir: &Path, cursor: &SleepCursor) -> Result<(), String> {
    let cursor_path = data_dir.join("memory").join("sleep_cursor.json");
    let json = serde_json::to_string_pretty(cursor)
        .map_err(|e| format!("serialize cursor failed: {e}"))?;
    let tmp_path = cursor_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write cursor tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &cursor_path).map_err(|e| format!("rename cursor failed: {e}"))?;
    Ok(())
}

/// Save a sleep run record to disk.
pub fn save_run_record(
    data_dir: &Path,
    date_str: &str,
    record: &SleepRunRecord,
) -> Result<(), String> {
    let paths = super::paths::MemoryRuntimePaths::from_app_paths(
        &crate::utils::paths::AppPaths::new(data_dir),
    );
    let run_dir = paths.sleep_runs_dir.join(date_str);
    std::fs::create_dir_all(&run_dir).map_err(|e| format!("create sleep run dir failed: {e}"))?;

    let run_path = run_dir.join(format!("{}.json", record.run_id));
    let json = serde_json::to_string_pretty(record)
        .map_err(|e| format!("serialize sleep run failed: {e}"))?;
    let tmp_path = run_path.with_extension("json.tmp");
    std::fs::write(&tmp_path, &json).map_err(|e| format!("write sleep run tmp failed: {e}"))?;
    std::fs::rename(&tmp_path, &run_path).map_err(|e| format!("rename sleep run failed: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_cursor_starts_at_zero() {
        let cursor = SleepCursor::default();
        assert_eq!(cursor.last_session_line, 0);
        assert_eq!(cursor.last_trace_line, 0);
        assert!(cursor.last_run_at.is_none());
    }

    #[test]
    fn save_and_load_cursor_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("memory")).unwrap();

        let cursor = SleepCursor {
            last_session_line: 10,
            last_trace_line: 20,
            last_run_at: Some("2026-06-01T00:00:00Z".to_string()),
        };
        save_cursor(dir.path(), &cursor).unwrap();
        let loaded = load_cursor(dir.path());
        assert_eq!(loaded.last_session_line, 10);
        assert_eq!(loaded.last_trace_line, 20);
    }

    #[test]
    fn load_cursor_returns_default_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let cursor = load_cursor(dir.path());
        assert_eq!(cursor.last_session_line, 0);
    }

    #[test]
    fn save_run_record_creates_file() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("memory")).unwrap();

        let record = SleepRunRecord {
            run_id: "test-run-001".to_string(),
            run_at: "2026-06-01T00:00:00Z".to_string(),
            consumed_session_lines: 5,
            consumed_trace_lines: 3,
            consumed_source_refs: vec!["ref1".to_string()],
            input_chars: 1000,
            wrote_chunk: true,
            wrote_branch: false,
            wrote_spine: false,
            no_write_reason: None,
        };
        save_run_record(dir.path(), "2026-06-01", &record).unwrap();

        let run_path = dir
            .path()
            .join("memory/sleep_runs/2026-06-01/test-run-001.json");
        assert!(run_path.exists());
    }

    #[test]
    fn max_delta_chars_is_reasonable() {
        assert_eq!(MAX_DELTA_CHARS, 4096);
        assert_eq!(MAX_SOURCE_REFS, 25);
    }
}
