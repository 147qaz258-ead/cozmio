//! ScreenCapture adapter — first MemorySourceAdapter implementation.
//! RP-8: Reads window_events from screen_memory.db via direct SQL query
//! (facade methods don't exist for this specific query), aggregates by
//! process_name, and produces mechanical format entries.

use std::path::{Path, PathBuf};

use super::{MemorySourceAdapter, RawData};
use crate::memory_entry::MemoryEntry;

/// ScreenCapture adapter pulls window activity data from screen_memory.db.
pub struct ScreenCaptureAdapter {
    data_dir: PathBuf,
}

impl ScreenCaptureAdapter {
    pub fn new(data_dir: &Path) -> Self {
        Self {
            data_dir: data_dir.to_path_buf(),
        }
    }

    /// Query window_events from screen_memory.db since the given timestamp.
    /// Groups consecutive events by process_name to create aggregated entries.
    fn poll_window_events(
        &self,
        since_timestamp_secs: i64,
    ) -> Result<Vec<WindowEventGroup>, String> {
        let db_path = crate::utils::paths::AppPaths::new(&self.data_dir)
            .perception
            .screen
            .db_path;
        if !db_path.exists() {
            return Ok(Vec::new());
        }

        let conn = rusqlite::Connection::open(&db_path)
            .map_err(|e| format!("open screen_memory.db failed: {e}"))?;

        let since_ms = since_timestamp_secs * 1000;
        let mut stmt = conn
            .prepare(
                "SELECT process_name, window_title, timestamp_ms \
                 FROM window_events \
                 WHERE timestamp_ms > ?1 \
                 ORDER BY timestamp_ms ASC \
                 LIMIT 500",
            )
            .map_err(|e| format!("prepare window_events query failed: {e}"))?;

        let rows: Vec<(String, String, i64)> = stmt
            .query_map(rusqlite::params![since_ms], |row| {
                Ok((
                    row.get::<_, String>(0).unwrap_or_default(),
                    row.get::<_, Option<String>>(1)
                        .unwrap_or(None)
                        .unwrap_or_default(),
                    row.get::<_, i64>(2).unwrap_or(0),
                ))
            })
            .map_err(|e| format!("query window_events failed: {e}"))?
            .filter_map(|r| r.ok())
            .collect();

        // Group consecutive events by process_name
        Ok(group_by_process(rows))
    }
}

impl MemorySourceAdapter for ScreenCaptureAdapter {
    fn source_name(&self) -> &str {
        "screen_capture"
    }

    fn poll_new_entries(&self, since: Option<i64>) -> Result<Vec<MemoryEntry>, String> {
        let since_ts = since.unwrap_or(0);
        let groups = self.poll_window_events(since_ts)?;
        groups
            .into_iter()
            .map(|g| {
                let mut entry = self.format_entry(&RawData::ScreenCapture {
                    process_name: g.process_name.clone(),
                    window_titles: g.window_titles.clone(),
                    duration_secs: g.duration_secs,
                    start_timestamp: g.start_timestamp,
                })?;
                entry.timestamp = g.start_timestamp;
                Ok(entry)
            })
            .collect()
    }

    /// Format raw screen capture data into a MemoryEntry.
    ///
    /// Uses the mechanical `format_entry` helper to produce
    /// `process | title | duration` format without semantic inference.
    fn format_entry(&self, raw: &RawData) -> Result<MemoryEntry, String> {
        match raw {
            RawData::ScreenCapture {
                process_name,
                window_titles,
                duration_secs,
                start_timestamp: _, // used by poll_new_entries to set entry.timestamp
            } => {
                let content = format_entry(process_name, window_titles, *duration_secs);
                let mut entry = MemoryEntry::new(
                    "screen_capture",
                    0, // Placeholder; poll_new_entries sets actual timestamp
                    &content,
                    vec![process_name.clone(), "window_activity".to_string()],
                );
                entry.provenance = Some("screen_memory.db:window_events".to_string());
                Ok(entry)
            }
            _ => Ok(MemoryEntry::new(
                "screen_capture",
                0,
                "unsupported raw data type",
                vec![],
            )),
        }
    }

    fn is_available(&self) -> bool {
        crate::utils::paths::AppPaths::new(&self.data_dir)
            .perception
            .screen
            .db_path
            .exists()
    }
}

/// Mechanical aggregation: process_name | window titles | duration.
///
/// 元规则 2: algorithm filtering != semantic filtering.
/// - Deduplicating consecutive same titles = algorithm filtering (ok)
/// - Translating "user is doing X in Y" = semantic judgment (forbidden)
/// The model gets raw process name + titles + duration and interprets itself.
fn format_entry(process_name: &str, window_titles: &[String], duration_secs: i64) -> String {
    let duration_desc = if duration_secs >= 3600 {
        format!("{}h{}m", duration_secs / 3600, (duration_secs % 3600) / 60)
    } else if duration_secs >= 60 {
        format!("{}m", duration_secs / 60)
    } else {
        format!("{}s", duration_secs)
    };

    // Deduplicate consecutive identical titles
    let deduped_titles: Vec<&str> = window_titles.iter().fold(Vec::new(), |mut acc, t| {
        if acc.last() != Some(&t.as_str()) {
            acc.push(t.as_str());
        }
        acc
    });

    // Mechanical format: process_name | titles | duration
    format!(
        "{} | {} | {}",
        process_name,
        deduped_titles.join(" → "),
        duration_desc
    )
}

/// A group of consecutive window events for the same process.
struct WindowEventGroup {
    process_name: String,
    window_titles: Vec<String>,
    start_timestamp: i64,
    duration_secs: i64,
}

