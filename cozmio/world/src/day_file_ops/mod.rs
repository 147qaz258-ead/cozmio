//! Day file I/O operations for the world projector.
//!
//! Handles incremental append, dedup logic, file rotation, and
//! database access for the window_activities-based day file format.

use std::path::{Path, PathBuf};

use chrono::{Local, NaiveDate, TimeZone};

use super::project::{generate_day_file_header, generate_window_activity_summary};
use cozmio_perception::types::WindowActivity;

/// Maximum day file size before rotation. 100KB keeps day files
/// manageable (the old format could reach 12MB).
pub const MAX_DAY_FILE_BYTES: u64 = 100 * 1024;

/// Dedup window: if the same window appears within this many seconds,
/// update the last record instead of appending a new one.
pub const DEDUP_WINDOW_SECS: i64 = 5 * 60;

/// Information about the last activity record in the day file.
#[derive(Debug, Clone)]
pub struct LastActivityRecord {
    pub window_title: String,
    pub end_time: String,
}

/// Compute the day file path under `state/world/days/<date>.md`.
pub fn day_file_path(state_world_dir: &Path, date: NaiveDate) -> PathBuf {
    state_world_dir
        .join("days")
        .join(format!("{}.md", date.format("%Y-%m-%d")))
}

/// Open the screen_memory database in read-only mode.
pub fn open_db(db_path: &Path) -> Result<rusqlite::Connection, String> {
    if !db_path.exists() {
        return Err(format!("screen_memory DB not found: {}", db_path.display()));
    }
    rusqlite::Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("open screen_memory DB: {}", e))
}

/// Convert ms-since-epoch to ISO 8601 string (local timezone).
pub fn iso_from_ts_ms(ts_ms: i64) -> String {
    let secs = ts_ms / 1000;
    let local = Local
        .timestamp_opt(secs, 0)
        .single()
        .unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
    local.format("%Y-%m-%dT%H:%M:%S").to_string()
}

/// Parse an ISO 8601 / RFC 3339 timestamp string to epoch seconds.
pub fn parse_iso8601_to_epoch_secs(s: &str) -> i64 {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return dt.timestamp();
    }
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return dt.and_utc().timestamp();
    }
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d
            .and_hms_opt(0, 0, 0)
            .map_or(0, |dt| dt.and_utc().timestamp());
    }
    0
}

/// Incrementally append new activities to the day file.
///
/// Dedup logic: same window + time interval < 5 min -> don't append.
/// Different window -> append new record.
/// File rotation: if the day file exceeds MAX_DAY_FILE_BYTES, rename it.
pub fn append_day_file(
    day_path: &Path,
    activities: &[WindowActivity],
    now_utc: chrono::DateTime<chrono::Utc>,
    today_local: NaiveDate,
) -> Result<bool, String> {
    if activities.is_empty() {
        return Ok(false);
    }

    if let Some(parent) = day_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    rotate_if_needed(day_path, today_local);

    let existing_content = if day_path.exists() {
        std::fs::read_to_string(day_path).unwrap_or_default()
    } else {
        String::new()
    };

    if existing_content.trim().is_empty() {
        let header = generate_day_file_header(now_utc, today_local);
        if let Err(e) = atomic_write(day_path, &header) {
            return Err(format!("write day file header: {}", e));
        }
    }

    let last_record = find_last_activity_record(&existing_content);
    let mut appended = false;

    for activity in activities {
        if should_append(&last_record, activity) {
            let summary = generate_window_activity_summary(activity);
            if let Err(e) = append_to_file(day_path, &summary) {
                log::warn!(
                    "[world_projector] append to day file failed: {} (path={})",
                    e,
                    day_path.display()
                );
            } else {
                appended = true;
            }
        }
    }

    Ok(appended)
}

/// Decide whether to append a new record or update the existing one.
///
/// Same window + within dedup window -> don't append (update via heartbeat).
/// Different window or time gap > dedup window -> append.
pub fn should_append(last_record: &Option<LastActivityRecord>, activity: &WindowActivity) -> bool {
    let Some(last) = last_record else {
        return true;
    };

    if last.window_title != activity.window_title {
        return true;
    }

    let last_end_secs = parse_iso8601_to_epoch_secs(&last.end_time);
    let activity_start_secs = parse_iso8601_to_epoch_secs(&activity.start_time);

    activity_start_secs - last_end_secs > DEDUP_WINDOW_SECS
}

