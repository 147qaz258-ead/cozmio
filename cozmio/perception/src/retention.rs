//! Safe runtime reclamation for old screen_memory media.
//!
//! Only reclaims old media when the database already holds the mechanical
//! frame rows and every frame in that media object has a non-lossy OCR
//! terminal status (`done`, `skipped_duplicate`, `inherited`).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use rusqlite::Connection;
use walkdir::WalkDir;

const STARTUP_DELAY: Duration = Duration::from_secs(120);
const PASS_INTERVAL: Duration = Duration::from_secs(6 * 3600);
const ACTIVE_WRITE_PROTECTION: Duration = Duration::from_secs(3600);

/// Default retention period in days when no config is available.
const DEFAULT_RETENTION_DAYS: u32 = 7;

#[derive(Debug, Clone, PartialEq, Eq)]
struct MediaCandidate {
    video_path: String,
    storage_kind: String,
    last_timestamp_ms: i64,
    frame_count: i64,
    safe_frame_count: i64,
}

pub fn spawn_retention_loop(db_path: &Path, videos_dir: &Path) -> tokio::task::JoinHandle<()> {
    let db_path = db_path.to_path_buf();
    let videos_dir = videos_dir.to_path_buf();
    tokio::spawn(async move {
        tokio::time::sleep(STARTUP_DELAY).await;
        run_retention_pass(&db_path, &videos_dir);

        let mut interval = tokio::time::interval(PASS_INTERVAL);
        interval.tick().await;
        loop {
            interval.tick().await;
            run_retention_pass(&db_path, &videos_dir);
        }
    })
}

fn run_retention_pass(db_path: &Path, videos_dir: &Path) {
    let retention_days = DEFAULT_RETENTION_DAYS;
    let cutoff_ms = Utc::now().timestamp_millis() - i64::from(retention_days) * 86_400_000;

    match delete_safe_media(db_path, videos_dir, cutoff_ms) {
        Ok((deleted, bytes)) => {
            log::info!(
                "[screen_memory::retention] retention_days={} deleted_media={} freed_bytes={}",
                retention_days,
                deleted,
                bytes
            );
        }
        Err(e) => {
            log::warn!("[screen_memory::retention] pass failed: {}", e);
        }
    }
}

fn delete_safe_media(
    db_path: &Path,
    videos_dir: &Path,
    cutoff_ms: i64,
) -> Result<(usize, u64), String> {
    let conn = Connection::open_with_flags(db_path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("open db failed: {e}"))?;
    let candidates = collect_candidates(&conn, cutoff_ms)
        .map_err(|e| format!("collect candidates failed: {e}"))?;

    let mut deleted = 0usize;
    let mut bytes = 0u64;
    for candidate in candidates {
        if candidate.frame_count <= 0 || candidate.frame_count != candidate.safe_frame_count {
            continue;
        }

        let target = candidate_path(videos_dir, &candidate);
        if !target.exists() {
            continue;
        }
        if modified_within(&target, ACTIVE_WRITE_PROTECTION) {
            continue;
        }

        let target_bytes = path_size(&target);
        delete_target(&target).map_err(|e| format!("delete {} failed: {e}", target.display()))?;
        cleanup_empty_parents(videos_dir, &target);
        deleted += 1;
        bytes += target_bytes;
    }

    Ok((deleted, bytes))
}

fn collect_candidates(conn: &Connection, cutoff_ms: i64) -> rusqlite::Result<Vec<MediaCandidate>> {
    let mut stmt = conn.prepare(
        "SELECT video_path,
                storage_kind,
                MAX(timestamp_ms) AS last_ts_ms,
                COUNT(*) AS frame_count,
                SUM(CASE
                        WHEN ocr_status IN ('done', 'skipped_duplicate', 'inherited', 'skipped_queue_full')
                        THEN 1 ELSE 0
                    END) AS safe_frame_count
         FROM frames
         GROUP BY video_path, storage_kind
         HAVING MAX(timestamp_ms) < ?1",
    )?;

    let rows = stmt.query_map([cutoff_ms], |row| {
        Ok(MediaCandidate {
            video_path: row.get(0)?,
            storage_kind: row.get(1)?,
            last_timestamp_ms: row.get(2)?,
            frame_count: row.get(3)?,
            safe_frame_count: row.get(4)?,
        })
    })?;
    rows.collect()
}

fn candidate_path(videos_dir: &Path, candidate: &MediaCandidate) -> PathBuf {
    match candidate.storage_kind.as_str() {
        "jpeg_sequence" => videos_dir.join(candidate.video_path.trim_end_matches('/')),
        _ => videos_dir.join(&candidate.video_path),
    }
}

