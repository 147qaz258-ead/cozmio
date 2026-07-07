//! Weekly review induction — generates cold-start context from recent activity patterns.
//!
//! Pulls reject and missed-intervention records from the perception bus,
//! clusters them by focused window, and produces structured output for
//! human diagnosis.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use chrono::{Datelike, Duration, NaiveDate, Utc};
use cozmio_perception::bus_schema::{BusRecord, BusRecordV1, JudgmentV1, UserAction};

// ---------------------------------------------------------------------------
// WeeklyReview — top-level result struct
// ---------------------------------------------------------------------------

/// Result of a weekly review pull.
#[derive(Debug, Clone)]
pub struct WeeklyReview {
    /// Reject records grouped by focused window.
    pub reject_by_window: BTreeMap<String, Vec<BusRecordV1>>,
    /// Missed-intervention records grouped by focused window.
    pub missed_by_window: BTreeMap<String, Vec<BusRecordV1>>,
    /// Whether the week had zero reject records.
    pub no_rejects: bool,
    /// Whether the week had zero missed-intervention records.
    pub no_missed: bool,
}

impl WeeklyReview {
    /// Total count of reject records across all windows.
    pub fn total_rejects(&self) -> usize {
        self.reject_by_window.values().map(|v| v.len()).sum()
    }

    /// Total count of missed-intervention records across all windows.
    pub fn total_missed(&self) -> usize {
        self.missed_by_window.values().map(|v| v.len()).sum()
    }
}

// ---------------------------------------------------------------------------
// Date range calculation
// ---------------------------------------------------------------------------

/// Calculate the Monday..=Sunday date range for the given week offset.
///
/// `week_offset = 0` means the current week (Monday of this week through Sunday).
/// `week_offset = 1` means last week, etc.
fn week_range(week_offset: u32) -> (NaiveDate, NaiveDate) {
    let today = Utc::now().date_naive();
    let weekday = today.weekday().num_days_from_monday();
    let this_monday = today - Duration::days(weekday as i64);
    let target_monday = this_monday - Duration::weeks(week_offset as i64);
    let target_sunday = target_monday + Duration::days(6);
    (target_monday, target_sunday)
}

// ---------------------------------------------------------------------------
// Core pull functions
// ---------------------------------------------------------------------------

/// Pull all records from the bus directory where `user_action = Reject`
/// within the specified week.
///
/// # Arguments
/// * `bus_dir` - Path to the directory containing JSONL bus files.
/// * `week_offset` - 0 = current week, 1 = last week, etc.
///
/// # Returns
/// Vector of matching `BusRecordV1` entries. Empty if no rejects found
/// (logs "本周无 reject" via `log::info!`).
pub fn pull_reject_records(bus_dir: &Path, week_offset: u32) -> Vec<BusRecordV1> {
    let (start, end) = week_range(week_offset);
    let all = read_bus_records(bus_dir, start, end);
    let rejects: Vec<BusRecordV1> = all
        .into_iter()
        .filter(|r| r.user_action == UserAction::Reject)
        .collect();

    if rejects.is_empty() {
        log::info!("本周无 reject ({} ~ {})", start, end);
    }

    rejects
}

/// Pull all records from the bus directory where the system held
/// (`judgment = Hold`) but the user skipped (`user_action = Skip`),
/// indicating a missed intervention — the system should have intervened
/// but didn't.
///
/// # Arguments
/// * `bus_dir` - Path to the directory containing JSONL bus files.
/// * `week_offset` - 0 = current week, 1 = last week, etc.
///
/// # Returns
/// Vector of matching `BusRecordV1` entries. Empty if none found
/// (logs "本周无漏判" via `log::info!`).
pub fn pull_missed_intervention_records(bus_dir: &Path, week_offset: u32) -> Vec<BusRecordV1> {
    let (start, end) = week_range(week_offset);
    let all = read_bus_records(bus_dir, start, end);
    let missed: Vec<BusRecordV1> = all
        .into_iter()
        .filter(|r| r.judgment == JudgmentV1::Hold && r.user_action == UserAction::Skip)
        .collect();

    if missed.is_empty() {
        log::info!("本周无漏判 ({} ~ {})", start, end);
    }

    missed
}

