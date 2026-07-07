//! Heartbeat: periodic full-rewrite of the day file and current.md.
//!
//! Called by `runner.rs` every 5 minutes to ensure duration fields
//! stay current even when no window changes occur. The heartbeat
//! re-queries all activities for the day and rewrites the day file
//! atomically.

use std::path::Path;

use chrono::NaiveDate;

use super::{
    atomic_write_if_changed, day_file_path, generate_day_file_full, iso_from_ts_ms, open_db,
};
use crate::paths::WorldProjectorPaths;
use cozmio_perception::activity_aggregator;

/// Heartbeat: force an update to the day file even without new activity.
///
/// Re-queries all activities for the day and rewrites the day file
/// atomically. Also refreshes `current.md` with the latest 30-min window.
pub fn heartbeat_update(
    db_path: &Path,
    state_world_dir: &Path,
    paths: &WorldProjectorPaths,
    today_local: NaiveDate,
    sliding_window_secs: i64,
) -> Result<(), String> {
    let conn = open_db(db_path)?;

    let now_utc = chrono::Utc::now();
    let date_str = today_local.format("%Y-%m-%d").to_string();
    let activities = activity_aggregator::query_activities_for_day(&conn, &date_str)
        .map_err(|e| format!("query_activities_for_day: {}", e))?;

    let from_iso = iso_from_ts_ms(now_utc.timestamp_millis() - sliding_window_secs * 1000);
    let to_iso = iso_from_ts_ms(now_utc.timestamp_millis());
    let recent = activity_aggregator::query_activities_in_range(&conn, &from_iso, &to_iso)
        .map_err(|e| format!("query_activities_in_range: {}", e))?;

    let current_md = crate::project::generate_current_md(&recent, now_utc);
    if let Err(e) = atomic_write_if_changed(&paths.current_md_path, &current_md) {
        log::warn!("[world_projector] heartbeat write current.md failed: {}", e);
    }

    let day_path = day_file_path(state_world_dir, today_local);
    let day_md = generate_day_file_full(&activities, now_utc, today_local);
    if let Err(e) = atomic_write_if_changed(&day_path, &day_md) {
        log::warn!(
            "[world_projector] heartbeat day file write failed: {} (path={})",
            e,
            day_path.display()
        );
    }

    Ok(())
}
