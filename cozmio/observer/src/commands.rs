// Observer command helpers
// Simple delegation to crate root — no internal helpers to extract.

#[tauri::command]
pub fn ingest_claude_code_hook_event(
    payload: serde_json::Value,
) -> Result<crate::ClaudeCodeObserverStatus, String> {
    crate::ingest_hook_json(payload)
}

#[tauri::command]
pub fn get_claude_code_observer_status() -> Result<crate::ClaudeCodeObserverStatus, String> {
    Ok(crate::current_status())
}

#[tauri::command]
pub fn preview_claude_code_local_hooks(
    exe_path: String,
    project_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = project_root.map(std::path::PathBuf::from);
    crate::preview_hooks(&exe_path, root.as_deref())
}

#[tauri::command]
pub fn install_claude_code_local_hooks(
    exe_path: String,
    project_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = project_root.map(std::path::PathBuf::from);
    crate::install_hooks(&exe_path, root.as_deref())
}

#[tauri::command]
pub fn remove_claude_code_local_hooks(
    project_root: Option<String>,
) -> Result<serde_json::Value, String> {
    let root = project_root.map(std::path::PathBuf::from);
    crate::remove_hooks(root.as_deref())
}
