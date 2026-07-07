use super::*;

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

pub fn confirm_executor_install_job(
    job_id: String,
) -> Result<crate::types::ExecutorInstallJob, String> {
    crate::install::confirm_install_job(&job_id)
}

pub fn cancel_executor_install_job(
    job_id: String,
) -> Result<crate::types::ExecutorInstallJob, String> {
    crate::install::cancel_install_job(&job_id)
}

pub fn read_executor_install_job(
    job_id: String,
) -> Result<Option<crate::types::ExecutorInstallJob>, String> {
    crate::install::read_install_job(&job_id)
}

pub fn read_executor_events(
    adapter_id: Option<String>,
    limit: Option<u32>,
) -> Result<Vec<crate::types::ExecutorEvent>, String> {
    Ok(crate::events::read_events(
        adapter_id.as_deref(),
        limit.map(|value| value as usize),
    ))
}

pub fn capture_uia_snapshot() -> Result<crate::adapters::windows_uia::WindowsUiaSnapshotResult, String> {
    crate::adapters::windows_uia::capture_snapshot()
}

pub fn read_uia_snapshot(snapshot_id: String) -> Result<serde_json::Value, String> {
    crate::adapters::windows_uia::read_snapshot(&snapshot_id)
}

// ── Team profile diagnostic commands ──────────────────────────────

pub fn list_team_profiles() -> Result<Vec<crate::team_types::TeamProfile>, String> {
    // TODO: reconnect to runtime config after Tauri removal
    Ok(Vec::new())
}

pub fn get_team_diagnostics(
    _team_id: String,
) -> Result<crate::team_types::TeamDiagnostic, String> {
    Err(String::from("team diagnostics require runtime config not available in this crate"))
}
