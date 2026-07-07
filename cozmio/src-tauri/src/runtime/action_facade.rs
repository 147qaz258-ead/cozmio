//! Runtime action facade: permission-checked dispatcher that routes
//! (capability_id, action_id, params) to the underlying backend commands.
//!
//! This is a static allowlist check against the capability manifest specs.
//! Only declared actions can be invoked; everything else returns a
//! "not permitted" error.

use serde::Serialize;

/// Polymorphic result from an action invocation.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeActionResult {
    String(String),
    Json(serde_json::Value),
    Empty,
}

pub async fn runtime_invoke_action(
    app: tauri::AppHandle,
    capability_id: &str,
    action_id: &str,
    params: serde_json::Value,
) -> Result<RuntimeActionResult, String> {
    // Permission check: validate the action is declared in the manifest.
    let spec = crate::runtime::capability_manifest::capability_specs()
        .into_iter()
        .find(|s| s.id == capability_id)
        .ok_or_else(|| {
            format!("action not permitted: {capability_id}.{action_id} — unknown capability")
        })?;

    let allowed_actions: Vec<&str> = spec.action_refs.to_vec();
    if !allowed_actions.contains(&action_id) {
        return Err(format!(
            "action not permitted: {capability_id}.{action_id} — not in action_refs"
        ));
    }

    // Dispatch by (capability_id, action_id).
    match (capability_id, action_id) {
        // ── assistant.recall ──────────────────────────────
        ("assistant.recall", "start_session") => {
            let result = cozmio_recall::commands::recall_start_session(app).await?;
            Ok(RuntimeActionResult::String(result))
        }
        ("assistant.recall", "send_message") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "send_message requires session_id param".to_string())?
                .to_string();
            let text = params
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "send_message requires text param".to_string())?
                .to_string();
            let request_id = params
                .get("request_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let turn_id = params
                .get("turn_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let run_id = params
                .get("run_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let reply = cozmio_recall::commands::recall_send_message(
                app, session_id, text, request_id, turn_id, run_id,
            )
            .await?;

            let json = serde_json::to_value(&reply)
                .map_err(|e| format!("serialize RecallChatReply failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("assistant.recall", "stop_generation") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "stop_generation requires session_id param".to_string())?
                .to_string();
            let run_id = params
                .get("run_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            let _reply =
                cozmio_recall::commands::recall_stop_generation(session_id, run_id).await?;
            Ok(RuntimeActionResult::Empty)
        }
        ("assistant.recall", "close_session") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "close_session requires session_id param".to_string())?
                .to_string();
            let reason = params
                .get("reason")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());

            cozmio_recall::commands::recall_close_session(session_id, reason).await?;
            Ok(RuntimeActionResult::Empty)
        }
        ("assistant.recall", "read_artifact") => {
            let path = params
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "read_artifact requires path param".to_string())?
                .to_string();

            let preview = cozmio_recall::commands::recall_read_agent_artifact(path).await?;
            let json = serde_json::to_value(&preview)
                .map_err(|e| format!("serialize RecallAgentArtifactPreview failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("assistant.recall", "list_events") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "list_events requires session_id param".to_string())?
                .to_string();
            let run_id = params
                .get("run_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let from_seq = params.get("from_seq").and_then(|v| v.as_u64());
            let limit = params
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);

            let page = crate::runtime::event_manifest::runtime_list_events(
                &session_id,
                run_id.as_deref(),
                from_seq,
                limit,
            )?;
            let json = serde_json::to_value(&page)
                .map_err(|e| format!("serialize RuntimeEventPage failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }

        // ── runtime.session ──────────────────────────────
        ("runtime.session", "list_sessions") => {
            let sessions = crate::runtime::session_manifest::list_runtime_sessions()?;
            let json = serde_json::to_value(&sessions)
                .map_err(|e| format!("serialize session list failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("runtime.session", "read_session") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "read_session requires session_id param".to_string())?
                .to_string();
            let detail = crate::runtime::session_manifest::get_runtime_session(&session_id)?;
            let json = serde_json::to_value(&detail)
                .map_err(|e| format!("serialize session detail failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("runtime.session", "list_events") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "list_events requires session_id param".to_string())?
                .to_string();
            let run_id = params
                .get("run_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let from_seq = params.get("from_seq").and_then(|v| v.as_u64());
            let limit = params
                .get("limit")
                .and_then(|v| v.as_u64())
                .map(|n| n as usize);

            let page = crate::runtime::event_manifest::runtime_list_events(
                &session_id,
                run_id.as_deref(),
                from_seq,
                limit,
            )?;
            let json = serde_json::to_value(&page)
                .map_err(|e| format!("serialize RuntimeEventPage failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }

        // ── runtime.artifact ──────────────────────────────
        ("runtime.artifact", "list_artifacts") => {
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let artifacts =
                crate::runtime::artifact_manifest::list_runtime_artifacts(session_id.as_deref())?;
            let json = serde_json::to_value(&artifacts)
                .map_err(|e| format!("serialize artifact list failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("runtime.artifact", "read_artifact") => {
            let artifact_id = params
                .get("artifact_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "read_artifact requires artifact_id param".to_string())?
                .to_string();
            let artifact = crate::runtime::artifact_manifest::read_runtime_artifact(&artifact_id)?;
            let json = serde_json::to_value(&artifact)
                .map_err(|e| format!("serialize artifact failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }

        // ── executor.session ──────────────────────────────
        ("executor.session", "list_sessions") => {
            // Executor sessions are already discoverable through runtime.session.
            // This is a pass-through to the same backend.
            let sessions = crate::runtime::session_manifest::list_runtime_sessions()?;
            let filtered = sessions
                .into_iter()
                .filter(|s| s.capability_id == "executor.session")
                .collect::<Vec<_>>();
            let json = serde_json::to_value(&filtered)
                .map_err(|e| format!("serialize executor sessions failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("executor.session", "read_events") => {
            // Delegate to the generic event API with session filtering.
            let session_id = params
                .get("session_id")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "read_events requires session_id param".to_string())?;
            let page =
                crate::runtime::event_manifest::runtime_list_events(session_id, None, None, None)?;
            let json = serde_json::to_value(&page)
                .map_err(|e| format!("serialize event page failed: {e}"))?;
            Ok(RuntimeActionResult::Json(json))
        }

        // ── integration.registry ───────────────────────────
        ("integration.registry", "list") => {
            let json = invoke_integration_command("integration_list", &params)?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("integration.registry", "get_status") => {
            let json = invoke_integration_command("integration_get_status", &params)?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("integration.registry", "activate") => {
            let json = invoke_integration_command("integration_activate", &params)?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("integration.registry", "deactivate") => {
            let json = invoke_integration_command("integration_deactivate", &params)?;
            Ok(RuntimeActionResult::Json(json))
        }
        ("integration.registry", "configure") => {
            let json = invoke_integration_command("integration_configure", &params)?;
            Ok(RuntimeActionResult::Json(json))
        }

        // ── Catch-all for declared but unimplemented actions ──
        (_, _) => Err(format!(
            "action declared but not implemented: {capability_id}.{action_id}"
        )),
    }
}

/// Helper for integration commands that don't have dedicated facade routing yet.
/// These are direct Tauri command invocations via the runtime invoke mechanism.
fn invoke_integration_command(
    _command_name: &str,
    _params: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    // Integration commands are handled by existing Tauri commands.
    // The facade routes them; actual dispatch requires importing the commands.
    // For now, return a structured "not yet routed" message.
    Err("integration command facade routing not yet implemented — use direct invoke".to_string())
}
