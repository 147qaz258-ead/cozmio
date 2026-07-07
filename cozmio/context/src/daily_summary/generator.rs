//! Mechanical daily summary generator (RP-2-2).
//!
//! Generates daily summaries from `window_activities` and `memory_entries`
//! and writes them to the `daily_summaries` table.
//!
//! **Key constraint**: summary_text is MECHANICAL aggregation (structured
//! Markdown), NOT model-generated. No model API call is made.

use rusqlite::Connection;

use cozmio_perception::activity_aggregator::{
    insert_daily_summary, query_activities_for_day, query_daily_summary,
};
use cozmio_perception::types::DailySummary;

/// Maximum number of memory entries to include in a daily summary.
const MAX_MEMORY_ENTRIES: usize = 20;

/// A window activity row used for mechanical aggregation.
#[derive(serde::Serialize)]
struct ActivityRow {
    window_title: String,
    process_name: Option<String>,
    start_time: String,
    end_time: String,
    duration_seconds: i64,
}

/// A memory entry row used for mechanical aggregation.
struct MemoryEntryRow {
    id: String,
    content: String,
    source: String,
    access_count: i64,
}

/// Result of daily summary generation.
#[derive(Debug)]
pub struct GenerationResult {
    pub summary: DailySummary,
    pub activity_count: usize,
    pub memory_entry_count: usize,
}

/// Generate a daily summary for the given date.
///
/// 1. Query `window_activities` for all activities on that date.
/// 2. Query `memory_entries` for top entries by access_count (limit 20).
/// 3. If no activities -> return error.
/// 4. Mechanical aggregation (NO model call): key_activities JSON +
///    summary_text structured Markdown.
/// 5. INSERT OR REPLACE into `daily_summaries`.
pub fn generate_daily_summary(
    screen_db: &Connection,
    memory_db: Option<&Connection>,
    date: &str,
) -> Result<GenerationResult, String> {
    let activities = query_activities_for_day(screen_db, date)
        .map_err(|e| format!("query window_activities failed: {e}"))?;
    if activities.is_empty() {
        return Err(format!("no activities for date {date}"));
    }

    let memory_entries = memory_db
        .map(|db| query_top_memory_entries(db, date))
        .unwrap_or_else(|| Ok(Vec::new()))
        .unwrap_or_default();

    let activity_rows: Vec<ActivityRow> = activities
        .iter()
        .map(|a| ActivityRow {
            window_title: a.window_title.clone(),
            process_name: a.process_name.clone(),
            start_time: a.start_time.clone(),
            end_time: a.end_time.clone(),
            duration_seconds: a.duration_seconds,
        })
        .collect();
    let key_activities =
        serde_json::to_string(&activity_rows).unwrap_or_else(|_| "[]".to_string());

    let summary_text = build_summary_markdown(date, &activities, &memory_entries);
    let summary = DailySummary {
        summary_id: ulid::Ulid::new().to_string(),
        date: date.to_string(),
        summary_text,
        key_activities: Some(key_activities),
        created_at: chrono::Utc::now().to_rfc3339(),
        verified: false,
    };
    insert_daily_summary(screen_db, &summary)
        .map_err(|e| format!("insert daily_summaries failed: {e}"))?;

    Ok(GenerationResult {
        activity_count: activities.len(),
        memory_entry_count: memory_entries.len(),
        summary,
    })
}

/// Check if a daily summary already exists for the given date.
pub fn daily_summary_exists(screen_db: &Connection, date: &str) -> bool {
    query_daily_summary(screen_db, date).ok().flatten().is_some()
}

/// Attempt to generate a daily summary with one retry.
/// On second failure, records the error via error_recorder.
pub fn generate_daily_summary_with_retry(
    screen_db: &Connection,
    memory_db: Option<&Connection>,
    date: &str,
    data_dir: &std::path::Path,
) -> Result<GenerationResult, String> {
    match generate_daily_summary(screen_db, memory_db, date) {
        Ok(result) => Ok(result),
        Err(first_err) => {
            log::warn!("[daily_summary] first attempt failed for {}: {}", date, first_err);
            match generate_daily_summary(screen_db, memory_db, date) {
                Ok(result) => Ok(result),
                Err(second_err) => {
                    record_generation_failure(data_dir, date, &second_err);
                    Err(second_err)
                }
            }
        }
    }
}

