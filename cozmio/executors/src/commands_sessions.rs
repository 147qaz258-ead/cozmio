use super::*;

pub fn get_execution_sessions(
    _limit: Option<u32>,
) -> Result<Vec<ExecutionSession>, String> {
    // TODO: reconnect to data source after Tauri removal
    Ok(Vec::new())
}

pub fn get_session_progress(
    _session_id: String,
) -> Result<Vec<ProgressEvent>, String> {
    // TODO: reconnect to data source after Tauri removal
    Ok(Vec::new())
}
