//! Tests for the project module.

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

fn fake_now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 6, 25, 12, 0, 0).unwrap()
}

#[test]
fn generate_current_md_with_no_activities() {
    let out = generate_current_md(&[], fake_now());
    assert!(out.starts_with("---\n"));
    assert!(out.contains("activity_count: 0"));
    assert!(out.contains("source_range: none"));
    assert!(out.contains("window_kind: sliding_30min"));
    assert!(out.contains("projection_fn: generate_current_md"));
    assert!(out.contains("trust_level: silver_aggregation"));
    assert!(out.contains("<!-- no activities in window -->"));
}

#[test]
fn generate_current_md_with_activities() {
    let activities = vec![
        make_activity(
            "act1",
            "VS Code - cozmio/src",
            Some("code.exe"),
            "2026-06-25T09:00:00+08:00",
            "2026-06-25T09:05:00+08:00",
            300,
            Some("fn main() {\n    println!(\"hi\");\n}"),
        ),
        make_activity(
            "act2",
            "Chrome - Gmail",
            Some("chrome.exe"),
            "2026-06-25T09:10:00+08:00",
            "2026-06-25T09:15:00+08:00",
            300,
            None,
        ),
    ];
    let out = generate_current_md(&activities, fake_now());
    assert!(out.contains("activity_count: 2"));
    assert!(out.contains("VS Code - cozmio/src"));
    assert!(out.contains("code.exe"));
    assert!(out.contains("Chrome - Gmail"));
    assert!(out.contains("chrome.exe"));
    assert!(out.contains("fn main()"));
    assert!(out.contains("**Duration**: 5 minutes"));
    assert!(!out.contains("source_range: none"));
}

#[test]
fn generate_window_activity_summary_format() {
    let activity = make_activity(
        "act1",
        "VS Code - cozmio/src",
        Some("code.exe"),
        "2026-06-25T09:15:00+08:00",
        "2026-06-25T09:20:00+08:00",
        300,
        Some("fn update_day_file_incremental(...)\nstruct WorldProjector"),
    );
    let summary = generate_window_activity_summary(&activity);

    // Must contain the time range header.
    assert!(summary.starts_with("## "));
    assert!(summary.contains(" - "));

    // Must contain window title.
    assert!(summary.contains("**Window**: VS Code - cozmio/src"));

    // Must contain process.
    assert!(summary.contains("**Process**: code.exe"));

    // Must contain OCR key lines.
    assert!(summary.contains("**OCR key lines** (deduplicated):"));
    assert!(summary.contains("- `fn update_day_file_incremental(...)`"));
    assert!(summary.contains("- `struct WorldProjector`"));

    // Must contain duration.
    assert!(summary.contains("**Duration**: 5 minutes"));

    // Must end with section separator.
    assert!(summary.contains("---\n\n"));
}

#[test]
fn generate_window_activity_summary_no_ocr() {
    let activity = make_activity(
        "act1",
        "Terminal",
        Some("cmd.exe"),
        "2026-06-25T10:00:00+08:00",
        "2026-06-25T10:02:00+08:00",
        120,
        None,
    );
    let summary = generate_window_activity_summary(&activity);
    assert!(summary.contains("**Window**: Terminal"));
    assert!(summary.contains("**Process**: cmd.exe"));
    assert!(!summary.contains("**OCR key lines**"));
    assert!(summary.contains("**Duration**: 2 minutes"));
}

#[test]
fn generate_window_activity_summary_short_duration() {
    let activity = make_activity(
        "act1",
        "Quick Switch",
        Some("explorer.exe"),
        "2026-06-25T10:00:00+08:00",
        "2026-06-25T10:00:30+08:00",
        30,
        None,
    );
    let summary = generate_window_activity_summary(&activity);
    assert!(summary.contains("**Duration**: 30 seconds"));
}

#[test]
fn generate_day_file_header_format() {
    let date = NaiveDate::from_ymd_opt(2026, 6, 25).unwrap();
    let header = generate_day_file_header(fake_now(), date);
    assert!(header.starts_with("---\n"));
    assert!(header.contains("generated_by: world_projector"));
    assert!(header.contains("projection_fn: generate_day_md"));
    assert!(header.contains("window_kind: day:2026-06-25"));
    assert!(header.contains("trust_level: silver_aggregation"));
    assert!(header.contains("---\n\n"));
}

#[test]
fn generate_current_md_no_forbidden_fields() {
    let activities = vec![make_activity(
        "act1",
        "Inbox",
        Some("OUTLOOK.EXE"),
        "2026-06-25T09:00:00+08:00",
        "2026-06-25T09:05:00+08:00",
        300,
        Some("is_oscillating? definitely not"),
    )];
    let out = generate_current_md(&activities, fake_now());

    // FORBIDDEN_FIELDS in frontmatter / structural lines, NOT in OCR
    // content (model is the one that decides what OCR text means).
    let structural: String = {
        let mut s = String::new();
        let mut in_ocr = false;
        for line in out.lines() {
            if line.starts_with("- `") && line.ends_with("`") {
                in_ocr = true;
                continue;
            }
            if in_ocr {
                in_ocr = false;
                continue;
            }
            s.push_str(line);
            s.push('\n');
        }
        s
    };
    for forbidden in [
        "is_oscillating",
        "just_arrived",
        "last_switch_direction",
        "stuck",
        "task_stage",
        "user_intent",
        "workspace_hint",
        "urgency",
        "importance",
        "is_focused",
        "auto_remember_model_output",
    ] {
        assert!(
            !structural.contains(forbidden),
            "FORBIDDEN field '{}' must not appear in projection structure",
            forbidden
        );
    }
}

#[test]
fn generate_current_md_is_pure() {
    let activities = vec![make_activity(
        "act1",
        "VS Code",
        Some("code.exe"),
        "2026-06-25T09:00:00+08:00",
        "2026-06-25T09:05:00+08:00",
        300,
        Some("hello"),
    )];
    let now = fake_now();
    let a = generate_current_md(&activities, now);
    let b = generate_current_md(&activities, now);
    assert_eq!(a, b);
}

#[test]
fn sanitize_inline_replaces_newlines() {
    assert_eq!(sanitize_inline("hello\nworld"), "hello world");
    assert_eq!(sanitize_inline("hello\r\nworld"), "hello  world");
    assert_eq!(sanitize_inline("hello\tworld"), "hello world");
}
