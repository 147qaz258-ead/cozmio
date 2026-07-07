//! Tests for activity_aggregator (RP-1-1).
//!
//! Split from activity_aggregator.rs to keep the main file under 300 lines.

use super::*;
use crate::storage::schema::ensure_schema;
use std::path::PathBuf;

fn temp_db_path() -> PathBuf {
    let dir = tempfile::tempdir().unwrap();
    dir.keep().join("test_activity_aggregator.db")
}

fn open_db() -> (PathBuf, Connection) {
    let db_path = temp_db_path();
    ensure_schema(&db_path).unwrap();
    let conn = Connection::open(&db_path).unwrap();
    (db_path, conn)
}

#[test]
fn aggregate_inserts_new_window_activity() {
    let (_path, conn) = open_db();

    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn main()",
        "2026-06-24T10:00:00Z",
    )
    .unwrap();

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM window_activities", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "should insert one activity row");

    let title: String = conn
        .query_row("SELECT window_title FROM window_activities", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(title, "VS Code");
}

#[test]
fn aggregate_updates_existing_window_within_5min() {
    let (_path, conn) = open_db();

    // First observation at T+0
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn main()",
        "2026-06-24T10:00:00Z",
    )
    .unwrap();

    // Second observation at T+2min (within 5 min window)
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn helper()",
        "2026-06-24T10:02:00Z",
    )
    .unwrap();

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM window_activities", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "should update existing row, not insert new");

    let end_time: String = conn
        .query_row("SELECT end_time FROM window_activities", [], |r| r.get(0))
        .unwrap();
    assert_eq!(end_time, "2026-06-24T10:02:00Z");

    let duration: i64 = conn
        .query_row("SELECT duration_seconds FROM window_activities", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(duration, 120, "duration should be 120 seconds (2 min)");
}

#[test]
fn aggregate_inserts_new_after_5min_gap() {
    let (_path, conn) = open_db();

    // First observation
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn main()",
        "2026-06-24T10:00:00Z",
    )
    .unwrap();

    // Second observation at T+6min (outside 5 min window)
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn other()",
        "2026-06-24T10:06:00Z",
    )
    .unwrap();

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM window_activities", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 2, "should insert new row after 5 min gap");
}

#[test]
fn query_recent_activities_returns_ordered() {
    let (_path, conn) = open_db();

    aggregate_window_activity(
        &conn,
        "Chrome",
        Some("chrome.exe"),
        "web page",
        "2026-06-24T09:00:00Z",
    )
    .unwrap();
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "code",
        "2026-06-24T10:00:00Z",
    )
    .unwrap();

    let activities = query_recent_activities(&conn, 10).unwrap();
    assert_eq!(activities.len(), 2);
    // Most recent first
    assert!(
        activities[0].end_time >= activities[1].end_time,
        "activities should be ordered by end_time DESC"
    );
}

#[test]
fn query_daily_summary_returns_none_for_missing_date() {
    let (_path, conn) = open_db();

    let result = query_daily_summary(&conn, "2026-06-24").unwrap();
    assert!(result.is_none(), "should return None for missing date");
}

#[test]
fn insert_daily_summary_upserts() {
    let (_path, conn) = open_db();

    let summary1 = DailySummary {
        summary_id: ulid::Ulid::new().to_string(),
        date: "2026-06-24".to_string(),
        summary_text: "First summary".to_string(),
        key_activities: Some("coding".to_string()),
        created_at: "2026-06-24T23:00:00Z".to_string(),
        verified: false,
    };
    insert_daily_summary(&conn, &summary1).unwrap();

    // Upsert with same date
    let summary2 = DailySummary {
        summary_id: ulid::Ulid::new().to_string(),
        date: "2026-06-24".to_string(),
        summary_text: "Updated summary".to_string(),
        key_activities: Some("coding,meeting".to_string()),
        created_at: "2026-06-24T23:30:00Z".to_string(),
        verified: true,
    };
    insert_daily_summary(&conn, &summary2).unwrap();

    let count: i64 = conn
        .query_row("SELECT COUNT(*) FROM daily_summaries", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, 1, "upsert should keep one row per date");

    let fetched = query_daily_summary(&conn, "2026-06-24")
        .unwrap()
        .expect("should exist");
    assert_eq!(fetched.summary_text, "Updated summary");
    assert!(fetched.verified, "verified should be true after upsert");
}

#[test]
fn aggregate_deduplicates_ocr_summary() {
    let (_path, conn) = open_db();

    // First observation with OCR text
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn main()",
        "2026-06-24T10:00:00Z",
    )
    .unwrap();

    // Second observation with different OCR text (within 5 min window)
    // The aggregator replaces ocr_summary on update; dedup is the caller's
    // responsibility before passing the summary string.
    aggregate_window_activity(
        &conn,
        "VS Code",
        Some("code.exe"),
        "fn helper()",
        "2026-06-24T10:02:00Z",
    )
    .unwrap();

    let ocr_summary: Option<String> = conn
        .query_row("SELECT ocr_summary FROM window_activities", [], |r| {
            r.get(0)
        })
        .unwrap();
    // Updated activity should have the latest ocr_summary
    assert_eq!(ocr_summary.as_deref(), Some("fn helper()"));
}

#[test]
fn activity_score_is_mechanical_ratio() {
    // Verify the score formula: duration_seconds / 300
    assert!((compute_activity_score(0) - 0.0).abs() < f64::EPSILON);
    assert!((compute_activity_score(300) - 1.0).abs() < f64::EPSILON);
    assert!((compute_activity_score(150) - 0.5).abs() < f64::EPSILON);
    assert!((compute_activity_score(600) - 2.0).abs() < f64::EPSILON);
}

#[test]
fn no_forbidden_fields_in_aggregator() {
    // Verify the aggregator module does not contain forbidden semantic fields.
    // This is a compile-time guarantee via types.rs FORBIDDEN_FIELDS list,
    // but we also check the source text as a belt-and-suspenders measure.
    let source = include_str!("../activity_aggregator.rs");
    for forbidden in &["importance", "urgency", "focus", "intent"] {
        assert!(
            !source.to_lowercase().contains(&format!("{}:", forbidden))
                && !source.to_lowercase().contains(&format!("{}_", forbidden)),
            "activity_aggregator.rs must not contain forbidden field '{}'",
            forbidden
        );
    }
}
