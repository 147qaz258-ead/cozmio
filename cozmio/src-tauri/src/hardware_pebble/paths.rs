use std::path::{Path, PathBuf};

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
