use std::path::{Path, PathBuf};

/// Validate a user/device provided path segment before it is joined into storage paths.
pub fn validate_storage_segment(kind: &str, value: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(format!("{} is empty", kind));
    }
    if trimmed == "." || trimmed == ".." {
        return Err(format!("{} is not a safe storage id", kind));
    }
    if trimmed.len() >= 80 {
        return Err(format!("{} is too long", kind));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
    {
        return Err(format!("{} contains unsafe characters", kind));
    }
    Ok(trimmed.to_string())
}

/// Root directory for all hardware session data.
pub fn hardware_sessions_root(data_dir: &Path) -> PathBuf {
    data_dir.join("hardware_sessions")
}

/// Directory for a specific device.
pub fn device_dir(data_dir: &Path, device_id: &str) -> PathBuf {
    hardware_sessions_root(data_dir).join(device_id)
}

/// Directory for a specific session under a device.
pub fn session_dir(data_dir: &Path, device_id: &str, session_id: &str) -> PathBuf {
    device_dir(data_dir, device_id).join(session_id)
}

/// Path to the canonical events.jsonl for a session.
pub fn events_jsonl_path(data_dir: &Path, device_id: &str, session_id: &str) -> PathBuf {
    session_dir(data_dir, device_id, session_id).join("events.jsonl")
}

/// Path to the generated timeline.md for a session.
pub fn timeline_md_path(data_dir: &Path, device_id: &str, session_id: &str) -> PathBuf {
    session_dir(data_dir, device_id, session_id).join("timeline.md")
}

/// Audio directory for a session.
pub fn audio_dir(data_dir: &Path, device_id: &str, session_id: &str) -> PathBuf {
    session_dir(data_dir, device_id, session_id).join("audio")
}

/// Path for a specific audio chunk file.
pub fn audio_chunk_path(
    data_dir: &Path,
    device_id: &str,
    session_id: &str,
    chunk_id: u64,
) -> PathBuf {
    audio_dir(data_dir, device_id, session_id).join(format!("chunk_{:04}.raw", chunk_id))
}

/// Path to the audio manifest for a session.
pub fn audio_manifest_path(data_dir: &Path, device_id: &str, session_id: &str) -> PathBuf {
    audio_dir(data_dir, device_id, session_id).join("audio_manifest.jsonl")
}
