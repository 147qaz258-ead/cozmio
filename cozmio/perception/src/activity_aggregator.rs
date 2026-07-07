//! Window activity aggregation and daily summary operations (RP-1-1).
//!
//! Aggregates raw window events into coarser `window_activities` records:
//! same window within 5 minutes → update end_time/duration; new window → insert.
//! Also provides read/write for `daily_summaries`.
//!
//! **Key constraint**: `activity_score` is a pure mechanical ratio
//! (`duration_seconds / 300`). No semantic fields (importance, urgency,
//! focus, intent) are present.

use rusqlite::Connection;

use crate::types::{DailySummary, WindowActivity};

/// Aggregation window in seconds. Same window title within this period
/// updates the existing activity row instead of creating a new one.
const AGGREGATION_WINDOW_SECS: i64 = 300;

/// Compute a pure mechanical activity score: duration_seconds / 300.
/// This is a ratio, not a semantic judgment.
fn compute_activity_score(duration_seconds: i64) -> f64 {
    duration_seconds as f64 / AGGREGATION_WINDOW_SECS as f64
}

/// Aggregate a window activity observation.
///
/// If the same `window_title` has an activity row whose `end_time` is within
/// 5 minutes of `timestamp`, that row is updated (end_time, duration_seconds,
/// activity_score). Otherwise a new row is inserted.
///
/// This function executes **outside a transaction** (best-effort). Failure
/// does not affect frame writing.
pub fn aggregate_window_activity(
    db: &Connection,
    window_title: &str,
    process_name: Option<&str>,
    ocr_summary: &str,
    timestamp: &str,
) -> rusqlite::Result<()> {
    // Look for an existing activity with the same window_title whose end_time
    // is within the aggregation window.
    let existing: Option<(String, String, i64)> = db
        .query_row(
            "SELECT activity_id, end_time, duration_seconds \
         FROM window_activities \
         WHERE window_title = ?1 \
         ORDER BY end_time DESC LIMIT 1",
            [window_title],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .ok();

    if let Some((activity_id, end_time_str, current_duration)) = existing {
        // Check if the timestamp is within the aggregation window of end_time.
        let end_ts = parse_iso8601_to_epoch_secs(&end_time_str);
        let new_ts = parse_iso8601_to_epoch_secs(timestamp);

        if new_ts - end_ts <= AGGREGATION_WINDOW_SECS {
            // Update existing activity.
            let new_duration = current_duration + (new_ts - end_ts).max(0);
            let new_score = compute_activity_score(new_duration);
            db.execute(
                "UPDATE window_activities \
                 SET end_time = ?1, duration_seconds = ?2, activity_score = ?3, ocr_summary = ?4 \
                 WHERE activity_id = ?5",
                rusqlite::params![timestamp, new_duration, new_score, ocr_summary, activity_id],
            )?;
            return Ok(());
        }
    }

    // Insert new activity.
    let activity_id = ulid::Ulid::new().to_string();
    let created_at = chrono::Utc::now().to_rfc3339();
    let activity_score = compute_activity_score(0);
    db.execute(
        "INSERT INTO window_activities \
         (activity_id, window_title, process_name, start_time, end_time, \
          duration_seconds, ocr_summary, activity_score, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        rusqlite::params![
            activity_id,
            window_title,
            process_name,
            timestamp,
            timestamp,
            0i64,
            ocr_summary,
            activity_score,
            created_at,
        ],
    )?;
    Ok(())
}

