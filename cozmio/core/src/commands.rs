#[tauri::command]
pub fn list_trace_events(
    trace_id: Option<String>,
) -> Result<Vec<crate::traces::ledger::TraceEvent>, String> {
    crate::traces::ledger::list_events(trace_id.as_deref())
}
