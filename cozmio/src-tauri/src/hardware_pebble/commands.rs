use std::path::PathBuf;
use tauri::command;

use super::types::{PebbleSessionSummary, PebbleSyncResult};

fn get_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cozmio")
}

/// Sync a Pebble session from a JSONL file (from SD card or USB).
#[command]
pub fn sync_pebble_session_from_file(path: String) -> Result<PebbleSyncResult, String> {
    let source = PathBuf::from(&path);
    if !source.exists() {
        return Err(format!("source file not found: {}", path));
    }

    let data_dir = get_data_dir();
    super::import::import_session(&data_dir, &source)
}

/// List all synced Pebble sessions.
#[command]
pub fn list_pebble_sessions() -> Result<Vec<PebbleSessionSummary>, String> {
    let data_dir = get_data_dir();
    let root = super::paths::hardware_sessions_root(&data_dir);

    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut summaries = Vec::new();

    let device_dirs = fs_read_dir(&root)?;
    for device_entry in device_dirs {
        let device_path = device_entry.map_err(|e| format!("read device dir: {}", e))?;
        if !device_path.path().is_dir() {
            continue;
        }
        let device_id = device_path
            .file_name()
            .to_string_lossy()
            .to_string();

        let session_dirs = fs_read_dir(&device_path.path())?;
        for session_entry in session_dirs {
            let session_path = session_entry.map_err(|e| format!("read session dir: {}", e))?;
            if !session_path.path().is_dir() {
                continue;
            }
            let session_id = session_path
                .file_name()
                .to_string_lossy()
                .to_string();

            let events_path =
                super::paths::events_jsonl_path(&data_dir, &device_id, &session_id);
            let timeline =
                super::paths::timeline_md_path(&data_dir, &device_id, &session_id);

            if events_path.exists() {
                let events = super::import::parse_events_jsonl(&events_path).unwrap_or_default();
                let first_ts = events.first().and_then(|e| e.ts_ms);
                let last_ts = events.last().and_then(|e| e.ts_ms);

                summaries.push(PebbleSessionSummary {
                    device_id: device_id.clone(),
                    session_id,
                    events_count: events.len(),
                    first_event_ts_ms: first_ts,
                    last_event_ts_ms: last_ts,
                    timeline_path: timeline.to_string_lossy().to_string(),
                });
            }
        }
    }

    Ok(summaries)
}

/// Read the timeline.md for a specific session.
#[command]
pub fn read_pebble_timeline(session_id: String) -> Result<String, String> {
    let data_dir = get_data_dir();
    let root = super::paths::hardware_sessions_root(&data_dir);

    if !root.exists() {
        return Err("no hardware sessions directory".to_string());
    }

    // Search all devices for this session_id
    let device_dirs = fs_read_dir(&root).map_err(|e| format!("read root: {}", e))?;
    for device_entry in device_dirs {
        let device_path = device_entry.map_err(|e| format!("read device: {}", e))?;
        if !device_path.path().is_dir() {
            continue;
        }
        let device_id = device_path.file_name().to_string_lossy().to_string();
        let timeline = super::paths::timeline_md_path(&data_dir, &device_id, &session_id);
        if timeline.exists() {
            return std::fs::read_to_string(&timeline)
                .map_err(|e| format!("read timeline: {}", e));
        }
    }

    Err(format!("session not found: {}", session_id))
}

fn fs_read_dir(path: &std::path::Path) -> Result<std::fs::ReadDir, String> {
    std::fs::read_dir(path).map_err(|e| format!("read_dir {}: {}", path.display(), e))
}
