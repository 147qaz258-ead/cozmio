//! Tauri commands exposing the Recall Agent to the frontend.

use crate::config::Config;
use crate::recall_agent::session::{sessions, RecallSession};

/// Start a new Recall Agent session. Returns the session_id (ULID string).
///
/// `app` is auto-injected by Tauri; we keep a clone on the session so the
/// reactor can stream progress events back to the chat panel via
/// `recall_progress:<session_id>`.
#[tauri::command]
pub async fn recall_start_session(app: tauri::AppHandle) -> Result<String, String> {
    let config = Config::load().unwrap_or_default();
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");

    let mut sess = RecallSession::new(&config, &data_dir).await?;
    sess.set_app_handle(app);
    let session_id = sess.session_id.clone();
    sessions().lock().await.insert(session_id.clone(), sess);
    Ok(session_id)
}

/// Send a message to an existing Recall Agent session. Returns agent's response text.
///
/// Progress events (step_start, tool_call, tool_result, model_step_end, etc.)
/// are streamed back to the frontend on the `recall_progress:<session_id>`
/// channel while this future is awaiting; the final answer is returned via
/// the normal Result path. The frontend should subscribe to the channel
/// after `recall_start_session` returns and unsubscribe in `recall_close_session`.
#[tauri::command]
pub async fn recall_send_message(
    app: tauri::AppHandle,
    session_id: String,
    text: String,
) -> Result<String, String> {
    // RP-W: log every recall_send_message at the Tauri command boundary so
    // cozmio.log shows the full chat pipeline (entry / success / failure)
    // without needing to grep the per-session trace JSONL.
    log::info!(
        "[recall_agent::commands] recall_send_message session={} text_len={}",
        session_id,
        text.chars().count()
    );
    let mut guard = sessions().lock().await;
    let sess = guard
        .get_mut(&session_id)
        .ok_or_else(|| format!("session not found: {}", session_id))?;
    // Refresh the AppHandle on every call: the session map outlives any
    // single window, and a parallel panel mount could otherwise hold a stale
    // handle pointing at a destroyed webview.
    sess.set_app_handle(app);
    let result = sess.send(&text).await;
    match &result {
        Ok(answer) => {
            log::info!(
                "[recall_agent::commands] recall_send_message session={} ok answer_len={}",
                session_id,
                answer.chars().count()
            );
        }
        Err(e) => {
            log::warn!(
                "[recall_agent::commands] recall_send_message session={} failed: {}",
                session_id, e
            );
        }
    }
    result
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
