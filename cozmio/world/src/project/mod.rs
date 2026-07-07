//! Pure projection functions: window activities -> markdown.
//!
//! Both `generate_current_md` and `generate_window_activity_summary` are
//! pure: same inputs -> byte-identical output. They never call
//! `chrono::Utc::now()` — the caller (runner.rs) injects `now_utc` so
//! tests stay deterministic.
//!
//! Output layout (window activity aggregation format):
//!
//! ```text
//! ---
//! generated_at: <RFC3339 UTC>
//! generated_by: world_projector
//! projection_fn: generate_current_md
//! window_kind: sliding_30min
//! activity_count: <N>
//! source_range: <first_start_time>..<last_end_time> or "none"
//! trust_level: silver_aggregation
//! ---
//!
//! ## 2026-06-23 09:15 - 09:20
//! **Window**: VS Code - cozmio/src
//! **Process**: code.exe
//! **OCR key lines** (deduplicated):
//! - `fn update_day_file_incremental(...)`
//! **Duration**: 5 minutes
//! ---
//! ```
//!
//! Times in section headers are rendered in **local** time; the
//! frontmatter `generated_at` is RFC3339 UTC.

use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};

use cozmio_perception::types::WindowActivity;

/// Generate `current.md` content from a slice of window activities.
///
/// Pure: `(activities, now_utc)` fully determines output bytes.
pub fn generate_current_md(activities: &[WindowActivity], now_utc: DateTime<Utc>) -> String {
    let mut out = String::new();

    // ---- frontmatter ----
    out.push_str("---\n");
    out.push_str(&format!(
        "generated_at: {}\n",
        now_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    ));
    out.push_str("generated_by: world_projector\n");
    out.push_str("projection_fn: generate_current_md\n");
    out.push_str("window_kind: sliding_30min\n");
    out.push_str(&format!("activity_count: {}\n", activities.len()));
    if activities.is_empty() {
        out.push_str("source_range: none\n");
    } else {
        out.push_str(&format!(
            "source_range: {}..{}\n",
            sanitize_inline(&activities.first().unwrap().start_time),
            sanitize_inline(&activities.last().unwrap().end_time),
        ));
    }
    out.push_str("trust_level: silver_aggregation\n");
    out.push_str("---\n\n");

    if activities.is_empty() {
        out.push_str("<!-- no activities in window -->\n");
        return out;
    }

    for activity in activities {
        let summary = generate_window_activity_summary(activity);
        out.push_str(&summary);
    }

    out
}

/// Generate the day file header (frontmatter only, no activity records).
///
/// Used when creating a new day file or rewriting on heartbeat.
pub fn generate_day_file_header(now_utc: DateTime<Utc>, date: NaiveDate) -> String {
    let mut out = String::new();

    out.push_str("---\n");
    out.push_str(&format!(
        "generated_at: {}\n",
        now_utc.to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
    ));
    out.push_str("generated_by: world_projector\n");
    out.push_str("projection_fn: generate_day_md\n");
    out.push_str(&format!("window_kind: day:{}\n", date.format("%Y-%m-%d")));
    out.push_str("trust_level: silver_aggregation\n");
    out.push_str("---\n\n");

    out
}

/// Generate a single window activity summary block in Markdown format.
///
/// Format:
/// ```text
/// ## 2026-06-23 09:15 - 09:20
/// **Window**: VS Code - cozmio/src
/// **Process**: code.exe
/// **OCR key lines** (deduplicated):
/// - `fn update_day_file_incremental(...)`
/// **Duration**: 5 minutes
/// ---
/// ```
pub fn generate_window_activity_summary(activity: &WindowActivity) -> String {
    let mut out = String::new();

    // Time range header.
    let start_local = parse_iso_to_local_hm(&activity.start_time);
    let end_local = parse_iso_to_local_hm(&activity.end_time);
    let date_str = parse_iso_to_local_date(&activity.start_time);

    out.push_str(&format!(
        "## {} {} - {}\n",
        date_str, start_local, end_local
    ));

    // Window title.
    out.push_str(&format!(
        "**Window**: {}\n",
        sanitize_inline(&activity.window_title)
    ));

    // Process name.
    if let Some(ref process) = activity.process_name {
        out.push_str(&format!("**Process**: {}\n", sanitize_inline(process)));
    }

    // OCR key lines (deduplicated).
    if let Some(ref ocr) = activity.ocr_summary {
        if !ocr.trim().is_empty() {
            out.push_str("**OCR key lines** (deduplicated):\n");
            for line in ocr.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() {
                    continue;
                }
                out.push_str(&format!("- `{}`\n", trimmed));
            }
        }
    }

    // Duration.
    let duration_mins = activity.duration_seconds / 60;
    if duration_mins >= 1 {
        out.push_str(&format!("**Duration**: {} minutes\n", duration_mins));
    } else if activity.duration_seconds > 0 {
        out.push_str(&format!(
            "**Duration**: {} seconds\n",
            activity.duration_seconds
        ));
    }

    // Section separator.
    out.push_str("---\n\n");

    out
}

/// Parse an ISO 8601 timestamp to local `HH:MM`.
fn parse_iso_to_local_hm(iso: &str) -> String {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) {
        let local = dt.with_timezone(&Local);
        return local.format("%H:%M").to_string();
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S") {
        let local = Local.from_local_datetime(&dt).single().unwrap_or_else(|| {
            let epoch = chrono::DateTime::from_timestamp(0, 0)
                .map(|t| t.naive_utc())
                .unwrap_or_else(|| {
                    chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
                        .unwrap()
                        .and_hms_opt(0, 0, 0)
                        .unwrap()
                });
            Local.from_local_datetime(&epoch).unwrap()
        });
        return local.format("%H:%M").to_string();
    }
    "??:??".to_string()
}

/// Parse an ISO 8601 timestamp to local `YYYY-MM-DD`.
fn parse_iso_to_local_date(iso: &str) -> String {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) {
        let local = dt.with_timezone(&Local);
        return local.format("%Y-%m-%d").to_string();
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S") {
        let local = Local.from_local_datetime(&dt).single().unwrap_or_else(|| {
            let epoch = chrono::DateTime::from_timestamp(0, 0)
                .map(|t| t.naive_utc())
                .unwrap_or_else(|| {
                    chrono::NaiveDate::from_ymd_opt(1970, 1, 1)
                        .unwrap()
                        .and_hms_opt(0, 0, 0)
                        .unwrap()
                });
            Local.from_local_datetime(&epoch).unwrap()
        });
        return local.format("%Y-%m-%d").to_string();
    }
    "????-??-??".to_string()
}

/// Replace newlines and tabs with spaces so a section header / single
/// metadata line stays one line. Does NOT truncate.
fn sanitize_inline(s: &str) -> String {
    s.replace('\n', " ").replace('\r', " ").replace('\t', " ")
}

#[cfg(test)]
mod tests;
