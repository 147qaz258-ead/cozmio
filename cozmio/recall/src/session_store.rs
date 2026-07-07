//! Session persistence: save/load/list/delete chat sessions to disk.
//!
//! Each session is stored as a JSON file under `<data_dir>/sessions/`.
//! Writes are atomic (write to `.tmp` then rename) to avoid partial files.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ChatMessage;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// Manages session file I/O under a `sessions/` subdirectory.
pub struct SessionStore {
    sessions_dir: PathBuf,
}

/// Full session state persisted to disk.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionState {
    pub session_id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub messages_json: String,
    pub metadata: SessionMetadata,
}

/// Metadata stored alongside the session messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMetadata {
    pub model: String,
    pub message_count: usize,
    pub total_tokens: Option<usize>,
    #[serde(default)]
    pub project_path: Option<String>,
}

/// Lightweight summary returned by `list_sessions`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionMeta {
    pub session_id: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub message_count: usize,
    pub model: String,
    #[serde(default)]
    pub project_path: Option<String>,
}

// ---------------------------------------------------------------------------
// SessionStore implementation
// ---------------------------------------------------------------------------

impl SessionStore {
    /// Create a new `SessionStore` rooted at `<data_dir>/sessions/`.
    /// Creates the directory if it does not exist.
    pub fn new(data_dir: &Path) -> Self {
        let sessions_dir = data_dir.join("sessions");
        if let Err(e) = fs::create_dir_all(&sessions_dir) {
            log::warn!("[session_store] failed to create sessions dir: {}", e);
        }
        Self { sessions_dir }
    }

    /// Create a new empty session and persist it immediately.
    pub fn create_session(
        &self,
        session_id: &str,
        model: &str,
        project_path: Option<String>,
    ) -> Result<SessionState, String> {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let state = SessionState {
            session_id: session_id.to_string(),
            created_at: now_ms,
            updated_at: now_ms,
            messages_json: serde_json::to_string(&Vec::<ChatMessage>::new())
                .map_err(|e| format!("serialize empty messages: {}", e))?,
            metadata: SessionMetadata {
                model: model.to_string(),
                message_count: 0,
                total_tokens: None,
                project_path,
            },
        };
        self.save_session(&state)?;
        Ok(state)
    }

    /// Atomically write a session to disk (write `.tmp` then rename).
    pub fn save_session(&self, state: &SessionState) -> Result<(), String> {
        let filename = format!("{}.json", state.session_id);
        let target = self.sessions_dir.join(&filename);
        let tmp = self.sessions_dir.join(format!("{}.tmp", state.session_id));

        let json =
            serde_json::to_string_pretty(state).map_err(|e| format!("serialize session: {}", e))?;

        fs::write(&tmp, &json).map_err(|e| format!("write tmp file: {}", e))?;
        fs::rename(&tmp, &target).map_err(|e| {
            // Clean up tmp on rename failure (best-effort).
            let _ = fs::remove_file(&tmp);
            format!("rename tmp to target: {}", e)
        })?;

        Ok(())
    }

    /// Load a session from disk by session_id.
    pub fn load_session(&self, session_id: &str) -> Result<SessionState, String> {
        let filename = format!("{}.json", session_id);
        let path = self.sessions_dir.join(&filename);

        let data = fs::read_to_string(&path)
            .map_err(|e| format!("read session file {}: {}", filename, e))?;

        serde_json::from_str(&data).map_err(|e| format!("parse session file {}: {}", filename, e))
    }

    /// List all sessions, returning lightweight metadata for each.
    /// Sessions that fail to parse are skipped (logged at warn level).
    pub fn list_sessions(&self) -> Result<Vec<SessionMeta>, String> {
        let entries =
            fs::read_dir(&self.sessions_dir).map_err(|e| format!("read sessions dir: {}", e))?;

        let mut metas = Vec::new();
        for entry in entries {
            let entry = match entry {
                Ok(e) => e,
                Err(e) => {
                    log::warn!("[session_store] readdir entry error: {}", e);
                    continue;
                }
            };

            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }

            let data = match fs::read_to_string(&path) {
                Ok(d) => d,
                Err(e) => {
                    log::warn!(
                        "[session_store] skip unreadable file {}: {}",
                        path.display(),
                        e
                    );
                    continue;
                }
            };

            match serde_json::from_str::<SessionState>(&data) {
                Ok(state) => metas.push(SessionMeta {
                    session_id: state.session_id,
                    created_at: state.created_at,
                    updated_at: state.updated_at,
                    message_count: state.metadata.message_count,
                    model: state.metadata.model,
                    project_path: state.metadata.project_path,
                }),
                Err(e) => {
                    log::warn!(
                        "[session_store] skip unparseable file {}: {}",
                        path.display(),
                        e
                    );
                }
            }
        }

        // Sort by created_at descending (newest first).
        metas.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        Ok(metas)
    }

    /// Delete a session file by session_id.
    pub fn delete_session(&self, session_id: &str) -> Result<(), String> {
        let filename = format!("{}.json", session_id);
        let path = self.sessions_dir.join(&filename);

        match fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                Err(format!("session not found: {}", session_id))
            }
            Err(e) => Err(format!("delete session {}: {}", session_id, e)),
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "session_store_tests.rs"]
mod tests;