/// Query the most recent `limit` window activities, ordered by end_time DESC.
pub fn query_recent_activities(
    db: &Connection,
    limit: usize,
) -> rusqlite::Result<Vec<WindowActivity>> {
    let mut stmt = db.prepare(
        "SELECT activity_id, window_title, process_name, start_time, end_time, \
                duration_seconds, ocr_summary, activity_score, created_at \
         FROM window_activities \
         ORDER BY end_time DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |row| {
        Ok(WindowActivity {
            activity_id: row.get(0)?,
            window_title: row.get(1)?,
            process_name: row.get(2)?,
            start_time: row.get(3)?,
            end_time: row.get(4)?,
            duration_seconds: row.get(5)?,
            ocr_summary: row.get(6)?,
            activity_score: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
}

/// Query a daily summary for a specific date (YYYY-MM-DD).
/// Returns None if no summary exists for that date.
pub fn query_daily_summary(db: &Connection, date: &str) -> rusqlite::Result<Option<DailySummary>> {
    let result = db.query_row(
        "SELECT summary_id, date, summary_text, key_activities, created_at, verified \
         FROM daily_summaries WHERE date = ?1",
        [date],
        |row| {
            Ok(DailySummary {
                summary_id: row.get(0)?,
                date: row.get(1)?,
                summary_text: row.get(2)?,
                key_activities: row.get(3)?,
                created_at: row.get(4)?,
                verified: row.get::<_, i64>(5)? != 0,
            })
        },
    );
    match result {
        Ok(summary) => Ok(Some(summary)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(e) => Err(e),
    }
}

/// Insert or update a daily summary. Uses INSERT OR REPLACE on the unique
/// `date` column so calling this twice for the same date updates the summary.
pub fn insert_daily_summary(db: &Connection, summary: &DailySummary) -> rusqlite::Result<()> {
    db.execute(
        "INSERT OR REPLACE INTO daily_summaries \
         (summary_id, date, summary_text, key_activities, created_at, verified) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            summary.summary_id,
            summary.date,
            summary.summary_text,
            summary.key_activities,
            summary.created_at,
            summary.verified as i64,
        ],
    )?;
    Ok(())
}

/// Query window activities whose time range overlaps with `[from_iso, to_iso]`.
///
/// Activities are ordered by `start_time ASC`. The `from_iso` / `to_iso`
/// parameters are ISO 8601 / RFC 3339 strings. Overlap is determined by
/// checking `end_time >= from_iso AND start_time <= to_iso`.
pub fn query_activities_in_range(
    db: &Connection,
    from_iso: &str,
    to_iso: &str,
) -> rusqlite::Result<Vec<WindowActivity>> {
    let mut stmt = db.prepare(
        "SELECT activity_id, window_title, process_name, start_time, end_time, \
                duration_seconds, ocr_summary, activity_score, created_at \
         FROM window_activities \
         WHERE end_time >= ?1 AND start_time <= ?2 \
         ORDER BY start_time ASC",
    )?;
    let rows = stmt.query_map(rusqlite::params![from_iso, to_iso], |row| {
        Ok(WindowActivity {
            activity_id: row.get(0)?,
            window_title: row.get(1)?,
            process_name: row.get(2)?,
            start_time: row.get(3)?,
            end_time: row.get(4)?,
            duration_seconds: row.get(5)?,
            ocr_summary: row.get(6)?,
            activity_score: row.get(7)?,
            created_at: row.get(8)?,
        })
    })?;
    rows.collect::<rusqlite::Result<Vec<_>>>()
}

/// Query window activities for a specific day (YYYY-MM-DD).
///
/// Returns activities whose start_time falls on that date, ordered by start_time ASC.
pub fn query_activities_for_day(
    db: &Connection,
    date: &str,
) -> rusqlite::Result<Vec<WindowActivity>> {
    let start_iso = format!("{}T00:00:00", date);
    let end_iso = format!("{}T23:59:59", date);
    query_activities_in_range(db, &start_iso, &end_iso)
}

/// Parse an ISO 8601 / RFC 3339 timestamp string to epoch seconds.
/// Returns 0 on parse failure (best-effort aggregation).
fn parse_iso8601_to_epoch_secs(s: &str) -> i64 {
    // Try RFC 3339 first (e.g. "2026-06-24T12:00:00Z" or "2026-06-24T12:00:00+08:00")
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(s) {
        return dt.timestamp();
    }
    // Try naive datetime (e.g. "2026-06-24T12:00:00")
    if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S") {
        return dt.and_utc().timestamp();
    }
    // Fallback: try date only
    if let Ok(d) = chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        return d
            .and_hms_opt(0, 0, 0)
            .map_or(0, |dt| dt.and_utc().timestamp());
    }
    0
}

#[cfg(test)]
mod tests;
