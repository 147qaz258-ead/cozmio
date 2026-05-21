//! Tauri commands exposing the Recall Agent to the frontend.

use crate::config::Config;
use crate::recall_agent::session::{sessions, RecallSession};

/// Start a new Recall Agent session. Returns the session_id (ULID string).
#[tauri::command]
pub async fn recall_start_session() -> Result<String, String> {
    let config = Config::load().unwrap_or_default();
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");

    let sess = RecallSession::new(&config, &data_dir).await?;
    let session_id = sess.session_id.clone();
    sessions().lock().await.insert(session_id.clone(), sess);
    Ok(session_id)
}

/// Send a message to an existing Recall Agent session. Returns agent's response text.
#[tauri::command]
pub async fn recall_send_message(session_id: String, text: String) -> Result<String, String> {
    let mut guard = sessions().lock().await;
    let sess = guard
        .get_mut(&session_id)
        .ok_or_else(|| format!("session not found: {}", session_id))?;
    sess.send(&text).await
}

/// Close a Recall Agent session. Writes SessionEnd trace and removes from map.
#[tauri::command]
pub async fn recall_close_session(
    session_id: String,
    reason: Option<String>,
) -> Result<(), String> {
    let mut guard = sessions().lock().await;
    if let Some(mut sess) = guard.remove(&session_id) {
        sess.close(reason.as_deref().unwrap_or("user_close"));
    }
    Ok(())
}
