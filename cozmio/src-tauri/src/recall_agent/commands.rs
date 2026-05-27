//! Tauri commands exposing the Recall Agent to the frontend.

use serde::Serialize;

use crate::config::Config;
use crate::recall_agent::raw_chunk::RawChunk;
use crate::recall_agent::session::{sessions, RecallSession};

/// Structured reply returned to the chat panel.
///
/// Anchor `2026-05-27-no-code-synthesized-language-anchor.md` §5 修复
/// 契约 #3: the message-bearing field is `chunks: Vec<RawChunk>` —
/// every byte rendered by the UI was either modelled / tooled /
/// HTTP'd verbatim, or it is static UI chrome (§2.2 #2). There is
/// no `text: String` field that could disguise a code-synthesized
/// sentence as the agent's voice. The flag-bearing
/// `no_evidence_warning` and `abstained` are mechanical booleans
/// (§2.2 #1).
#[derive(Debug, Clone, Serialize)]
pub struct RecallChatReply {
    pub chunks: Vec<RawChunk>,
    pub abstained: bool,
    pub no_evidence_warning: bool,
    pub steps_used: u32,
}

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

/// Send a message to an existing Recall Agent session. Returns a
/// structured [`RecallChatReply`].
///
/// Progress events (step_start, tool_call, tool_result, model_step_end, etc.)
/// are streamed back to the frontend on the `recall_progress:<session_id>`
/// channel while this future is awaiting; the final reply is returned via
/// the normal Result path. The frontend should subscribe to the channel
/// after `recall_start_session` returns and unsubscribe in `recall_close_session`.
#[tauri::command]
pub async fn recall_send_message(
    app: tauri::AppHandle,
    session_id: String,
    text: String,
) -> Result<RecallChatReply, String> {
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
    match result {
        Ok(rr) => {
            log::info!(
                "[recall_agent::commands] recall_send_message session={} ok abstained={} no_evidence_warning={} chunks_len={} steps={}",
                session_id,
                rr.abstained,
                rr.no_evidence_warning,
                rr.chunks.len(),
                rr.steps_used,
            );
            Ok(RecallChatReply {
                chunks: rr.chunks,
                abstained: rr.abstained,
                no_evidence_warning: rr.no_evidence_warning,
                steps_used: rr.steps_used,
            })
        }
        Err(e) => {
            log::warn!(
                "[recall_agent::commands] recall_send_message session={} failed: {}",
                session_id, e
            );
            Err(e)
        }
    }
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