/// Find the last activity record in the day file content.
pub fn find_last_activity_record(content: &str) -> Option<LastActivityRecord> {
    let mut window_title = None;
    let mut end_time = None;

    let sections: Vec<&str> = content.rsplitn(3, "\n---\n").collect();
    let last_section = sections.first()?;

    for line in last_section.lines() {
        if let Some(title) = line.strip_prefix("**Window**: ") {
            window_title = Some(title.trim().to_string());
        }
        if line.starts_with("## ") {
            if let Some(range) = line.strip_prefix("## ") {
                let parts: Vec<&str> = range.split(" - ").collect();
                if parts.len() == 2 {
                    let date_part = parts[0].split_whitespace().next().unwrap_or("");
                    let end_hm = parts[1].trim();
                    if let Ok(date) = chrono::NaiveDate::parse_from_str(date_part, "%Y-%m-%d") {
                        if let Some(hm) = parse_hm(end_hm) {
                            if let Some(dt) = date.and_hms_opt(hm.0, hm.1, 0) {
                                end_time = Some(dt.format("%Y-%m-%dT%H:%M:%S").to_string());
                            }
                        }
                    }
                }
            }
        }
    }

    match (window_title, end_time) {
        (Some(w), Some(e)) => Some(LastActivityRecord {
            window_title: w,
            end_time: e,
        }),
        _ => None,
    }
}

/// Generate the full day file content (used by heartbeat to rewrite).
pub fn generate_day_file_full(
    activities: &[WindowActivity],
    now_utc: chrono::DateTime<chrono::Utc>,
    today_local: NaiveDate,
) -> String {
    let mut out = generate_day_file_header(now_utc, today_local);
    for activity in activities {
        let summary = generate_window_activity_summary(activity);
        out.push_str(&summary);
    }
    out
}

/// Rotate the day file if it exceeds the size limit.
pub fn rotate_if_needed(day_path: &Path, today_local: NaiveDate) {
    let Ok(metadata) = std::fs::metadata(day_path) else {
        return;
    };
    if metadata.len() <= MAX_DAY_FILE_BYTES {
        return;
    }

    let rotated_path = day_path.with_file_name(format!("{}.1.md", today_local.format("%Y-%m-%d")));
    if let Err(e) = std::fs::rename(day_path, &rotated_path) {
        log::warn!(
            "[world_projector] day file rotation failed: {} (from={} to={})",
            e,
            day_path.display(),
            rotated_path.display()
        );
    } else {
        log::info!(
            "[world_projector] rotated day file: {} -> {}",
            day_path.display(),
            rotated_path.display()
        );
    }
}

/// Atomic write: write to `<path>.tmp`, fsync, rename over `path`.
pub fn atomic_write(path: &Path, content: &str) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("md.tmp");
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        f.write_all(content.as_bytes())?;
        f.flush()?;
    }
    std::fs::rename(&tmp, path)?;
    Ok(())
}

/// Atomic write only when the target content differs.
pub fn atomic_write_if_changed(path: &Path, content: &str) -> std::io::Result<bool> {
    if path.exists() {
        if let Ok(existing) = std::fs::read_to_string(path) {
            if existing == content {
                return Ok(false);
            }
        }
    }
    atomic_write(path, content)?;
    Ok(true)
}

/// Append content to a file. Creates the file if it doesn't exist.
pub fn append_to_file(path: &Path, content: &str) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    f.write_all(content.as_bytes())?;
    f.flush()?;
    Ok(())
}

/// Parse "HH:MM" into (hour, minute).
pub fn parse_hm(s: &str) -> Option<(u32, u32)> {
    let parts: Vec<&str> = s.trim().split(':').collect();
    if parts.len() == 2 {
        let h: u32 = parts[0].parse().ok()?;
        let m: u32 = parts[1].parse().ok()?;
        Some((h, m))
    } else {
        None
    }
}

pub mod heartbeat;
#[cfg(test)]
mod tests;