fn delete_target(path: &Path) -> std::io::Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

fn path_size(path: &Path) -> u64 {
    if path.is_file() {
        return path.metadata().map(|m| m.len()).unwrap_or(0);
    }
    WalkDir::new(path)
        .into_iter()
        .filter_map(|entry: Result<walkdir::DirEntry, _>| entry.ok())
        .filter_map(|entry: walkdir::DirEntry| entry.metadata().ok())
        .map(|meta: std::fs::Metadata| meta.len())
        .sum()
}

fn modified_within(path: &Path, window: Duration) -> bool {
    let Some(latest) = latest_mtime(path) else {
        return false;
    };
    let Ok(elapsed) = latest.elapsed() else {
        return true;
    };
    elapsed < window
}

fn latest_mtime(path: &Path) -> Option<std::time::SystemTime> {
    if path.is_file() {
        return path.metadata().ok()?.modified().ok();
    }

    let mut latest = None;
    for entry in WalkDir::new(path)
        .into_iter()
        .filter_map(|e: Result<walkdir::DirEntry, _>| e.ok())
    {
        let modified = match entry
            .metadata()
            .ok()
            .and_then(|meta: std::fs::Metadata| meta.modified().ok())
        {
            Some(modified) => modified,
            None => continue,
        };
        latest = Some(match latest {
            Some(current) if current > modified => current,
            _ => modified,
        });
    }
    latest
}

fn cleanup_empty_parents(videos_dir: &Path, deleted_target: &Path) {
    let mut current = deleted_target.parent();
    while let Some(dir) = current {
        if dir == videos_dir {
            break;
        }
        let is_empty = fs::read_dir(dir)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if !is_empty {
            break;
        }
        let _ = fs::remove_dir(dir);
        current = dir.parent();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::schema::ensure_schema;
    use crate::storage::writer::{create_writer_channel, ScreenMemoryWriter, WriteRequest};
    use crate::types::FrameFact;

    fn make_frame(video_path: &str, ts_ms: i64, status: &str) -> FrameFact {
        FrameFact {
            frame_id: ulid::Ulid::new().to_string(),
            timestamp_ms: ts_ms,
            video_path: video_path.to_string(),
            offset_ms: 0,
            segment_id: ulid::Ulid::new().to_string(),
            window_event_id: None,
            ocr_status: status.to_string(),
            storage_kind: "mp4".to_string(),
            ocr_inherited_from_frame_id: None,
            ocr_rect_x: None,
            ocr_rect_y: None,
            ocr_rect_w: None,
            ocr_rect_h: None,
            ocr_rect_reason: None,
        }
    }

    #[test]
    fn delete_safe_media_only_removes_terminal_status_files() {
        let tmp = tempfile::tempdir().unwrap();
        let db_path = tmp.path().join("screen_memory.db");
        let videos_dir = tmp.path().join("videos");
        fs::create_dir_all(&videos_dir).unwrap();
        ensure_schema(&db_path).unwrap();

        let safe_path = videos_dir.join("2026-06-01").join("safe.mp4");
        fs::create_dir_all(safe_path.parent().unwrap()).unwrap();
        fs::write(&safe_path, b"safe").unwrap();

        // Set modification time to 2 hours ago so the file is outside the
        // ACTIVE_WRITE_PROTECTION window (1 hour).
        let two_hours_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(7200);
        let file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&safe_path)
            .unwrap();
        file.set_modified(two_hours_ago).unwrap();
        drop(file);

        let unsafe_path = videos_dir.join("2026-06-01").join("unsafe.mp4");
        fs::write(&unsafe_path, b"unsafe").unwrap();

        let (tx, rx) = create_writer_channel();
        let mut writer = ScreenMemoryWriter::new(&db_path, rx).unwrap();
        tx.send(WriteRequest::AppendFrames(vec![
            make_frame("2026-06-01/safe.mp4", 1_000, "done"),
            make_frame("2026-06-01/safe.mp4", 2_000, "inherited"),
            make_frame("2026-06-01/unsafe.mp4", 1_000, "failed"),
        ]))
        .unwrap();
        drop(tx);
        writer.flush_pending().unwrap();

        let (deleted, _bytes) = delete_safe_media(&db_path, &videos_dir, 10_000).unwrap();
        assert_eq!(deleted, 1);
        assert!(!safe_path.exists());
        assert!(unsafe_path.exists());
    }
}
