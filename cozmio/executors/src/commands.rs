//! Executor commands (Tauri-free stubs).
//!
//! The original commands relied on tauri::AppHandle, State<AppState>,
//! and src-tauri modules (observer, relay, logging, runtime, context, config).
//! Those have been removed; the functions are preserved as public stubs.

use crate::{
    supported_actions_for_adapter, ClaudeRuntimeFacts, ExecutorAdapterInfo,
    ExecutorAdapterSnapshot, ExecutorControlResult, ExecutorRegistry, ExecutorRuntimeFacts,
    RelayRuntimeFacts,
};

/// Represents a single execution session built from ledger records
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ExecutionSession {
    pub session_id: String,
    pub trace_id: Option<String>,
    pub started_at: i64,
    pub ended_at: Option<i64>,
    pub task_summary: String,
    pub status: String,
    pub progress_count: u32,
    pub result_summary: Option<String>,
}

/// A single progress event within a session
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProgressEvent {
    pub timestamp: i64,
    pub event_type: String,
    #[serde(alias = "level")]
    pub status_label: String,
    pub message: String,
}

// ── Adapter commands ──────────────────────────────────────────────

#[tauri::command]
pub fn list_executor_adapters() -> Result<Vec<ExecutorAdapterInfo>, String> {
    Ok(refresh_executor_adapters()?.adapters)
}

#[tauri::command]
pub fn refresh_executor_adapters() -> Result<ExecutorAdapterSnapshot, String> {
    let registry = ExecutorRegistry::default_registry();
    let facts = ExecutorRuntimeFacts {
        relay: RelayRuntimeFacts::default(),
        claude: ClaudeRuntimeFacts::default(),
    };
    Ok(registry.snapshot(facts))
}

#[tauri::command]
pub fn control_executor_adapter(
    adapter_id: String,
    action: String,
) -> Result<ExecutorControlResult, String> {
    let adapter = adapter_id.trim().to_ascii_lowercase();
    let action_value = action.trim().to_ascii_lowercase();
    let snapshot = refresh_executor_adapters()?;
    let supported_actions = supported_actions_for_adapter(&adapter, &snapshot);

    Ok(ExecutorControlResult {
        adapter_id: adapter,
        action: action_value,
        accepted: false,
        status: String::from("unsupported"),
        detail: String::from(
            "No runtime consumer is registered for this adapter action in the current build",
        ),
        session_id: None,
        event_ref: None,
        process_ref: None,
        supported_actions,
    })
}

#[tauri::command]
pub fn summon_executor_adapter(adapter_id: String) -> Result<ExecutorControlResult, String> {
    let adapter = adapter_id.trim().to_ascii_lowercase();
    let snapshot = refresh_executor_adapters()?;
    let supported_actions = supported_actions_for_adapter(&adapter, &snapshot);
    if !supported_actions.iter().any(|a| a == "summon") {
        let detail = "Adapter did not report a summon action in supported_actions";
        let event = crate::events::record_summon_event(&adapter, false, detail);
        return Ok(ExecutorControlResult {
            adapter_id: adapter,
            action: String::from("summon"),
            accepted: false,
            status: event.status,
            detail: detail.to_string(),
            session_id: event.session_id,
            event_ref: Some(format!("executor-event:{}", event.event_id)),
            process_ref: event.process_ref,
            supported_actions,
        });
    }
    let config = crate::DiscoveryConfig::default();
    let event_result = match adapter.as_str() {
        "codex" => crate::adapters::codex::summon(&config),
        "ollama" => crate::adapters::ollama::summon(&config),
        _ => Ok(crate::events::record_summon_event(
            &adapter,
            false,
            "No physical summon implementation is registered for this adapter",
        )),
    };
    let event = event_result.unwrap_or_else(|error| {
        crate::events::record_event(crate::types::ExecutorEvent {
            event_id: String::new(),
            adapter_id: adapter.clone(),
            event_kind: String::from("summon"),
            timestamp_ms: 0,
            process_ref: None,
            session_id: None,
            status: String::from("failed"),
            detail: Some(error),
            artifact_ref: None,
        })
    });
    let accepted = matches!(event.status.as_str(), "started" | "connected" | "accepted");
    let detail = event.detail.clone().unwrap_or_default();
    Ok(ExecutorControlResult {
        adapter_id: adapter,
        action: String::from("summon"),
        accepted,
        status: event.status,
        detail,
        session_id: event.session_id,
        event_ref: Some(format!("executor-event:{}", event.event_id)),
        process_ref: event.process_ref,
        supported_actions,
    })
}

// ── Session commands ──────────────────────────────────────────────

#[tauri::command]
pub fn get_execution_sessions(_limit: Option<u32>) -> Result<Vec<ExecutionSession>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub fn get_session_progress(_session_id: String) -> Result<Vec<ProgressEvent>, String> {
    Ok(Vec::new())
}

// ── Install commands ──────────────────────────────────────────────

#[tauri::command]
pub fn install_executor_adapter(
    adapter_id: String,
) -> Result<crate::types::ExecutorInstallJob, String> {
    let adapter = adapter_id.trim().to_ascii_lowercase();
    if crate::install::manifest_for_adapter(&adapter).is_none() {
        return Err(format!(
            "Adapter {adapter} did not report an install action in supported_actions"
        ));
    }
    crate::install::create_install_job(&adapter)
}

#[tauri::command]
pub fn confirm_executor_install_job(
    job_id: String,
) -> Result<crate::types::ExecutorInstallJob, String> {
    crate::install::confirm_install_job(&job_id)
}

#[tauri::command]
pub fn cancel_executor_install_job(
    job_id: String,
) -> Result<crate::types::ExecutorInstallJob, String> {
    crate::install::cancel_install_job(&job_id)
}

#[tauri::command]
pub fn read_executor_install_job(
    job_id: String,
) -> Result<Option<crate::types::ExecutorInstallJob>, String> {
    crate::install::read_install_job(&job_id)
}

#[tauri::command]
pub fn read_executor_events(
    adapter_id: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<crate::types::ExecutorEvent>, String> {
    Ok(crate::events::read_events(
        adapter_id.as_deref(),
        limit.map(|value| value as usize),
    ))
}

#[tauri::command]
pub fn capture_uia_snapshot(
) -> Result<crate::adapters::windows_uia::WindowsUiaSnapshotResult, String> {
    crate::adapters::windows_uia::capture_snapshot()
}

#[tauri::command]
pub fn read_uia_snapshot(snapshot_id: String) -> Result<serde_json::Value, String> {
    crate::adapters::windows_uia::read_snapshot(&snapshot_id)
}

// ── Team profile diagnostic commands ──────────────────────────────

#[tauri::command]
pub fn list_team_profiles() -> Result<Vec<crate::team_types::TeamProfile>, String> {
    Ok(Vec::new())
}

#[tauri::command]
pub fn get_team_diagnostics(_team_id: String) -> Result<crate::team_types::TeamDiagnostic, String> {
    Err(String::from(
        "team diagnostics require runtime config not available in this crate",
    ))
}

// ── Session feedback ──────────────────────────────────────────────

#[tauri::command]
pub fn record_session_feedback(
    _session_id: String,
    _rating: String,
    _comment: Option<String>,
) -> Result<(), String> {
    Ok(())
}
