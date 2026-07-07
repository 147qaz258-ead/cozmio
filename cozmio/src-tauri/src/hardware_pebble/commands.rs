use std::path::{Path, PathBuf};
use tauri::{command, AppHandle, Emitter};

use super::types::{
    AudioChunkMeta, DeviceConnectionState, DeviceStatus, PebbleSessionSummary, PebbleSyncProgress,
    PebbleSyncResult,
};

struct DeviceAudioSync {
    chunk_count: usize,
    bytes_total: u64,
    manifest_path: String,
}

const MAX_HTTP_AUDIO_CHUNKS: usize = 256;
const MAX_HTTP_AUDIO_BYTES: u64 = 256 * 1024 * 1024;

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

/// Sync Pebble sessions directly from the currently connected HTTP device.
#[command]
pub async fn sync_pebble_session_from_device(
    app: AppHandle,
) -> Result<Vec<PebbleSyncResult>, String> {
    let base_url = super::device_connection::current_base_url();
    let data_dir = get_data_dir();

    let status = super::device_connection::poll_device_status(&base_url).await?;
    let mut sessions = match super::device_connection::fetch_device_sessions(&base_url).await {
        Ok(sessions) => sessions,
        Err(e) => {
            emit_sync_progress(
                &app,
                PebbleSyncProgress {
                    session_id: status.session_id.clone(),
                    status: "not_available".to_string(),
                    events_count: 0,
                    audio_chunk_count: 0,
                    bytes_total: 0,
                    message: format!("device sessions unavailable: {}", e),
                },
            );
            Vec::new()
        }
    };

    if sessions.is_empty() && !status.session_id.trim().is_empty() {
        sessions.push(super::types::PebbleDeviceSession {
            session_id: status.session_id.clone(),
            device_id: status.device_id.clone(),
            ..Default::default()
        });
    }

    if sessions.is_empty() {
        return Err("device returned no sessions".to_string());
    }

    let mut results = Vec::new();
    let mut failures = Vec::new();
    for session in sessions {
        let session_id =
            match super::paths::validate_storage_segment("session_id", &session.session_id) {
                Ok(session_id) => session_id,
                Err(e) => {
                    failures.push(format!("invalid device session id: {}", e));
                    continue;
                }
            };
        let device_id_source = if session.device_id.trim().is_empty() {
            status.device_id.as_str()
        } else {
            session.device_id.as_str()
        };
        let device_id = match super::paths::validate_storage_segment("device_id", device_id_source)
        {
            Ok(device_id) => device_id,
            Err(e) => {
                failures.push(format!("{} invalid device id: {}", session_id, e));
                emit_sync_progress(
                    &app,
                    PebbleSyncProgress {
                        session_id,
                        status: "failed".to_string(),
                        events_count: 0,
                        audio_chunk_count: session.audio_chunk_count.unwrap_or(0),
                        bytes_total: session.bytes_total.unwrap_or(0),
                        message: e,
                    },
                );
                continue;
            }
        };

        emit_sync_progress(
            &app,
            PebbleSyncProgress {
                session_id: session_id.clone(),
                status: "syncing".to_string(),
                events_count: 0,
                audio_chunk_count: session.audio_chunk_count.unwrap_or(0),
                bytes_total: session.bytes_total.unwrap_or(0),
                message: "fetching events".to_string(),
            },
        );

        match super::device_connection::fetch_device_events(&base_url, &session_id).await {
            Ok(events) => match super::import::import_events_for_session(
                &data_dir,
                &device_id,
                &session_id,
                events,
            ) {
                Ok(mut result) => {
                    let read_back = super::import::parse_events_jsonl(std::path::Path::new(
                        &result.events_jsonl_path,
                    ))?;
                    if read_back.len() != result.events_count {
                        failures.push(format!(
                            "{} read-back mismatch: wrote {}, read {}",
                            session_id,
                            result.events_count,
                            read_back.len()
                        ));
                        emit_sync_progress(
                            &app,
                            PebbleSyncProgress {
                                session_id,
                                status: "failed".to_string(),
                                events_count: result.events_count,
                                audio_chunk_count: session.audio_chunk_count.unwrap_or(0),
                                bytes_total: session.bytes_total.unwrap_or(0),
                                message: "read-back mismatch".to_string(),
                            },
                        );
                    } else {
                        match sync_device_audio(&base_url, &data_dir, &device_id, &session_id).await
                        {
                            Ok(audio) => {
                                result.audio_chunk_count = audio.chunk_count;
                                result.audio_bytes_total = audio.bytes_total;
                                result.audio_manifest_path = Some(audio.manifest_path);
                                result.audio_status = "synced".to_string();
                            }
                            Err(e) => {
                                result.audio_status = if e.starts_with("not_found:") {
                                    "not_available".to_string()
                                } else {
                                    failures
                                        .push(format!("{} audio sync failed: {}", session_id, e));
                                    "failed".to_string()
                                };
                            }
                        }

                        let progress_status = if result.audio_status == "failed" {
                            "partial".to_string()
                        } else {
                            "synced".to_string()
                        };
                        let progress_message = if result.audio_status == "synced" {
                            "events and audio synced".to_string()
                        } else {
                            format!("events synced; audio {}", result.audio_status)
                        };

                        emit_sync_progress(
                            &app,
                            PebbleSyncProgress {
                                session_id: result.session_id.clone(),
                                status: progress_status,
                                events_count: result.events_count,
                                audio_chunk_count: result.audio_chunk_count,
                                bytes_total: result.audio_bytes_total,
                                message: progress_message,
                            },
                        );
                        results.push(result);
                    }
                }
                Err(e) => {
                    failures.push(format!("{} import failed: {}", session_id, e));
                    emit_sync_progress(
                        &app,
                        PebbleSyncProgress {
                            session_id,
                            status: "failed".to_string(),
                            events_count: 0,
                            audio_chunk_count: session.audio_chunk_count.unwrap_or(0),
                            bytes_total: session.bytes_total.unwrap_or(0),
                            message: e,
                        },
                    );
                }
            },
            Err(e) => {
                failures.push(format!("{} events unavailable: {}", session_id, e));
                emit_sync_progress(
                    &app,
                    PebbleSyncProgress {
                        session_id,
                        status: "not_available".to_string(),
                        events_count: 0,
                        audio_chunk_count: session.audio_chunk_count.unwrap_or(0),
                        bytes_total: session.bytes_total.unwrap_or(0),
                        message: e,
                    },
                );
            }
        }
    }

    if results.is_empty() {
        return Err(if failures.is_empty() {
            "no syncable device sessions".to_string()
        } else {
            failures.join("; ")
        });
    }

    Ok(results)
}

