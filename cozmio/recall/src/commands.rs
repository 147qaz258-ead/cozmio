//! Tauri commands exposing the Recall Agent to the frontend.

use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use ulid::Ulid;

use crate::raw_chunk::RawChunk;
use crate::session::{request_recall_cancel, sessions, RecallSession};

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
    pub run_id: String,
    pub chunks: Vec<RawChunk>,
    pub abstained: bool,
    pub no_evidence_warning: bool,
    pub steps_used: u32,
    pub diagnostics: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecallStopReply {
    pub accepted: bool,
    pub session_id: String,
    pub run_id: Option<String>,
    pub diagnostic: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RecallAgentArtifactPreview {
    pub path: String,
    pub kind: String,
    pub bytes: u64,
    pub truncated: bool,
    pub content: String,
}

/// Start a new Recall Agent session. Returns the session_id (ULID string).
///
/// `app` is auto-injected by Tauri; we keep a clone on the session so the
/// reactor can stream progress events back to the chat panel via
/// `recall_progress:<session_id>`.
#[tauri::command]
pub async fn recall_start_session(app: tauri::AppHandle) -> Result<String, String> {
    let config = cozmio_context::config::Config::default();
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");

    let mut sess = RecallSession::new(&config, &data_dir).await?;
    sess.set_app_handle(app);
    let session_id = sess.session_id.clone();
    let arc = std::sync::Arc::new(tokio::sync::Mutex::new(sess));
    sessions().lock().await.insert(session_id.clone(), arc);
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
///
/// The session map lock is held only briefly to clone the Arc; the long
/// provider await runs under the per-session Mutex only. This allows
/// `recall_stop_generation` to proceed without waiting for the model.
///
/// `request_id`, `turn_id`, and `run_id` are optional frontend-provided
/// identifiers for end-to-end tracing. When present, they are threaded
/// through to runtime events so the frontend can correlate progress and
/// cancellation events with specific requests. When absent, ULID strings
/// are generated in Rust.
#[tauri::command]
pub async fn recall_send_message(
    app: tauri::AppHandle,
    session_id: String,
    text: String,
    request_id: Option<String>,
    turn_id: Option<String>,
    run_id: Option<String>,
) -> Result<RecallChatReply, String> {
    log::info!(
        "[recall_agent::commands] recall_send_message session={} text_len={}",
        session_id,
        text.chars().count()
    );

    // Grab the Arc under the map lock, then release the map lock immediately.
    let arc = {
        let guard = sessions().lock().await;
        guard
            .get(&session_id)
            .cloned()
            .ok_or_else(|| format!("session not found: {}", session_id))?
    };
    // Map lock released. Only the per-session lock is held from here.

    let mut sess = arc.lock().await;
    // Refresh the AppHandle on every call: the session map outlives any
    // single window, and a parallel panel mount could otherwise hold a stale
    // handle pointing at a destroyed webview.
    sess.set_app_handle(app);

    // Use frontend-provided IDs when present; generate ULID strings when absent.
    let req_id = request_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Ulid::new().to_string());
    let trn_id = turn_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| Ulid::new().to_string());
    let backend_run_id = run_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| format!("run_{}", Ulid::new()));

    let result = sess
        .send_with_runtime_ids_and_run_id(&text, &req_id, &trn_id, &backend_run_id)
        .await;
    match result {
        Ok(rr) => {
            log::info!(
                "[recall_agent::commands] recall_send_message session={} run_id={} ok abstained={} no_evidence_warning={} chunks_len={} steps={}",
                session_id,
                backend_run_id,
                rr.abstained,
                rr.no_evidence_warning,
                rr.chunks.len(),
                rr.steps_used,
            );
            Ok(RecallChatReply {
                run_id: backend_run_id,
                chunks: rr.chunks,
                abstained: rr.abstained,
                no_evidence_warning: rr.no_evidence_warning,
                steps_used: rr.steps_used,
                diagnostics: Vec::new(),
            })
        }
        Err(e) => {
            log::warn!(
                "[recall_agent::commands] recall_send_message session={} failed: {}",
                session_id,
                e
            );
            Err(e)
        }
    }
}

/// Stop the currently running generation for a session.
///
/// Sets the session's cancellation flag so `run_react` aborts at the
/// next step boundary. Returns immediately — does not wait for the
/// provider to finish. The `run_id` parameter is reserved for future
/// use (multi-run sessions); currently ignored.
#[tauri::command]
pub async fn recall_stop_generation(
    session_id: String,
    run_id: Option<String>,
) -> Result<RecallStopReply, String> {
    log::info!(
        "[recall_agent::commands] recall_stop_generation session={} run_id={:?}",
        session_id,
        run_id
    );

    let cancel = request_recall_cancel(&session_id, run_id.as_deref());
    Ok(RecallStopReply {
        accepted: cancel.accepted,
        session_id,
        run_id: cancel.run_id,
        diagnostic: cancel.diagnostic,
    })
}

