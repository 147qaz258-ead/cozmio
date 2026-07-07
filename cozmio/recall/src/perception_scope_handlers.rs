//! Scope-specific perception handlers.
//!
//! Each handler queries one data source and formats the result as structured Markdown.
//! All handlers are pure mechanical functions - NO model calls.

use std::path::Path;

use rusqlite::Connection;

use super::helpers::{
    date_to_ms, estimate_tokens, format_timestamp, ms_to_iso8601, truncate_summary,
};
use super::{
    DetailLevel, HistoricalPerceptionEntry, PerceptionError, PerceptionResult, Result, TimeRange,
};

// ---------------------------------------------------------------------------
// CurrentScreen: last 5 min window activities
// ---------------------------------------------------------------------------

/// Lookback default for CurrentScreen when time_range has no `from`.
const CURRENT_SCREEN_DEFAULT_LOOKBACK_MS: i64 = 5 * 60 * 1000;
/// Maximum activities to return for CurrentScreen.
const CURRENT_SCREEN_MAX_ACTIVITIES: usize = 20;

pub(crate) fn perceive_current_screen(
    time_range: TimeRange,
    detail_level: DetailLevel,
    screen_db: &Connection,
) -> Result<PerceptionResult> {
    let from_ms = time_range.from.unwrap_or_else(|| {
        chrono::Utc::now().timestamp_millis() - CURRENT_SCREEN_DEFAULT_LOOKBACK_MS
    });
    let to_ms = time_range
        .to
        .unwrap_or_else(|| chrono::Utc::now().timestamp_millis());

    let from_iso = ms_to_iso8601(from_ms);
    let to_iso = ms_to_iso8601(to_ms);

    let activities = cozmio_perception::activity_aggregator::query_activities_in_range(
        screen_db, &from_iso, &to_iso,
    )
    .map_err(|e| PerceptionError::Database(format!("query_activities_in_range: {e}")))?;

    if activities.is_empty() {
        return Ok(PerceptionResult::empty(
            "window_activities",
            TimeRange {
                from: Some(from_ms),
                to: Some(to_ms),
            },
        ));
    }

    let activities: Vec<_> = if activities.len() > CURRENT_SCREEN_MAX_ACTIVITIES {
        activities
            .into_iter()
            .rev()
            .take(CURRENT_SCREEN_MAX_ACTIVITIES)
            .collect()
    } else {
        activities
    };

    let mut lines = vec!["# Current Screen".to_string()];
    lines.push(String::new());
    for activity in &activities {
        let process = activity.process_name.as_deref().unwrap_or("unknown");
        let duration_min = activity.duration_seconds / 60;
        let duration_sec = activity.duration_seconds % 60;

        let title_line = if duration_min > 0 {
            format!(
                "- {} | {} ({}m{}s)",
                process, activity.window_title, duration_min, duration_sec
            )
        } else {
            format!(
                "- {} | {} ({}s)",
                process, activity.window_title, duration_sec
            )
        };

        match detail_level {
            DetailLevel::Low => {
                lines.push(title_line);
            }
            DetailLevel::Medium => {
                lines.push(title_line);
                if let Some(summary) = &activity.ocr_summary {
                    if !summary.is_empty() {
                        lines.push(format!("  > {}", truncate_summary(summary, 120)));
                    }
                }
            }
            DetailLevel::High => {
                lines.push(title_line);
                if let Some(summary) = &activity.ocr_summary {
                    if !summary.is_empty() {
                        for ocr_line in summary.lines().take(5) {
                            lines.push(format!("  > {}", ocr_line));
                        }
                    }
                }
            }
        }
    }

    let content = lines.join("\n");
    Ok(PerceptionResult {
        token_count: estimate_tokens(&content),
        content,
        source: "window_activities".to_string(),
        time_range: TimeRange {
            from: Some(from_ms),
            to: Some(to_ms),
        },
    })
}

// ---------------------------------------------------------------------------
// Today: daily summary + window activities
// ---------------------------------------------------------------------------

/// Maximum window activities to include in Today perception.
const TODAY_MAX_ACTIVITIES: usize = 30;

pub(crate) fn perceive_today(
    time_range: TimeRange,
    detail_level: DetailLevel,
    screen_db: &Connection,
) -> Result<PerceptionResult> {
    let date = TimeRange::today_date();

    let summary = cozmio_perception::activity_aggregator::query_daily_summary(screen_db, &date)
        .map_err(|e| PerceptionError::Database(format!("query_daily_summary: {e}")))?;

    let mut lines = vec!["# Today".to_string()];
    lines.push(String::new());
    if let Some(summary) = &summary {
        lines.push(format!("## Summary ({})", summary.date));
        lines.push(String::new());
        lines.push(summary.summary_text.clone());
        if let Some(key) = &summary.key_activities {
            if !key.is_empty() {
                lines.push(String::new());
                lines.push("## Key Activities".to_string());
                lines.push(key.clone());
            }
        }
    } else {
        format_today_realtime(&mut lines, screen_db, &detail_level)?;
    }

    let effective_range = if summary.is_some() {
        let day_start = date_to_ms(&date);
        TimeRange {
            from: Some(day_start),
            to: Some(day_start + 24 * 60 * 60 * 1000),
        }
    } else {
        time_range
    };

    let content = lines.join("\n");
    Ok(PerceptionResult {
        token_count: estimate_tokens(&content),
        content,
        source: if summary.is_some() {
            "daily_summaries"
        } else {
            "window_activities"
        }
        .to_string(),
        time_range: effective_range,
    })
}