fn query_top_memory_entries(
    db: &Connection,
    date: &str,
) -> Result<Vec<MemoryEntryRow>, String> {
    let start_ts = date_to_unix_start(date);
    let end_ts = date_to_unix_end(date);
    let mut stmt = db
        .prepare(
            "SELECT id, content, source, access_count \
             FROM memory_entries WHERE created_at >= ?1 AND created_at <= ?2 \
             ORDER BY access_count DESC LIMIT ?3",
        )
        .map_err(|e| format!("prepare memory_entries query failed: {e}"))?;
    let rows = stmt
        .query_map(rusqlite::params![start_ts, end_ts, MAX_MEMORY_ENTRIES as i64], |row: &rusqlite::Row| {
            Ok(MemoryEntryRow {
                id: row.get(0)?,
                content: row.get(1)?,
                source: row.get(2)?,
                access_count: row.get(3)?,
            })
        })
        .map_err(|e| format!("query memory_entries failed: {e}"))?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| format!("collect memory_entries rows failed: {e}"))
}

/// Build structured Markdown summary. Purely mechanical: counts, lists, durations.
fn build_summary_markdown(
    date: &str,
    activities: &[cozmio_perception::types::WindowActivity],
    memory_entries: &[MemoryEntryRow],
) -> String {
    let mut md = String::new();
    md.push_str(&format!("# Daily Summary — {date}\n\n"));

    let total_duration: i64 = activities.iter().map(|a| a.duration_seconds).sum();
    let hours = total_duration / 3600;
    let minutes = (total_duration % 3600) / 60;
    let unique_windows: std::collections::HashSet<&str> =
        activities.iter().map(|a| a.window_title.as_str()).collect();

    md.push_str("## Activity Stats\n\n");
    md.push_str(&format!("- Total activities: {}\n", activities.len()));
    md.push_str(&format!("- Total duration: {hours}h {minutes}m ({total_duration}s)\n"));
    md.push_str(&format!("- Unique windows: {}\n\n", unique_windows.len()));

    md.push_str("## Window Activities\n\n");
    md.push_str("| # | Window | Process | Duration | Time Range |\n");
    md.push_str("|---|--------|---------|----------|------------|\n");
    for (i, activity) in activities.iter().enumerate() {
        let process = activity.process_name.as_deref().unwrap_or("-");
        let dur_mins = activity.duration_seconds / 60;
        let time_range = format!(
            "{} - {}",
            &activity.start_time[11..16.min(activity.start_time.len())],
            &activity.end_time[11..16.min(activity.end_time.len())]
        );
        let title_preview = truncate_str(&activity.window_title, 50);
        md.push_str(&format!(
            "| {} | {} | {} | {}m | {} |\n",
            i + 1, title_preview, process, dur_mins, time_range
        ));
    }
    md.push('\n');

    if !memory_entries.is_empty() {
        md.push_str("## Memory Entries\n\n");
        for entry in memory_entries {
            let content_preview = truncate_str(&entry.content, 120);
            md.push_str(&format!(
                "- **{}** (access: {}) — {} ...\n",
                entry.source, entry.access_count, content_preview
            ));
        }
        md.push('\n');
    }
    md
}

fn record_generation_failure(data_dir: &std::path::Path, date: &str, error: &str) {
    let entry = cozmio_core::errors::recorder::ErrorEntry {
        timestamp: cozmio_core::errors::recorder::now_iso8601(),
        module: "daily_summary".to_string(),
        error_type: "generation_failure".to_string(),
        severity: "error".to_string(),
        payload: serde_json::json!({ "date": date, "error": error }),
    };
    cozmio_core::errors::recorder::record_error(
        data_dir, "daily_summary", "generation_failure", entry,
    );
}

fn date_to_unix_start(date: &str) -> i64 {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|dt| dt.and_utc().timestamp())
        .unwrap_or(0)
}

fn date_to_unix_end(date: &str) -> i64 {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(23, 59, 59))
        .map(|dt| dt.and_utc().timestamp())
        .unwrap_or(0)
}

fn truncate_str(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        let truncated: String = s.chars().take(max_len - 3).collect();
        format!("{truncated}...")
    }
}

#[cfg(test)]
#[path = "generator_tests.rs"]
mod tests;