/// Group consecutive rows by process_name.
/// When the process changes, close the previous group and start a new one.
fn group_by_process(rows: Vec<(String, String, i64)>) -> Vec<WindowEventGroup> {
    if rows.is_empty() {
        return Vec::new();
    }

    let mut groups: Vec<WindowEventGroup> = Vec::new();
    let mut current_process = rows[0].0.clone();
    let mut current_titles = vec![rows[0].1.clone()];
    let mut start_ts = rows[0].2;
    let mut last_ts = rows[0].2;

    for (process, title, ts) in rows.iter().skip(1) {
        if process != &current_process {
            // Close current group
            let duration_secs = (last_ts - start_ts) / 1000;
            groups.push(WindowEventGroup {
                process_name: std::mem::take(&mut current_process),
                window_titles: std::mem::take(&mut current_titles),
                start_timestamp: start_ts / 1000, // Convert ms to secs
                duration_secs: duration_secs.max(1),
            });
            // Start new group
            current_process = process.clone();
            current_titles = vec![title.clone()];
            start_ts = *ts;
        } else {
            current_titles.push(title.clone());
        }
        last_ts = *ts;
    }

    // Close last group
    let duration_secs = (last_ts - start_ts) / 1000;
    groups.push(WindowEventGroup {
        process_name: current_process,
        window_titles: current_titles,
        start_timestamp: start_ts / 1000, // Convert ms to secs
        duration_secs: duration_secs.max(1),
    });

    groups
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_entry_mechanical_format() {
        let result = format_entry(
            "WindowsTerminal",
            &["code review - memory_plan.md".to_string()],
            1800,
        );
        assert_eq!(
            result,
            "WindowsTerminal | code review - memory_plan.md | 30m"
        );
    }

    #[test]
    fn format_entry_deduplicates_consecutive_titles() {
        let result = format_entry(
            "WindowsTerminal",
            &[
                "code review".to_string(),
                "code review".to_string(),
                "code test".to_string(),
            ],
            1800,
        );
        assert_eq!(result, "WindowsTerminal | code review → code test | 30m");
    }

    #[test]
    fn format_entry_does_not_contain_natural_language() {
        let result = format_entry("VSCode", &["main.rs".to_string()], 300);
        assert!(!result.contains("用户在"));
        assert!(!result.contains("正在"));
        assert!(!result.contains("审查"));
        assert!(!result.contains("编辑"));
    }

    #[test]
    fn format_entry_hours() {
        let result = format_entry("Browser", &["docs".to_string()], 7200);
        assert_eq!(result, "Browser | docs | 2h0m");
    }

    #[test]
    fn format_entry_seconds() {
        let result = format_entry("QuickApp", &["popup".to_string()], 5);
        assert_eq!(result, "QuickApp | popup | 5s");
    }

    #[test]
    fn group_by_process_basic() {
        let rows = vec![
            ("Code".to_string(), "main.rs".to_string(), 1000),
            ("Code".to_string(), "lib.rs".to_string(), 2000),
            ("Browser".to_string(), "google.com".to_string(), 3000),
        ];
        let groups = group_by_process(rows);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].process_name, "Code");
        assert_eq!(groups[0].window_titles.len(), 2);
        assert_eq!(groups[1].process_name, "Browser");
    }

    #[test]
    fn group_by_process_empty() {
        let groups: Vec<WindowEventGroup> = group_by_process(vec![]);
        assert!(groups.is_empty());
    }

    #[test]
    fn is_available_checks_db_exists() {
        let dir = tempfile::tempdir().unwrap();
        let adapter = ScreenCaptureAdapter::new(dir.path());
        assert!(!adapter.is_available());

        // Create the DB file
        let db_dir = dir.path().join("perception").join("screen");
        std::fs::create_dir_all(&db_dir).unwrap();
        std::fs::write(db_dir.join("screen_memory.db"), "").unwrap();
        assert!(adapter.is_available());
    }

    #[test]
    fn adapter_poll_returns_empty_when_no_db() {
        let dir = tempfile::tempdir().unwrap();
        let adapter = ScreenCaptureAdapter::new(dir.path());
        let result = adapter.poll_new_entries(None).unwrap();
        assert!(result.is_empty());
    }

    #[test]
    fn adapter_poll_reads_window_events() {
        let dir = tempfile::tempdir().unwrap();
        let sm_dir = dir.path().join("perception").join("screen");
        std::fs::create_dir_all(&sm_dir).unwrap();

        // Create screen_memory.db with window_events
        let db_path = sm_dir.join("screen_memory.db");
        let conn = rusqlite::Connection::open(&db_path).unwrap();
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS window_events (\
                 id INTEGER PRIMARY KEY,\
                 process_name TEXT NOT NULL,\
                 window_title TEXT,\
                 timestamp_ms INTEGER NOT NULL\
             );\
             INSERT INTO window_events (process_name, window_title, timestamp_ms) VALUES\
                 ('Code', 'main.rs', 1000000),\
                 ('Code', 'mod.rs', 1060000),\
                 ('Chrome', 'Gmail', 2000000);",
        )
        .unwrap();
        drop(conn);

        let adapter = ScreenCaptureAdapter::new(dir.path());
        let entries = adapter.poll_new_entries(None).unwrap();
        assert_eq!(entries.len(), 2); // Two process groups: Code and Chrome
        assert!(entries[0].content.contains("Code"));
        assert!(entries[1].content.contains("Chrome"));
        // Content is mechanical format: process | titles | duration
        assert!(entries[0].content.contains("|"));
        // Provenance is set
        assert_eq!(
            entries[0].provenance.as_deref(),
            Some("screen_memory.db:window_events")
        );
        // start_timestamp is converted from ms to secs
        assert_eq!(entries[0].timestamp, 1000); // 1000000ms / 1000
        assert_eq!(entries[1].timestamp, 2000); // 2000000ms / 1000
    }
}