/// Run a full weekly review: pull both reject and missed-intervention
/// records, cluster each by `focused_window`.
///
/// # Arguments
/// * `bus_dir` - Path to the directory containing JSONL bus files.
/// * `week_offset` - 0 = current week, 1 = last week, etc.
pub fn run_weekly_review(bus_dir: &Path, week_offset: u32) -> WeeklyReview {
    let rejects = pull_reject_records(bus_dir, week_offset);
    let missed = pull_missed_intervention_records(bus_dir, week_offset);

    let reject_by_window = cluster_by_window(&rejects);
    let missed_by_window = cluster_by_window(&missed);

    WeeklyReview {
        no_rejects: rejects.is_empty(),
        no_missed: missed.is_empty(),
        reject_by_window,
        missed_by_window,
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// Read all JSONL bus files in the directory, parse each line as a
/// `BusRecord`, extract V1 records that fall within the date range,
/// and return them.
fn read_bus_records(bus_dir: &Path, start: NaiveDate, end: NaiveDate) -> Vec<BusRecordV1> {
    let mut records = Vec::new();

    let dir_entries = match fs::read_dir(bus_dir) {
        Ok(entries) => entries,
        Err(_) => return records,
    };

    for entry in dir_entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }

        let content = match fs::read_to_string(&path) {
            Ok(c) => c,
            Err(_) => continue,
        };

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }

            let bus_record: BusRecord = match serde_json::from_str(trimmed) {
                Ok(r) => r,
                Err(_) => continue,
            };

            let BusRecord::V1(v1) = bus_record;

            let record_date = v1.ts.date_naive();
            if record_date >= start && record_date <= end {
                records.push(v1);
            }
        }
    }

    records
}