/// Import audio chunks for a synced Pebble session from an SD card audio directory.
#[command]
pub fn import_pebble_audio(
    device_id: String,
    session_id: String,
    audio_source_dir: String,
) -> Result<usize, String> {
    let source = PathBuf::from(&audio_source_dir);
    let data_dir = get_data_dir();
    super::import::import_audio(&data_dir, &device_id, &session_id, &source)
}

/// List imported audio chunk metadata for a session.
#[command]
pub fn list_pebble_audio(session_id: String) -> Result<Vec<AudioChunkMeta>, String> {
    let session_id = super::paths::validate_storage_segment("session_id", &session_id)?;
    let data_dir = get_data_dir();
    let root = super::paths::hardware_sessions_root(&data_dir);

    if !root.exists() {
        return Ok(Vec::new());
    }

    let mut chunks = Vec::new();
    let device_dirs = fs_read_dir(&root)?;
    for device_entry in device_dirs {
        let device_path = device_entry.map_err(|e| format!("read device dir: {}", e))?;
        if !device_path.path().is_dir() {
            continue;
        }
        let device_id = match super::paths::validate_storage_segment(
            "device_id",
            &device_path.file_name().to_string_lossy(),
        ) {
            Ok(device_id) => device_id,
            Err(_) => continue,
        };
        let manifest = super::paths::audio_manifest_path(&data_dir, &device_id, &session_id);
        if manifest.exists() {
            chunks.extend(super::import::parse_audio_manifest(&manifest)?);
        }
    }

    Ok(chunks)
}