/// Format real-time aggregate when no daily summary exists.
fn format_today_realtime(
    lines: &mut Vec<String>,
    screen_db: &Connection,
    detail_level: &DetailLevel,
) -> Result<()> {
    let date = TimeRange::today_date();
    lines.push("## Activities (real-time aggregate)".to_string());
    lines.push(String::new());

    let activities =
        cozmio_perception::activity_aggregator::query_activities_for_day(screen_db, &date)
            .map_err(|e| PerceptionError::Database(format!("query_activities_for_day: {e}")))?;

    if activities.is_empty() {
        lines.push("(no activities recorded today)".to_string());
        return Ok(());
    }

    let limited: Vec<_> = activities.iter().rev().take(TODAY_MAX_ACTIVITIES).collect();

    for activity in &limited {
        let process = activity.process_name.as_deref().unwrap_or("unknown");
        let duration_min = activity.duration_seconds / 60;

        let entry = if duration_min > 0 {
            format!(
                "- {} | {} (~{} min)",
                process, activity.window_title, duration_min
            )
        } else {
            format!("- {} | {}", process, activity.window_title)
        };

        match detail_level {
            DetailLevel::Low => {
                lines.push(entry);
            }
            DetailLevel::Medium | DetailLevel::High => {
                lines.push(entry);
                if let Some(ocr) = &activity.ocr_summary {
                    if !ocr.is_empty() {
                        let max_len = if *detail_level == DetailLevel::High {
                            usize::MAX
                        } else {
                            120
                        };
                        lines.push(format!("  > {}", truncate_summary(ocr, max_len)));
                    }
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Historical: read-only entries supplied by an external owner
// ---------------------------------------------------------------------------

/// Maximum entries to return for Historical perception.
const HISTORICAL_MAX_ENTRIES: usize = 20;
/// Source id for entries that recall formats but does not query or own.
const HISTORICAL_READ_ONLY_SOURCE: &str = "historical_entries_read_only";

pub(crate) fn perceive_historical(
    time_range: TimeRange,
    detail_level: DetailLevel,
    entries: &[HistoricalPerceptionEntry],
) -> Result<PerceptionResult> {
    let from_secs = time_range.from.map(|ms| ms / 1000);
    let to_secs = time_range.to.map(|ms| ms / 1000);

    let filtered: Vec<_> = entries
        .iter()
        .filter(|e| {
            if let Some(from) = from_secs {
                if e.timestamp < from {
                    return false;
                }
            }
            if let Some(to) = to_secs {
                if e.timestamp > to {
                    return false;
                }
            }
            true
        })
        .take(HISTORICAL_MAX_ENTRIES)
        .collect();

    if filtered.is_empty() {
        return Ok(PerceptionResult::empty(
            HISTORICAL_READ_ONLY_SOURCE,
            time_range,
        ));
    }

    let mut lines = vec!["# Historical".to_string()];
    lines.push(String::new());
    for entry in &filtered {
        let time_str = format_timestamp(entry.timestamp);
        match detail_level {
            DetailLevel::Low => {
                lines.push(format!("- ({})", time_str));
            }
            DetailLevel::Medium => {
                let preview = truncate_summary(&entry.content, 200);
                lines.push(format!("- ({}) {}", time_str, preview));
            }
            DetailLevel::High => {
                lines.push(format!("- ({})", time_str));
                for content_line in entry.content.lines().take(5) {
                    lines.push(format!("  > {}", content_line));
                }
            }
        }
    }

    let content = lines.join("\n");
    Ok(PerceptionResult {
        token_count: estimate_tokens(&content),
        content,
        source: HISTORICAL_READ_ONLY_SOURCE.to_string(),
        time_range,
    })
}

// ---------------------------------------------------------------------------
// Error: errors/summary.json
// ---------------------------------------------------------------------------

pub(crate) fn perceive_error(data_dir: &Path) -> Result<PerceptionResult> {
    let summary_path = data_dir.join("errors").join("summary.json");

    if !summary_path.exists() {
        return Ok(PerceptionResult::empty(
            "errors/summary.json",
            TimeRange::unbounded(),
        ));
    }

    let raw = std::fs::read_to_string(&summary_path)
        .map_err(|e| PerceptionError::Io(format!("read summary.json: {e}")))?;

    let summary: cozmio_core::errors::recorder::ErrorSummary = serde_json::from_str(&raw)
        .map_err(|e| PerceptionError::Json(format!("parse summary.json: {e}")))?;

    if summary.total_entries == 0 {
        return Ok(PerceptionResult::empty(
            "errors/summary.json",
            TimeRange::unbounded(),
        ));
    }

    let mut lines = vec!["# Errors".to_string()];
    lines.push(String::new());
    lines.push(format!("Total: {}", summary.total_entries));
    if !summary.by_module.is_empty() {
        lines.push(String::new());
        lines.push("## By Module".to_string());
        let mut modules: Vec<_> = summary.by_module.iter().collect();
        modules.sort_by(|a, b| b.1.cmp(a.1));
        for (module, count) in &modules {
            lines.push(format!("- {}: {}", module, count));
        }
    }

    if !summary.by_severity.is_empty() {
        lines.push(String::new());
        lines.push("## By Severity".to_string());
        let mut severities: Vec<_> = summary.by_severity.iter().collect();
        severities.sort_by(|a, b| b.1.cmp(a.1));
        for (severity, count) in &severities {
            lines.push(format!("- {}: {}", severity, count));
        }
    }

    let content = lines.join("\n");
    Ok(PerceptionResult {
        token_count: estimate_tokens(&content),
        content,
        source: "errors/summary.json".to_string(),
        time_range: TimeRange::unbounded(),
    })
}