/// Group records by their `perception_snapshot.focused_window`.
fn cluster_by_window(records: &[BusRecordV1]) -> BTreeMap<String, Vec<BusRecordV1>> {
    let mut map: BTreeMap<String, Vec<BusRecordV1>> = BTreeMap::new();
    for record in records {
        let window = record.perception_snapshot.focused_window.clone();
        map.entry(window).or_default().push(record.clone());
    }
    map
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use cozmio_perception::bus_schema::{
        BusRecord, BusRecordV1, InterventionKind, JudgmentV1, PerceptionSnapshotV1, UserAction,
    };
    use std::fs;
    use tempfile::TempDir;

    fn make_record(
        ts: &str,
        focused_window: &str,
        judgment: JudgmentV1,
        user_action: UserAction,
    ) -> BusRecordV1 {
        BusRecordV1 {
            ts: Utc
                .from_utc_datetime(&ts.parse::<chrono::NaiveDateTime>().expect("valid datetime")),
            session_id: "sess_test".to_string(),
            perception_snapshot: PerceptionSnapshotV1 {
                uia_summary: "Test".to_string(),
                focused_window: focused_window.to_string(),
                switch_count_60s: 0,
                text_delta_bytes: 0,
            },
            gate_features: None,
            judgment,
            intervention_kind: InterventionKind::None,
            user_action,
            exec_result: None,
            cold_start_flag: false,
            changelog_ref: None,
        }
    }

    fn write_jsonl(dir: &Path, filename: &str, records: &[BusRecordV1]) {
        let path = dir.join(filename);
        let mut content = String::new();
        for r in records {
            let wrapped = BusRecord::V1(r.clone());
            let line = serde_json::to_string(&wrapped).expect("serialize");
            content.push_str(&line);
            content.push('\n');
        }
        fs::write(path, content).expect("write jsonl");
    }

    #[test]
    fn weekly_review_with_rejects() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        // Use dates in the current week
        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);
        let wed = this_monday + Duration::days(2);

        let ts_wed = format!("{}T10:00:00", wed);

        let records = vec![
            make_record(
                &ts_wed,
                "Gmail - Inbox",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
            make_record(
                &ts_wed,
                "Gmail - Inbox",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
            make_record(
                &ts_wed,
                "VSCode - main.rs",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
            make_record(
                &ts_wed,
                "Slack - General",
                JudgmentV1::Intervene,
                UserAction::Accept,
            ),
        ];

        write_jsonl(bus_dir, "bus_2026-07.jsonl", &records);

        let review = run_weekly_review(bus_dir, 0);

        assert!(!review.no_rejects, "should have rejects");
        assert_eq!(review.total_rejects(), 3);
        assert!(review.reject_by_window.contains_key("Gmail - Inbox"));
        assert!(review.reject_by_window.contains_key("VSCode - main.rs"));
        assert_eq!(review.reject_by_window["Gmail - Inbox"].len(), 2);
        assert_eq!(review.reject_by_window["VSCode - main.rs"].len(), 1);
    }

    #[test]
    fn weekly_review_no_rejects() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);
        let wed = this_monday + Duration::days(2);
        let ts_wed = format!("{}T10:00:00", wed);

        let records = vec![
            make_record(&ts_wed, "Gmail", JudgmentV1::Intervene, UserAction::Accept),
            make_record(&ts_wed, "Slack", JudgmentV1::Hold, UserAction::Null),
        ];

        write_jsonl(bus_dir, "bus_2026-07.jsonl", &records);

        let review = run_weekly_review(bus_dir, 0);

        assert!(review.no_rejects, "should have no rejects");
        assert_eq!(review.total_rejects(), 0);
    }

    #[test]
    fn weekly_review_missed_interventions() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);
        let thu = this_monday + Duration::days(3);
        let ts_thu = format!("{}T14:00:00", thu);

        let records = vec![
            // Missed: Hold + Skip = system should have intervened but didn't
            make_record(&ts_thu, "Gmail - Inbox", JudgmentV1::Hold, UserAction::Skip),
            make_record(&ts_thu, "VSCode", JudgmentV1::Hold, UserAction::Skip),
            // Not missed: Hold + Null is normal
            make_record(&ts_thu, "Slack", JudgmentV1::Hold, UserAction::Null),
            // Not missed: Intervene + Accept is normal
            make_record(&ts_thu, "Slack", JudgmentV1::Intervene, UserAction::Accept),
        ];

        write_jsonl(bus_dir, "bus_2026-07.jsonl", &records);

        let review = run_weekly_review(bus_dir, 0);

        assert!(!review.no_missed, "should have missed interventions");
        assert_eq!(review.total_missed(), 2);
        assert!(review.missed_by_window.contains_key("Gmail - Inbox"));
        assert!(review.missed_by_window.contains_key("VSCode"));
    }

    #[test]
    fn weekly_review_no_missed() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);
        let fri = this_monday + Duration::days(4);
        let ts_fri = format!("{}T09:00:00", fri);

        let records = vec![make_record(
            &ts_fri,
            "Gmail",
            JudgmentV1::Intervene,
            UserAction::Accept,
        )];

        write_jsonl(bus_dir, "bus_2026-07.jsonl", &records);

        let review = run_weekly_review(bus_dir, 0);

        assert!(review.no_missed, "should have no missed interventions");
        assert_eq!(review.total_missed(), 0);
    }

    #[test]
    fn weekly_review_empty_bus_dir() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let review = run_weekly_review(bus_dir, 0);

        assert!(review.no_rejects);
        assert!(review.no_missed);
        assert_eq!(review.total_rejects(), 0);
        assert_eq!(review.total_missed(), 0);
    }

    #[test]
    fn weekly_review_nonexistent_dir() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path().join("nonexistent");

        let review = run_weekly_review(&bus_dir, 0);

        assert!(review.no_rejects);
        assert!(review.no_missed);
    }

    #[test]
    fn weekly_review_week_offset_filters_correctly() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);

        // Last week's Monday
        let last_monday = this_monday - Duration::weeks(1);
        let ts_last = format!("{}T10:00:00", last_monday);

        // This week's Wednesday
        let this_wed = this_monday + Duration::days(2);
        let ts_this = format!("{}T10:00:00", this_wed);

        let records = vec![
            make_record(
                &ts_last,
                "Old Window",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
            make_record(
                &ts_this,
                "New Window",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
        ];

        write_jsonl(bus_dir, "bus_2026-07.jsonl", &records);

        // Current week should only see "New Window"
        let review_this = run_weekly_review(bus_dir, 0);
        assert_eq!(review_this.total_rejects(), 1);
        assert!(review_this.reject_by_window.contains_key("New Window"));

        // Last week should only see "Old Window"
        let review_last = run_weekly_review(bus_dir, 1);
        assert_eq!(review_last.total_rejects(), 1);
        assert!(review_last.reject_by_window.contains_key("Old Window"));
    }

    #[test]
    fn weekly_review_ignores_non_jsonl_files() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);
        let wed = this_monday + Duration::days(2);
        let ts_wed = format!("{}T10:00:00", wed);

        let records = vec![make_record(
            &ts_wed,
            "Gmail",
            JudgmentV1::Intervene,
            UserAction::Reject,
        )];

        write_jsonl(bus_dir, "bus_2026-07.jsonl", &records);

        // Write a non-jsonl file that should be ignored
        fs::write(bus_dir.join("notes.txt"), "not a bus file").expect("write txt");

        let review = run_weekly_review(bus_dir, 0);
        assert_eq!(review.total_rejects(), 1);
    }

    #[test]
    fn weekly_review_skips_malformed_lines() {
        let dir = TempDir::new().expect("tempdir");
        let bus_dir = dir.path();

        let today = Utc::now().date_naive();
        let weekday = today.weekday().num_days_from_monday();
        let this_monday = today - Duration::days(weekday as i64);
        let wed = this_monday + Duration::days(2);
        let ts_wed = format!("{}T10:00:00", wed);

        let good_record = make_record(&ts_wed, "Gmail", JudgmentV1::Intervene, UserAction::Reject);
        let wrapped = BusRecord::V1(good_record);
        let good_line = serde_json::to_string(&wrapped).expect("serialize");

        // Mix good and bad lines
        let content = format!("bad line\n{}\n{{invalid json}}\n", good_line);
        fs::write(bus_dir.join("bus_2026-07.jsonl"), content).expect("write");

        let review = run_weekly_review(bus_dir, 0);
        assert_eq!(review.total_rejects(), 1);
    }

    #[test]
    fn week_range_calculation() {
        // week_offset=0 should return a Monday..=Sunday range
        let (start, end) = week_range(0);
        assert_eq!(start.weekday(), chrono::Weekday::Mon);
        assert_eq!(end.weekday(), chrono::Weekday::Sun);
        assert_eq!((end - start).num_days(), 6);

        // week_offset=1 should be exactly one week earlier
        let (prev_start, prev_end) = week_range(1);
        assert_eq!((start - prev_start).num_days(), 7);
        assert_eq!((end - prev_end).num_days(), 7);
    }

    #[test]
    fn cluster_by_window_groups_correctly() {
        let records = vec![
            make_record(
                "2026-07-02T10:00:00",
                "Gmail",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
            make_record(
                "2026-07-02T11:00:00",
                "Gmail",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
            make_record(
                "2026-07-02T12:00:00",
                "VSCode",
                JudgmentV1::Intervene,
                UserAction::Reject,
            ),
        ];

        let clusters = cluster_by_window(&records);
        assert_eq!(clusters.len(), 2);
        assert_eq!(clusters["Gmail"].len(), 2);
        assert_eq!(clusters["VSCode"].len(), 1);
    }
}