/// Poll the currently configured Pebble HTTP endpoint once.
#[command]
pub async fn get_device_status() -> Result<DeviceStatus, String> {
    super::device_connection::get_status().await
}

/// Connect to a Pebble HTTP endpoint. Defaults to the firmware AP address.
#[command]
pub async fn connect_device(ip: Option<String>) -> Result<DeviceStatus, String> {
    super::device_connection::connect(ip).await
}

/// Return the last desktop-side connection state.
#[command]
pub fn get_device_connection_state() -> Result<DeviceConnectionState, String> {
    Ok(super::device_connection::get_connection_state())
}

/// Stop desktop-side polling until the user connects again.
#[command]
pub fn disconnect_device() -> Result<DeviceConnectionState, String> {
    super::device_connection::disconnect();
    Ok(super::device_connection::get_connection_state())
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
        let device_id = match super::paths::validate_storage_segment(
            "device_id",
            &device_path.file_name().to_string_lossy(),
        ) {
            Ok(device_id) => device_id,
            Err(_) => continue,
        };

        let session_dirs = fs_read_dir(&device_path.path())?;
        for session_entry in session_dirs {
            let session_path = session_entry.map_err(|e| format!("read session dir: {}", e))?;
            if !session_path.path().is_dir() {
                continue;
            }
            let session_id = match super::paths::validate_storage_segment(
                "session_id",
                &session_path.file_name().to_string_lossy(),
            ) {
                Ok(session_id) => session_id,
                Err(_) => continue,
            };

            let events_path = super::paths::events_jsonl_path(&data_dir, &device_id, &session_id);
            let timeline = super::paths::timeline_md_path(&data_dir, &device_id, &session_id);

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
    let session_id = super::paths::validate_storage_segment("session_id", &session_id)?;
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
        let device_id = match super::paths::validate_storage_segment(
            "device_id",
            &device_path.file_name().to_string_lossy(),
        ) {
            Ok(device_id) => device_id,
            Err(_) => continue,
        };
        let timeline = super::paths::timeline_md_path(&data_dir, &device_id, &session_id);
        if timeline.exists() {
            return std::fs::read_to_string(&timeline).map_err(|e| format!("read timeline: {}", e));
        }
    }

    Err(format!("session not found: {}", session_id))
}

fn fs_read_dir(path: &std::path::Path) -> Result<std::fs::ReadDir, String> {
    std::fs::read_dir(path).map_err(|e| format!("read_dir {}: {}", path.display(), e))
}

fn emit_sync_progress(app: &AppHandle, progress: PebbleSyncProgress) {
    let _ = app.emit("device-sync-progress", &progress);
}

async fn sync_device_audio(
    base_url: &str,
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
) -> Result<DeviceAudioSync, String> {
    let manifest =
        super::device_connection::fetch_device_audio_manifest(base_url, session_id).await?;
    if manifest.is_empty() {
        return Err("audio manifest is empty".to_string());
    }
    if manifest.len() > MAX_HTTP_AUDIO_CHUNKS {
        return Err(format!(
            "audio manifest has too many chunks: {} > {}",
            manifest.len(),
            MAX_HTTP_AUDIO_CHUNKS
        ));
    }

    let mut bytes_total = 0_u64;
    for chunk in &manifest {
        let payload =
            super::device_connection::fetch_device_audio_chunk(base_url, session_id, &chunk.file)
                .await?;
        let next_total = bytes_total.saturating_add(payload.len() as u64);
        if next_total > MAX_HTTP_AUDIO_BYTES {
            return Err(format!(
                "audio sync exceeds byte limit: {} > {}",
                next_total, MAX_HTTP_AUDIO_BYTES
            ));
        }

        bytes_total = bytes_total.saturating_add(super::import::write_audio_chunk_from_device(
            data_dir, device_id, session_id, chunk, &payload,
        )?);
    }

    let manifest_path = super::import::write_audio_manifest_from_device(
        data_dir, device_id, session_id, &manifest,
    )?;

    Ok(DeviceAudioSync {
        chunk_count: manifest.len(),
        bytes_total,
        manifest_path,
    })
}
