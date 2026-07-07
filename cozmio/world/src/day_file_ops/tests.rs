//! Tests for day_file_ops module.

use super::*;
use cozmio_perception::types::WindowActivity;

fn make_activity(
    id: &str,
    window_title: &str,
    process_name: Option<&str>,
    start_time: &str,
    end_time: &str,
    duration_seconds: i64,
    ocr_summary: Option<&str>,
) -> WindowActivity {
    WindowActivity {
        activity_id: id.to_string(),
        window_title: window_title.to_string(),
        process_name: process_name.map(|s| s.to_string()),
        start_time: start_time.to_string(),
        end_time: end_time.to_string(),
        duration_seconds,
        ocr_summary: ocr_summary.map(|s| s.to_string()),
        activity_score: Some(duration_seconds as f64 / 300.0),
        created_at: "2026-06-25T00:00:00Z".to_string(),
    }
}

#[test]
fn atomic_write_creates_file_and_replaces_tmp() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.md");
    atomic_write(&path, "hello").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "hello");
    let tmp_path = path.with_extension("md.tmp");
    assert!(!tmp_path.exists());
}

#[test]
fn atomic_write_overwrites_existing() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.md");
    atomic_write(&path, "first").unwrap();
    atomic_write(&path, "second").unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
}

#[test]
fn should_append_same_window_within_5min_returns_false() {
    let last = LastActivityRecord {
        window_title: "VS Code".to_string(),
        end_time: "2026-06-25T09:15:00".to_string(),
    };
    let activity = make_activity(
        "act1",
        "VS Code",
        Some("code.exe"),
        "2026-06-25T09:18:00",
        "2026-06-25T09:18:00",
        180,
        None,
    );
    assert!(!should_append(&Some(last), &activity));
}

#[test]
fn should_append_different_window_returns_true() {
    let last = LastActivityRecord {
        window_title: "VS Code".to_string(),
        end_time: "2026-06-25T09:15:00".to_string(),
    };
    let activity = make_activity(
        "act1",
        "Chrome",
        Some("chrome.exe"),
        "2026-06-25T09:16:00",
        "2026-06-25T09:16:00",
        60,
        None,
    );
    assert!(should_append(&Some(last), &activity));
}

#[test]
fn should_append_same_window_beyond_5min_returns_true() {
    let last = LastActivityRecord {
        window_title: "VS Code".to_string(),
        end_time: "2026-06-25T09:10:00".to_string(),
    };
    let activity = make_activity(
        "act1",
        "VS Code",
        Some("code.exe"),
        "2026-06-25T09:20:00",
        "2026-06-25T09:20:00",
        300,
        None,
    );
    assert!(should_append(&Some(last), &activity));
}

#[test]
fn should_append_no_previous_record_returns_true() {
    let activity = make_activity(
        "act1",
        "VS Code",
        Some("code.exe"),
        "2026-06-25T09:00:00",
        "2026-06-25T09:00:00",
        0,
        None,
    );
    assert!(should_append(&None, &activity));
}

#[test]
fn append_increments_day_file_not_full_rewrite() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("2026-06-25.md");

    let now_utc = chrono::Utc::now();
    let today = chrono::Local::now().date_naive();

    let header = super::super::project::generate_day_file_header(now_utc, today);
    atomic_write(&path, &header).unwrap();

    let activity = make_activity(
        "act1",
        "VS Code",
        Some("code.exe"),
        "2026-06-25T09:00:00",
        "2026-06-25T09:05:00",
        300,
        Some("fn main()"),
    );
    let summary = super::super::project::generate_window_activity_summary(&activity);
    append_to_file(&path, &summary).unwrap();

    let content1 = std::fs::read_to_string(&path).unwrap();
    assert!(content1.contains("VS Code"));
    assert!(content1.contains("fn main()"));

    let activity2 = make_activity(
        "act2",
        "Chrome",
        Some("chrome.exe"),
        "2026-06-25T09:10:00",
        "2026-06-25T09:15:00",
        300,
        None,
    );
    let summary2 = super::super::project::generate_window_activity_summary(&activity2);
    append_to_file(&path, &summary2).unwrap();

    let content2 = std::fs::read_to_string(&path).unwrap();
    assert!(content2.contains("VS Code"));
    assert!(content2.contains("Chrome"));
    assert!(content2.contains("fn main()"));
}

#[test]
fn rotate_if_needed_renames_large_file() {
    let tmp = tempfile::tempdir().unwrap();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 6, 25).unwrap();
    let path = tmp.path().join("2026-06-25.md");

    let big_content = "x".repeat((MAX_DAY_FILE_BYTES + 1) as usize);
    std::fs::write(&path, &big_content).unwrap();

    rotate_if_needed(&path, today);

    assert!(!path.exists());
    let rotated = tmp.path().join("2026-06-25.1.md");
    assert!(rotated.exists());
}

#[test]
fn parse_hm_works() {
    assert_eq!(parse_hm("09:15"), Some((9, 15)));
    assert_eq!(parse_hm("23:59"), Some((23, 59)));
    assert_eq!(parse_hm("invalid"), None);
}