/// Read a bounded preview of a subagent artifact created by Recall.
///
/// This intentionally only serves files under `<data_dir>/agents/tasks` and
/// `<data_dir>/agents/subagents`; the model tools still own general file IO.
#[tauri::command]
pub async fn recall_read_agent_artifact(
    path: String,
) -> Result<RecallAgentArtifactPreview, String> {
    let data_dir = dirs::data_local_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("cozmio");
    let resolved = resolve_agent_artifact_path(&data_dir, &path)?;
    let metadata =
        std::fs::metadata(&resolved).map_err(|e| format!("artifact metadata failed: {}", e))?;
    if !metadata.is_file() {
        return Err("artifact path is not a file".to_string());
    }

    const MAX_PREVIEW_BYTES: u64 = 64 * 1024;
    let mut file = File::open(&resolved).map_err(|e| format!("artifact open failed: {}", e))?;
    let mut bytes = Vec::new();
    file.by_ref()
        .take(MAX_PREVIEW_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("artifact read failed: {}", e))?;
    let truncated = metadata.len() > MAX_PREVIEW_BYTES;
    if truncated && bytes.len() > MAX_PREVIEW_BYTES as usize {
        bytes.truncate(MAX_PREVIEW_BYTES as usize);
    }
    let content = String::from_utf8_lossy(&bytes).to_string();

    Ok(RecallAgentArtifactPreview {
        path: resolved.to_string_lossy().replace('\\', "/"),
        kind: classify_agent_artifact(&resolved),
        bytes: metadata.len(),
        truncated,
        content,
    })
}

/// Close a Recall Agent session. Writes SessionEnd trace and removes from map.
#[tauri::command]
pub async fn recall_close_session(
    session_id: String,
    reason: Option<String>,
) -> Result<(), String> {
    let mut guard = sessions().lock().await;
    if let Some(arc) = guard.remove(&session_id) {
        let mut sess = arc.lock().await;
        sess.close(reason.as_deref().unwrap_or("user_close"));
    }
    Ok(())
}

fn resolve_agent_artifact_path(data_dir: &Path, input: &str) -> Result<PathBuf, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("artifact path is empty".to_string());
    }

    let agents_root = data_dir.join("agents");
    let candidate = if Path::new(trimmed).is_absolute() {
        PathBuf::from(trimmed)
    } else {
        let normalized = trimmed.replace('\\', "/");
        let relative = normalized
            .strip_prefix("agents/")
            .map(ToOwned::to_owned)
            .unwrap_or(normalized);
        let path = PathBuf::from(&relative);
        if path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::Prefix(_) | Component::RootDir
            )
        }) {
            return Err("artifact path escapes agents root".to_string());
        }
        agents_root.join(path)
    };

    let canonical = candidate
        .canonicalize()
        .map_err(|e| format!("artifact path not found: {}", e))?;
    let canonical_agents_root = agents_root
        .canonicalize()
        .map_err(|e| format!("agents root not found: {}", e))?;
    if !canonical.starts_with(&canonical_agents_root) {
        return Err("artifact path is outside agents root".to_string());
    }

    let allowed_dir = canonical.components().any(|component| {
        component
            .as_os_str()
            .to_str()
            .map(|value| value == "tasks" || value == "subagents")
            .unwrap_or(false)
    });
    let allowed_ext = canonical
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.eq_ignore_ascii_case("md") || value.eq_ignore_ascii_case("jsonl"))
        .unwrap_or(false);
    if !allowed_dir || !allowed_ext {
        return Err("artifact path is not a subagent transcript or task output".to_string());
    }

    Ok(canonical)
}

fn classify_agent_artifact(path: &Path) -> String {
    let path_text = path.to_string_lossy().replace('\\', "/");
    if path_text.contains("/subagents/") {
        "subagent_transcript".to_string()
    } else if path_text.contains("/tasks/") {
        "task_output".to_string()
    } else {
        "agent_artifact".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_agent_artifact_accepts_task_output_relative_path() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let output_dir = tmp.path().join("agents").join("tasks");
        std::fs::create_dir_all(&output_dir).expect("create dirs");
        let output = output_dir.join("task-a.output.md");
        std::fs::write(&output, "done").expect("write");

        let resolved =
            resolve_agent_artifact_path(tmp.path(), "agents/tasks/task-a.output.md").expect("ok");
        assert_eq!(resolved, output.canonicalize().expect("canonical"));
    }

    #[test]
    fn resolve_agent_artifact_accepts_subagent_transcript_absolute_path() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let transcript_dir = tmp
            .path()
            .join("agents")
            .join("subagents")
            .join("session-a");
        std::fs::create_dir_all(&transcript_dir).expect("create dirs");
        let transcript = transcript_dir.join("agent-a.jsonl");
        std::fs::write(&transcript, "{}\n").expect("write");

        let resolved =
            resolve_agent_artifact_path(tmp.path(), &transcript.to_string_lossy()).expect("ok");
        assert_eq!(resolved, transcript.canonicalize().expect("canonical"));
    }

    #[test]
    fn resolve_agent_artifact_rejects_parent_dir_escape() {
        let tmp = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(tmp.path().join("agents")).expect("create dirs");
        let err = resolve_agent_artifact_path(tmp.path(), "../cozmio.json").expect_err("reject");
        assert!(err.contains("escapes agents root"));
    }

    #[test]
    fn resolve_agent_artifact_rejects_non_agent_artifact() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let world_dir = tmp.path().join("agents").join("world");
        std::fs::create_dir_all(&world_dir).expect("create dirs");
        let file = world_dir.join("current.md");
        std::fs::write(&file, "world").expect("write");

        let err =
            resolve_agent_artifact_path(tmp.path(), "agents/world/current.md").expect_err("reject");
        assert!(err.contains("not a subagent transcript or task output"));
    }
}
